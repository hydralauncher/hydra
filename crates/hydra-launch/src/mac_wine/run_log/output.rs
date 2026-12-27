//! What Wine, the renderers and the game print: read from a pipe, cleaned of
//! personal data, kept within limits, and searched for what went wrong. What
//! isn't in the form of Wine's or a renderer's messages is the game's own, can
//! be anything, and goes to a file of its own.
//!
//! The reader never waits for the disk with a full pipe behind it for long: a
//! game that prints without end loses lines here, not time there.

use std::collections::HashMap;
use std::fs::File;
use std::hash::{DefaultHasher, Hasher};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::{Value, json};

use super::redact::Redactor;

pub const START_FILE: &str = "wine.log";
pub const LATE_FILE: &str = "wine-late.log";
/// What came before it, when that didn't fit in one file.
pub const OLDER_FILE: &str = "wine-late-before.log";
/// What the game itself printed.
pub const OWN_FILE: &str = "game-output.log";
const OWN_SIZE: u64 = 1 << 20;
/// The start of a run and its end tell the most, so both are kept.
const START_SIZE: u64 = 4 << 20;
const LATE_SIZE: u64 = 2 << 20;
/// A longer line is cut: only whole lines can be cleaned.
const LONGEST_LINE: usize = 8 << 10;
/// The most lines kept of one second.
const LINES_IN_A_SECOND: u32 = 1_000;
/// The most different problems listed.
const PROBLEMS: usize = 60;
/// Of lines that differ only in numbers, the first ones are kept, then the
/// 100th, the 1000th and so on.
const ALIKE: u64 = 20;
/// The most different lines counted. More are kept as they come.
const KINDS: usize = 5_000;
/// The most kinds of repeated lines listed at the end.
const REPEATED: usize = 100;
/// As much of a line as names it.
const NAME: usize = 400;

/// What the output says about a failure.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Clues {
    /// Files the program needs and Wine didn't find.
    pub missing: Vec<String>,
    /// The first line about a crash.
    pub crash: Option<String>,
}

/// The GPU gave up on what a game drew. From then on macOS may drop
/// everything that the game sends it, while the game goes on.
#[derive(Clone, Debug, PartialEq)]
pub struct GpuError {
    /// Seconds after the start; none from a file that is read at the end.
    first_s: Option<f64>,
    last_s: Option<f64>,
    pub first: String,
    /// The names of the errors, the first ones first.
    names: Vec<String>,
    times: u64,
    /// It is in Hydra's log.
    pub told: bool,
}

impl GpuError {
    pub fn json(&self) -> Value {
        json!({
            "first_s": self.first_s,
            "last_s": self.last_s,
            "first": self.first,
            "names": self.names,
            "times": self.times,
        })
    }

    pub fn sentence(&self) -> String {
        let when = self.first_s.map(|s| format!(" at {s:.1} s"));
        let names = match self.names.is_empty() {
            true => String::new(),
            false => format!(" ({})", self.names.join(", ")),
        };
        format!(
            "The GPU failed{}{names}. The game may go on without a new picture.",
            when.unwrap_or_default()
        )
    }
}

/// Lines that differ only in numbers.
#[derive(Default)]
struct Kind {
    times: u64,
    /// One that was left out.
    left_out: Option<String>,
}

pub struct Output {
    folder: PathBuf,
    redactor: Redactor,
    file: Option<File>,
    own: Option<File>,
    own_written: u64,
    written: u64,
    /// The start's file is full.
    late: bool,
    second: Instant,
    lines: u32,
    pub left_out: u64,
    started: Instant,
    kinds: HashMap<u64, Kind>,
    /// Lines of a known kind that weren't written.
    pub folded: u64,
    pub gpu_error: Option<GpuError>,
    /// With their kinds.
    problems: Vec<(String, u64)>,
    pub clues: Clues,
}

struct Patterns {
    prefix: Regex,
    missing: Regex,
    crash: Regex,
    problem: Regex,
    gpu: Regex,
    gpu_name: Regex,
    gpu_more: Regex,
    engine: Regex,
}

fn patterns() -> &'static Patterns {
    static PATTERNS: OnceLock<Patterns> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        let new = |text: &str| Regex::new(text).expect("a valid pattern");
        Patterns {
            // the time and the thread
            prefix: new(r"^(?:\d+\.\d+:)?(?:[0-9a-f]{4}:){0,2}\s*"),
            missing: new(r"Library (\S.*?) \(which is needed by .*\) not found"),
            crash: new(
                r"(?i)wine: Unhandled|Unhandled exception|virtual_setup_exception|stack overflow|terminate called|panicked at",
            ),
            engine: new(concat!(
                // Wine and what uses its messages (vkd3d): the time, the
                // process, the thread, the kind
                r"^(?:\d+\.\d+:)?(?:[0-9a-f]{4}:){1,2}(?:err|warn|fixme|trace):\w",
                r"|^wine(?:server)?: ",
                // DXVK, DXMT, D9MT and Mesa
                r"|^(?:info|warn|err|debug):  ?\s*\S",
                r"|^D9MT-[A-Z]",
                r"|^MESA(?:-[A-Z]+)?: |^\[mvk-(?:error|warn|info)\]"
            )),
            // DXMT and MoltenVK, D9MT, mtld3d, and what uses Vulkan
            gpu: new(concat!(
                r"MTLCommandBufferErrorDomain|kIOGPUCommandBufferCallbackError|Device error at frame",
                r"|^D9MT-GPU-ERROR|failed on the GPU|command-buffer-error",
                r"|VK_ERROR_DEVICE_LOST|\bdevice lost\b"
            )),
            gpu_name: new(
                r"kIOGPUCommandBufferCallbackError(\w+)|(VK_ERROR_DEVICE_LOST)|^D9MT-GPU-ERROR \S+ (?:queue )?(\w+)",
            ),
            // the renderers count what they leave out
            gpu_more: new(r"(\d+) (?:so far|earlier lines suppressed)"),
            problem: new(r"(?i)\berr:|\berror\b|\bfatal\b|\bfailed\b|^wine: |unhandled"),
        }
    })
}

/// The same for lines that differ only in numbers. A number that is part of a
/// name (`d3d11.dll`, `MSVCP140`) tells them apart.
fn kind(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let length = rest
            .find(|c: char| !c.is_alphanumeric())
            .unwrap_or(rest.len());
        if length == 0 {
            hasher.write(&rest.as_bytes()[..first.len_utf8()]);
            rest = &rest[first.len_utf8()..];
            continue;
        }
        let word = &rest.as_bytes()[..length];
        rest = &rest[length..];
        let digits = word.iter().take_while(|b| b.is_ascii_digit()).count();
        let (marked, hex) = match word.strip_prefix(b"0x") {
            Some(hex) => (true, hex),
            // d3d11 would be one too
            None => {
                let long = word.len() >= 8 && word.iter().any(u8::is_ascii_digit);
                (digits > 0 || long, word)
            }
        };
        if marked && hex.iter().all(u8::is_ascii_hexdigit) {
            hasher.write(b"#");
        } else if digits > 0 {
            // 12ms
            hasher.write(b"#");
            hasher.write(&word[digits..]);
        } else {
            hasher.write(word);
        }
    }
    hasher.finish()
}

fn short(text: &str) -> String {
    text.chars().take(NAME).collect()
}

impl Output {
    pub fn new(folder: &Path, redactor: Redactor) -> Output {
        Output {
            folder: folder.to_path_buf(),
            redactor,
            file: None,
            own: None,
            own_written: 0,
            written: 0,
            late: false,
            second: Instant::now(),
            lines: 0,
            left_out: 0,
            started: Instant::now(),
            kinds: HashMap::new(),
            folded: 0,
            gpu_error: None,
            problems: Vec::new(),
            clues: Clues::default(),
        }
    }

    /// Uses a redactor that knows more.
    pub fn learn(&mut self, redactor: Redactor) {
        self.redactor = redactor;
    }

    /// Reads to the end, which comes when the last program of the prefix that
    /// has the pipe is gone.
    pub fn read_all(mut source: impl Read, each: impl Fn(&[u8])) {
        let mut buffer = vec![0_u8; 64 << 10];
        let mut line: Vec<u8> = Vec::new();
        let mut cut = false;
        loop {
            let count = match source.read(&mut buffer) {
                Ok(0) => break,
                Ok(count) => count,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            };
            for part in buffer[..count].split_inclusive(|byte| *byte == b'\n') {
                let ends = part.ends_with(b"\n");
                if !cut {
                    line.extend_from_slice(part);
                    if line.len() > LONGEST_LINE {
                        // up to the last word that is whole
                        line.truncate(LONGEST_LINE);
                        let word = line.iter().rposition(u8::is_ascii_whitespace);
                        line.truncate(word.unwrap_or(0));
                        line.extend_from_slice(b" [cut]\n");
                        cut = true;
                    }
                }
                if ends {
                    each(&line);
                    line.clear();
                    cut = false;
                }
            }
        }
        if !line.is_empty() {
            each(&line);
        }
    }

    pub fn line(&mut self, bytes: &[u8]) {
        let bytes: Vec<u8> = bytes.iter().copied().filter(|byte| *byte != 0).collect();
        let text = String::from_utf8_lossy(&bytes);
        let text = text.trim_end();
        if text.is_empty() {
            return;
        }
        let p = patterns();
        let engine = p.engine.is_match(text);
        // looked for in every line, kept or not
        let crash = engine && self.clues.crash.is_none() && p.crash.is_match(text);
        let mut alike = 0;
        let mut kind_of_it = 0;
        if engine {
            if p.gpu.is_match(text) {
                self.gpu_failed(text, true);
            }
            kind_of_it = kind(&p.prefix.replace(text, ""));
            let room = self.kinds.len() < KINDS;
            let known = match self.kinds.entry(kind_of_it) {
                std::collections::hash_map::Entry::Vacant(_) if !room => None,
                entry => Some(entry.or_default()),
            };
            if let Some(known) = known {
                known.times += 1;
                alike = known.times;
                let marked = alike >= 100 && 10_u64.pow(alike.ilog10()) == alike;
                if alike > ALIKE && !marked && !crash {
                    if known.left_out.is_none() {
                        known.left_out = Some(short(&self.redactor.text(text)));
                    }
                    self.folded += 1;
                    return;
                }
            }
        }
        if self.second.elapsed() > Duration::from_secs(1) {
            self.second = Instant::now();
            self.lines = 0;
        }
        self.lines += 1;
        if self.lines > LINES_IN_A_SECOND && !crash {
            self.left_out += 1;
            return;
        }
        let text = self.redactor.text(text);
        if !engine {
            self.keep_own(&text);
            return;
        }
        if crash {
            self.clues.crash = Some(text.clone());
        }
        if let Some(found) = p.missing.captures(&text) {
            let name = found[1].rsplit(['\\', '/']).next().unwrap_or(&found[1]);
            let name = name.trim_matches(['"', '\'']).to_string();
            if !self.clues.missing.contains(&name) && self.clues.missing.len() < 20 {
                self.clues.missing.push(name);
            }
        }
        // Hydra switches that program off, and Wine complains each time
        if p.problem.is_match(&text) && !text.contains("winemenubuilder.exe") {
            let known = self.problems.iter().any(|(_, kind)| *kind == kind_of_it);
            if !known && self.problems.len() < PROBLEMS {
                let plain = p.prefix.replace(&text, "").into_owned();
                self.problems.push((plain, kind_of_it));
            }
        }
        let text = match alike > ALIKE {
            true => format!("{text} [Hydra: the {alike}th line like this]"),
            false => text,
        };
        if let Err(error) = self.write(&text) {
            log::warn!("[mac_wine] the run's log: {error}");
        }
    }

    /// A line that says that the GPU gave up. `now` is false for a file that
    /// is read when the run is over.
    pub fn gpu_failed(&mut self, text: &str, now: bool) {
        let p = patterns();
        let time = now.then(|| super::round(self.started.elapsed().as_secs_f64()));
        if self.gpu_error.is_none() {
            self.gpu_error = Some(GpuError {
                first_s: time,
                last_s: time,
                first: short(&self.redactor.text(text)),
                names: Vec::new(),
                times: 0,
                told: false,
            });
        }
        let Some(error) = &mut self.gpu_error else {
            return;
        };
        error.times += 1;
        error.last_s = time.or(error.last_s);
        if let Some(more) = p.gpu_more.captures(text) {
            let more = more[1].parse().unwrap_or(0);
            error.times = if text.contains("so far") {
                error.times.max(more)
            } else {
                error.times + more
            };
        }
        if let Some(found) = p.gpu_name.captures(text) {
            let name = found.iter().skip(1).flatten().next();
            let name = name.map_or("", |name| name.as_str());
            if error.names.len() < 10 && !error.names.iter().any(|known| known == name) {
                error.names.push(name.to_string());
            }
        }
    }

    /// Looks for it in a file that a renderer wrote itself.
    pub fn look_through(&mut self, text: &str) {
        for line in text.lines().filter(|line| patterns().gpu.is_match(line)) {
            self.gpu_failed(line, false);
        }
    }

    /// Writes how often the repeated lines came.
    pub fn finish(&mut self) {
        let mut repeated: Vec<(u64, String)> = self
            .kinds
            .values_mut()
            .filter_map(|kind| Some((kind.times, kind.left_out.take()?)))
            .collect();
        repeated.sort_by(|a, b| b.cmp(a));
        for (times, text) in repeated.into_iter().take(REPEATED) {
            let line =
                format!("[Hydra: {times} lines like this, different only in numbers] {text}");
            if self.write(&line).is_err() {
                return;
            }
        }
    }

    fn keep_own(&mut self, text: &str) {
        if self.own_written > OWN_SIZE {
            return;
        }
        if self.own.is_none() {
            self.own = super::create(&self.folder.join(OWN_FILE)).ok();
        }
        if let Some(file) = &mut self.own {
            self.own_written += text.len() as u64 + 1;
            let _ = file.write_all(format!("{text}\n").as_bytes());
        }
    }

    fn write(&mut self, text: &str) -> std::io::Result<()> {
        let limit = if self.late { LATE_SIZE } else { START_SIZE };
        if self.written >= limit {
            self.file = None;
            self.written = 0;
            if self.late {
                std::fs::rename(self.folder.join(LATE_FILE), self.folder.join(OLDER_FILE))?;
            }
            self.late = true;
        }
        if self.file.is_none() {
            let name = if self.late { LATE_FILE } else { START_FILE };
            self.file = Some(super::create(&self.folder.join(name))?);
        }
        if let Some(file) = &mut self.file {
            file.write_all(text.as_bytes())?;
            file.write_all(b"\n")?;
            self.written += text.len() as u64 + 1;
        }
        Ok(())
    }

    /// The different lines that sound like a problem, the first ones first.
    pub fn problems(&self) -> Value {
        let list = self.problems.iter();
        let times = |kind| self.kinds.get(kind).map_or(1, |kind| kind.times);
        list.map(|(text, kind)| json!({"text": text, "times": times(kind)}))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::runtime::tests::Folder;
    use super::super::redact::tests::{assert_clean, made_up};
    use super::*;
    use std::cell::RefCell;

    fn run(text: &[u8]) -> (Folder, Output) {
        let folder = Folder::new();
        let output = RefCell::new(Output::new(&folder.0, Redactor::new(&made_up())));
        Output::read_all(text, |line| output.borrow_mut().line(line));
        (folder, output.into_inner())
    }

    #[test]
    fn cleans_and_keeps_the_lines() {
        let (folder, output) = run(b"0024:err:module:import_dll Library MSVCP140.dll (which is needed by L\"Z:\\\\Users\\\\zelda.quimby\\\\a.exe\") not found\n\
            0030:err:module:import_dll Library MSVCP140.dll (which is needed by L\"Z:\\\\Users\\\\zelda.quimby\\\\a.exe\") not found\n\
            hello zq_plays\nwine: Unhandled page fault on read access to 0000000000000010 at address 0000000140001000 (thread 0024)\nlast");
        let text = std::fs::read_to_string(folder.0.join(START_FILE)).unwrap();
        assert_clean(&text);
        assert_eq!(text.lines().count(), 3);
        let own = std::fs::read_to_string(folder.0.join(OWN_FILE)).unwrap();
        assert_clean(&own);
        assert_eq!(own.lines().count(), 2);
        assert_eq!(output.clues.missing, ["MSVCP140.dll"]);
        assert!(output.clues.crash.as_ref().unwrap().contains("page fault"));
        let problems = output.problems();
        assert_eq!(problems.as_array().unwrap().len(), 2);
        assert_eq!(problems[0]["times"], 2, "threads don't matter");
        assert_clean(&problems.to_string());
    }

    #[test]
    fn tells_the_engines_lines_from_the_games() {
        for (line, engine) in [
            ("0024:err:module:import_dll x", true),
            ("1234.567:0020:0024:trace:report:exit a.exe code 0", true),
            ("wine: could not load kernel32.dll", true),
            ("info:  Game: a.exe", true),
            ("err:   D3D11Device: failed", true),
            ("MESA: error: x", true),
            ("D9MT-GPU-ERROR 10:00:00 Timeout (2): x", true),
            ("player joined", false),
            ("error: no such map", false),
            ("https://example.org/err:", false),
            ("warning: x", false),
        ] {
            assert_eq!(patterns().engine.is_match(line), engine, "{line}");
        }
    }

    #[test]
    fn folds_lines_that_differ_only_in_numbers() {
        let alike = |a: &str, b: &str| kind(a) == kind(b);
        assert!(alike(
            "err: frame 12 of 0xAB took 3ms (7f00c1)",
            "err: frame 9 of 0x1 took 11ms (12)"
        ));
        assert!(!alike("no MSVCP140.dll", "no MSVCP120.dll"));
        assert!(!alike("a", "b") && !alike("d3d11: x", "d3d12: x"));

        let mut text = String::from("info:  first\n");
        for frame in 0..5_000 {
            text.push_str(&format!(
                "err:   Device error at frame {frame}: zelda.quimby 0x{frame:x}\n"
            ));
        }
        text.push_str("info:  last\n");
        let (folder, mut output) = run(text.as_bytes());
        output.finish();
        let kept = std::fs::read_to_string(folder.0.join(START_FILE)).unwrap();
        assert_clean(&kept);
        let lines: Vec<_> = kept.lines().collect();
        // the first 20, the 100th and the 1000th
        assert_eq!(lines.len(), 1 + 22 + 1 + 1, "{kept}");
        assert!(lines[22].contains("frame 999") && lines[22].contains("1000th"));
        assert_eq!(lines[23], "info:  last");
        assert!(lines[24].starts_with("[Hydra: 5000 lines like this"));
        assert_eq!(output.folded, 5_000 - 22);
        let problems = output.problems();
        assert_eq!(problems.as_array().unwrap().len(), 1);
        assert_eq!(problems[0]["times"], 5_000);
    }

    #[test]
    fn notices_a_lost_gpu() {
        let metal = |name: &str| {
            format!(
                "err:   Device error at frame 3: Error Domain=MTLCommandBufferErrorDomain Code=2 \"x (00000003:kIOGPUCommandBufferCallbackError{name})\"\n"
            )
        };
        let error = |text: &str| run(text.as_bytes()).1.gpu_error;
        let found = error(&format!(
            "{}{0}{}",
            metal("Hang"),
            metal("SubmissionsIgnored")
        ))
        .unwrap();
        assert_eq!(found.times, 3);
        assert_eq!(found.names, ["Hang", "SubmissionsIgnored"]);
        assert!(found.first.contains("ErrorHang"));
        assert!(found.sentence().contains("(Hang, SubmissionsIgnored)"));
        assert!(found.json()["first_s"].is_number());
        for line in [
            "err:   DxvkSubmissionQueue: Command submission failed: VK_ERROR_DEVICE_LOST",
            "1.2:0020:0024:err:vkd3d_proton:d3d12_device_mark_as_removed: Device 0x1 is lost (reason 0x887a0005, \"VK_ERROR_DEVICE_LOST\").",
            "[mvk-error] VK_ERROR_DEVICE_LOST: MTLCommandBuffer \"x\" execution failed",
            "D9MT-GPU-ERROR 10:00:00 Timeout (2): x",
        ] {
            assert!(error(line).is_some(), "{line}");
        }
        assert_eq!(
            error("err:   D3D11Device: failed\nVK_ERROR_DEVICE_LOST").as_ref(),
            None
        );
        let more = error("err:   Device error at frame 9, 700 so far: x").unwrap();
        assert_eq!(more.times, 700);
        // mtld3d's file
        let (_folder, mut output) = run(b"");
        output.look_through("[t WARN  mtld3d::unix::metal] a: command buffer for frame seq=7 failed on the GPU (code 2: x); y\n");
        let found = output.gpu_error.unwrap();
        assert!(found.first_s.is_none() && found.sentence().starts_with("The GPU failed. "));
    }

    #[test]
    fn a_secret_at_the_cut_of_a_long_line_does_not_stay() {
        for shift in 0..24 {
            let mut text = b"wine: ".to_vec();
            text.extend("x ".repeat(LONGEST_LINE / 2 - 15).into_bytes());
            text.extend(std::iter::repeat_n(b'y', shift));
            text.extend(b" zelda.quimby zq_plays zelda.quimby zq_plays\nwine: next\n");
            let (folder, _) = run(&text);
            let kept = std::fs::read_to_string(folder.0.join(START_FILE)).unwrap();
            assert_clean(&kept);
            assert!(!kept.contains("zelda") && !kept.contains("zq_"), "{shift}");
            assert!(kept.ends_with("next\n"));
        }
    }

    #[test]
    fn keeps_the_start_and_the_end_of_a_flood() {
        let folder = Folder::new();
        let mut output = Output::new(&folder.0, Redactor::default());
        for _ in 0..3000 {
            output.line(b"wine: the same\n");
        }
        assert_eq!((output.left_out, output.folded), (0, 3000 - 22));
        let long = "word ".repeat(1500);
        for index in 0..2500 {
            output.lines = 0;
            output.line(format!("wine: n{index} {long}").as_bytes());
        }
        let size = |name: &str| std::fs::metadata(folder.0.join(name)).map_or(0, |m| m.len());
        let slack = 16 << 10;
        assert!(size(START_FILE) <= START_SIZE + slack);
        assert!(size(LATE_FILE) <= LATE_SIZE + slack);
        assert!(size(OLDER_FILE) > 0 && size(OLDER_FILE) <= LATE_SIZE + slack);
        let end = std::fs::read_to_string(folder.0.join(LATE_FILE)).unwrap();
        assert!(end.lines().last().unwrap().starts_with("wine: n2499 "));
        assert_eq!(std::fs::read_dir(&folder.0).unwrap().count(), 3);
    }
}
