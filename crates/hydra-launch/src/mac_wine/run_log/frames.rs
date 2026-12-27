//! Frame times, from the records that Hydra's renderers write while
//! `HYDRA_FRAME_LOG` names a folder: `frames-<pid>.jsonl`, a line for each
//! second in which something was shown and one for each hitch. Without a line
//! nothing was shown: a loading screen, a freeze or a hidden window.
//!
//! Many games pause while another app is in front, so the figures only count
//! what was drawn while the game's window was.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

pub const VARIABLE: &str = "HYDRA_FRAME_LOG";
/// A longer pause between two seconds is a hole.
const HOLE_MS: f64 = 2_500.0;
/// The game drew this long and nothing of it was shown: the picture stood.
const FROZEN_MS: f64 = 2_000.0;
/// The most hitches and holes that are listed; all of them are counted.
const LISTED: usize = 100;
/// More than a line can have.
const MAX_LINE: usize = 64 << 10;

/// One picture: a layer of a process. A launcher has one too.
#[derive(Clone, Debug, Default)]
pub struct Picture {
    pub pid: u32,
    pub layer: u64,
    pub renderer: String,
    /// What the game drew. The player only sees those that were shown.
    pub frames: u64,
    shown: u64,
    /// Drawables that Metal didn't hand out.
    missed: u64,
    /// The time of all shown frames together.
    time_ms: f64,
    /// The seconds with a line, in ms.
    covered_ms: f64,
    pub worst_ms: f64,
    gpu_ms: f64,
    gpu_frames: u64,
    edges: Vec<f64>,
    histogram: Vec<u64>,
    first: f64,
    /// When something was shown last.
    last: f64,
    last_line: f64,
    /// Drawing without showing goes on since then.
    frozen_from: Option<f64>,
    freezes: Vec<(f64, f64)>,
    freeze_count: u64,
    freeze_ms: f64,
    holes: Vec<(f64, f64)>,
    hole_count: u64,
    hole_ms: f64,
    hitches: Vec<(f64, f64)>,
    over_50: u64,
    over_100: u64,
    size: Option<(u64, u64)>,
    metal_mb: f64,
    /// Drawn while another app was in front, and in no other figure.
    behind: u64,
}

#[derive(Debug, Default)]
struct Source {
    read: u64,
    rest: Vec<u8>,
    renderer: String,
    edges: Vec<f64>,
}

/// Reads the records as they grow.
#[derive(Debug, Default)]
pub struct Frames {
    folder: PathBuf,
    sources: BTreeMap<u32, Source>,
    pub pictures: BTreeMap<(u32, u64), Picture>,
    /// A record reached its limit.
    pub full: bool,
    away: Away,
}

/// When the game's window wasn't in front, in Unix ms.
#[derive(Debug, Default)]
struct Away {
    times: Vec<(f64, f64)>,
    /// The last time that it was seen there.
    seen: Option<f64>,
}

impl Away {
    fn is_now(&self) -> bool {
        self.times.last().is_some_and(|(_, end)| end.is_infinite())
    }

    /// How much of the time from `from` to `to` it was, in ms.
    fn within(&self, from: f64, to: f64) -> f64 {
        let part = |(start, end): &(f64, f64)| (end.min(to) - start.max(from)).max(0.0);
        self.times.iter().map(part).sum()
    }
}

fn number(line: &Value, name: &str) -> Option<f64> {
    line.get(name)?
        .as_f64()
        .filter(|n| n.is_finite() && *n >= 0.0)
}

fn count(line: &Value, name: &str) -> u64 {
    line.get(name).and_then(Value::as_u64).unwrap_or(0)
}

fn numbers(line: &Value, name: &str) -> Vec<f64> {
    line.get(name)
        .and_then(Value::as_array)
        .map(|values| values.iter().filter_map(Value::as_f64).collect())
        .unwrap_or_default()
}

/// One digit after the point: more says nothing in a log.
pub fn round(number: f64) -> f64 {
    (number * 10.0).round() / 10.0
}

impl Frames {
    pub fn new(folder: &Path) -> Frames {
        Frames {
            folder: folder.to_path_buf(),
            ..Frames::default()
        }
    }

    /// Whether the game's window is in front, as of now. Until it was once,
    /// all frames count: some games' windows are never seen there.
    pub fn front(&mut self, now: f64, ours: bool) {
        match (self.away.seen, ours) {
            (None, false) => {}
            (None, true) => {
                self.away.times.push((0.0, now));
                for picture in self.pictures.values_mut() {
                    *picture = Picture {
                        pid: picture.pid,
                        layer: picture.layer,
                        renderer: std::mem::take(&mut picture.renderer),
                        edges: std::mem::take(&mut picture.edges),
                        first: picture.first,
                        last: picture.last,
                        last_line: picture.last_line,
                        size: picture.size,
                        behind: picture.frames,
                        ..Picture::default()
                    };
                }
            }
            (Some(_), true) => {
                if let Some(last) = self.away.times.last_mut()
                    && last.1.is_infinite()
                {
                    last.1 = now;
                }
            }
            (Some(seen), false) => {
                if !self.away.is_now() {
                    self.away.times.push((seen, f64::INFINITY));
                }
            }
        }
        if ours {
            self.away.seen = Some(now);
        }
    }

    /// Reads what is new, and gives the lines to keep. They only hold known
    /// fields, so that nothing else gets into the log.
    pub fn read(&mut self) -> Vec<Value> {
        let mut kept = Vec::new();
        let entries = std::fs::read_dir(&self.folder).into_iter().flatten();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Some(pid) = name
                .strip_prefix("frames-")
                .and_then(|name| name.strip_suffix(".jsonl")?.parse::<u32>().ok())
            else {
                continue;
            };
            let source = self.sources.entry(pid).or_default();
            let mut bytes = Vec::new();
            let read = File::open(entry.path()).and_then(|mut file| {
                file.seek(SeekFrom::Start(source.read))?;
                file.read_to_end(&mut bytes)
            });
            let Ok(read) = read else { continue };
            source.read += read as u64;
            source.rest.extend(bytes);
            // the last line may still be on its way
            let Some(end) = source.rest.iter().rposition(|byte| *byte == b'\n') else {
                if source.rest.len() > MAX_LINE {
                    source.rest.clear();
                }
                continue;
            };
            let rest = source.rest.split_off(end + 1);
            let lines = std::mem::replace(&mut source.rest, rest);
            for line in lines.split(|byte| *byte == b'\n') {
                if let Ok(line) = serde_json::from_slice::<Value>(line) {
                    kept.extend(self.take(pid, &line));
                }
            }
        }
        kept
    }

    fn take(&mut self, pid: u32, line: &Value) -> Option<Value> {
        let source = self.sources.entry(pid).or_default();
        let time = number(line, "t").unwrap_or(0.0);
        let layer = count(line, "layer");
        match line.get("type")?.as_str()? {
            "start" => {
                source.edges = numbers(line, "hist_ms");
                let name = line.get("renderer").and_then(Value::as_str);
                let known = [
                    "dxmt",
                    "mtld3d",
                    "d9mt",
                    "kosmickrisp",
                    "moltenvk",
                    "opengl",
                ];
                source.renderer = known
                    .into_iter()
                    .find(|known| Some(*known) == name)
                    .unwrap_or("unknown")
                    .into();
                Some(json!({"type": "picture", "t": time, "pid": pid, "renderer": source.renderer}))
            }
            "second" => {
                let picture = self
                    .pictures
                    .entry((pid, layer))
                    .or_insert_with(|| Picture {
                        pid,
                        layer,
                        renderer: source.renderer.clone(),
                        edges: source.edges.clone(),
                        first: time,
                        last: time,
                        last_line: time - 1_000.0,
                        ..Picture::default()
                    });
                picture.second(time, line, &self.away);
                let mut kept = Map::new();
                kept.insert("type".into(), "frames".into());
                kept.insert("pid".into(), pid.into());
                for name in [
                    "t",
                    "layer",
                    "frames",
                    "shown",
                    "missed",
                    "ms",
                    "ms_max",
                    "hist",
                    "gpu_ms",
                    "w",
                    "h",
                    "vsync",
                    "memory_mb",
                    "metal_mb",
                    "thermal",
                ] {
                    let value = line.get(name).filter(|value| match value {
                        Value::Number(_) | Value::Bool(_) => true,
                        Value::Array(values) => values.iter().all(Value::is_number),
                        _ => false,
                    });
                    if let Some(value) = value {
                        kept.insert(name.into(), value.clone());
                    }
                }
                Some(Value::Object(kept))
            }
            "hitch" => {
                let ms = number(line, "ms")?;
                let away = self.away.within(time - ms, time) > 0.0;
                if let Some(picture) = self.pictures.get_mut(&(pid, layer))
                    && !away
                {
                    picture.hitch(time, ms);
                }
                let usual = number(line, "usual_ms");
                Some(
                    json!({"type": "hitch", "t": time, "pid": pid, "layer": layer, "ms": ms, "usual_ms": usual}),
                )
            }
            "full" => {
                self.full = true;
                Some(json!({"type": "frames_full", "t": time, "pid": pid}))
            }
            _ => None,
        }
    }

    /// Everything about a picture, with times in seconds after `start`.
    pub fn summary(&self, picture: &Picture, start: f64, end: f64) -> Value {
        picture.summary(start, end, &self.away)
    }

    /// Since when the picture stands although the game draws, and for how long.
    pub fn frozen(&self, picture: &Picture) -> Option<(f64, f64)> {
        picture.frozen(&self.away)
    }

    /// Since when no new frame is shown, and for how long, while the window is
    /// in front. None as long as they come.
    pub fn silent(&self, picture: &Picture, now: f64) -> Option<(f64, f64)> {
        // a line comes at the end of its second
        let long = now - picture.last - self.away.within(picture.last, now);
        (picture.drawn() > 0 && !self.away.is_now() && long > HOLE_MS)
            .then_some((picture.last, long))
    }

    /// The game's picture: the one with the most frames, of the given
    /// processes if any of those has one.
    pub fn main(&self, game: &[u32]) -> Option<&Picture> {
        self.pictures
            .values()
            .max_by_key(|picture| (game.contains(&picture.pid), picture.drawn()))
    }
}

impl Picture {
    /// All frames, wherever the window was.
    pub fn drawn(&self) -> u64 {
        self.frames + self.behind
    }

    fn second(&mut self, time: f64, line: &Value, away: &Away) {
        let frames = count(line, "frames");
        let shown = line.get("shown").and_then(Value::as_u64);
        let shown = shown.unwrap_or(frames);
        let ms = number(line, "ms").unwrap_or(0.0);
        let since_line = time - std::mem::replace(&mut self.last_line, time);
        if shown > 0 {
            self.thaw(time - 1_000.0, away);
        }
        if shown > 0 && time - self.last > HOLE_MS {
            // the line is written at the end of its second
            let (from, to) = (self.last, time - 1_000.0);
            let long = to - from - away.within(from, to);
            if long > HOLE_MS - 1_000.0 {
                self.hole_count += 1;
                self.hole_ms += long;
                if self.holes.len() < LISTED {
                    self.holes.push((from, long));
                }
            }
        }
        if shown > 0 {
            self.last = self.last.max(time);
        }
        // the first frame after a pause began before it
        let worst = number(line, "ms_max").unwrap_or(0.0).max(1_000.0);
        if away.within(time - worst, time) > 0.0 {
            self.behind += frames;
            return;
        }
        if frames > 0 && shown == 0 {
            self.frozen_from.get_or_insert(time - 1_000.0);
        }
        self.frames += frames;
        self.shown += shown;
        self.covered_ms += if since_line > HOLE_MS {
            1_000.0
        } else {
            since_line.max(0.0)
        };
        self.missed += count(line, "missed");
        self.time_ms += shown as f64 * ms;
        self.worst_ms = self.worst_ms.max(number(line, "ms_max").unwrap_or(0.0));
        if let Some(gpu) = number(line, "gpu_ms") {
            self.gpu_ms += gpu * frames as f64;
            self.gpu_frames += frames;
        }
        for (index, more) in numbers(line, "hist").into_iter().enumerate().take(256) {
            if self.histogram.len() <= index {
                self.histogram.resize(index + 1, 0);
            }
            self.histogram[index] += more.max(0.0) as u64;
        }
        if let (width @ 1.., height @ 1..) = (count(line, "w"), count(line, "h")) {
            self.size = Some((width, height));
        }
        self.metal_mb = self.metal_mb.max(number(line, "metal_mb").unwrap_or(0.0));
    }

    fn hitch(&mut self, time: f64, ms: f64) {
        self.worst_ms = self.worst_ms.max(ms);
        self.over_50 += u64::from(ms >= 50.0);
        self.over_100 += u64::from(ms >= 100.0);
        if ms >= 50.0 && self.hitches.len() < LISTED {
            self.hitches.push((time, ms));
        }
    }

    /// Something is shown again at `time`.
    fn thaw(&mut self, time: f64, away: &Away) {
        let Some(from) = self.frozen_from.take() else {
            return;
        };
        let long = time - from - away.within(from, time);
        if long >= FROZEN_MS {
            self.freeze_count += 1;
            self.freeze_ms += long;
            if self.freezes.len() < LISTED {
                self.freezes.push((from, long));
            }
        }
    }

    /// Since when the game draws and nothing is shown, and for how long.
    fn frozen(&self, away: &Away) -> Option<(f64, f64)> {
        let from = self.frozen_from?;
        let long = self.last_line - from - away.within(from, self.last_line);
        (long >= FROZEN_MS).then_some((from, long))
    }

    /// Frames a second as the player saw them, while the picture moved.
    pub fn average_fps(&self) -> Option<f64> {
        (self.time_ms > 0.0).then(|| self.shown as f64 * 1000.0 / self.time_ms)
    }

    /// Frames a second that the game drew, shown or not.
    fn drawn_fps(&self) -> Option<f64> {
        (self.covered_ms > 0.0 && self.frames > 0)
            .then(|| self.frames as f64 * 1000.0 / self.covered_ms)
    }

    /// The frame rate over the slowest hundredth of the frames. The histogram
    /// only knows a frame's bucket, so it counts with the middle of each.
    pub fn one_percent_low(&self) -> Option<f64> {
        let all: u64 = self.histogram.iter().sum();
        if all == 0 || self.edges.is_empty() {
            return None;
        }
        let wanted = all.div_ceil(100);
        let (mut left, mut time) = (wanted, 0.0);
        for (index, frames) in self.histogram.iter().enumerate().rev() {
            let taken = left.min(*frames);
            if taken == 0 {
                continue;
            }
            let low = match index {
                0 => 0.0,
                _ => *self.edges.get(index - 1)?,
            };
            let high = self.edges.get(index).copied();
            // the last bucket has no end but the worst frame
            let high = high.unwrap_or(f64::MAX).min(self.worst_ms.max(low));
            time += taken as f64 * (low + high) / 2.0;
            left -= taken;
        }
        (time > 0.0).then(|| (wanted - left) as f64 * 1000.0 / time)
    }

    /// Everything about it, with times in seconds after `start` (Unix ms).
    fn summary(&self, start: f64, end: f64, away: &Away) -> Value {
        let after = |time: f64| round((time - start) / 1000.0);
        let list = |entries: &[(f64, f64)], name: &str, unit: f64| -> Vec<Value> {
            entries
                .iter()
                .map(|(time, long)| json!({"at_s": after(*time), name: round(long / unit)}))
                .collect()
        };
        let still = end - self.last - away.within(self.last, end);
        let frozen = self.frozen(away);
        let mut freezes = self.freezes.clone();
        freezes.extend(frozen);
        json!({
            "renderer": self.renderer,
            "pid": self.pid,
            "frames_shown": self.shown,
            "frames_drawn": self.frames,
            "frames_behind_other_windows": self.behind,
            "drawables_missed": self.missed,
            "fps_average": self.average_fps().map(round),
            "fps_drawn": self.drawn_fps().map(round),
            "fps_1_percent_low": self.one_percent_low().map(round),
            "frame_worst_ms": round(self.worst_ms),
            "gpu_ms_average": (self.gpu_frames > 0).then(|| round(self.gpu_ms / self.gpu_frames as f64)),
            "hitches_over_50_ms": self.over_50,
            "hitches_over_100_ms": self.over_100,
            "hitches": list(&self.hitches, "ms", 1.0),
            "picture_from_s": after(self.first),
            "picture_to_s": after(self.last),
            // the game went on drawing
            "frozen": {
                "times": self.freeze_count + u64::from(frozen.is_some()),
                "seconds": round((self.freeze_ms + frozen.map_or(0.0, |(_, long)| long)) / 1000.0),
                "list": list(&freezes, "seconds", 1000.0),
                "until_the_end_from_s": frozen.map(|(from, _)| after(from)),
            },
            "nothing_shown": {
                "times": self.hole_count,
                "seconds": round(self.hole_ms / 1000.0),
                "list": list(&self.holes, "seconds", 1000.0),
                "seconds_before_the_end": round(still.max(0.0) / 1000.0),
            },
            "width": self.size.map(|size| size.0),
            "height": self.size.map(|size| size.1),
            "metal_memory_mb_most": round(self.metal_mb),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::runtime::tests::Folder;
    use super::*;
    use std::io::Write;

    fn second(t: u64, frames: u64, ms: f64, hist: [u64; 4]) -> String {
        json!({"type": "second", "t": t, "layer": 1, "frames": frames, "shown": frames, "ms": ms,
            "ms_max": ms * 1.5, "missed": 1, "hist": hist, "gpu_ms": 8.0, "w": 1920, "h": 1080, "vsync": true,
            "new_field": "x"})
        .to_string()
    }

    const START: &str = r#"{"type":"start","v":1,"t":1000,"pid":7,"program":"a.exe","renderer":"dxmt","hist_ms":[10,20,40]}"#;

    #[test]
    fn follows_a_growing_record() {
        let folder = Folder::new();
        let mut frames = Frames::new(&folder.0);
        assert!(frames.read().is_empty());
        let mut file = File::create(folder.0.join("frames-7.jsonl")).unwrap();
        std::fs::write(folder.0.join("frames-x.jsonl"), START).unwrap();
        let line = second(2000, 60, 16.0, [0, 60, 0, 0]);
        let (first, rest) = line.split_at(20);
        write!(file, "{START}\n{first}").unwrap();
        assert_eq!(frames.read().len(), 1);
        assert!(frames.main(&[]).is_none());
        writeln!(file, "{rest}\nnot json\n{{\"type\":\"news\"}}").unwrap();
        let kept = frames.read();
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0]["frames"], 60);
        assert_eq!(kept[0].get("new_field"), None, "only what is known");
        let picture = frames.main(&[]).unwrap();
        assert_eq!((picture.frames, picture.renderer.as_str()), (60, "dxmt"));
    }

    fn record(lines: &[String]) -> Frames {
        let folder = Folder::new();
        let text = format!("{START}\n{}\n", lines.join("\n"));
        std::fs::write(folder.0.join("frames-7.jsonl"), text).unwrap();
        let mut frames = Frames::new(&folder.0);
        frames.read();
        frames
    }

    #[test]
    fn counts_averages_lows_hitches_and_holes() {
        let hitch = |t: u64, ms: f64| {
            json!({"type": "hitch", "t": t, "layer": 1, "ms": ms, "usual_ms": 10.0}).to_string()
        };
        let frames = record(&[
            second(2000, 100, 10.0, [0, 99, 0, 1]),
            hitch(2500, 60.0),
            hitch(2600, 120.0),
            hitch(2700, 30.0),
            second(3000, 100, 10.0, [0, 99, 0, 1]),
            // five seconds of nothing
            second(9000, 100, 10.0, [0, 100, 0, 0]),
        ]);
        let picture = frames.main(&[]).unwrap();
        assert_eq!(picture.average_fps().map(round), Some(100.0));
        // 3 of 300: two in the open bucket (40..120) and one in 10..20
        let low = 3.0 * 1000.0 / (80.0 + 80.0 + 15.0);
        assert_eq!(picture.one_percent_low().map(round), Some(round(low)));
        let summary = frames.summary(picture, 1000.0, 12_000.0);
        assert_eq!(summary["hitches_over_50_ms"], 2);
        assert_eq!(summary["hitches_over_100_ms"], 1);
        assert_eq!(summary["frame_worst_ms"], 120.0);
        assert_eq!(summary["hitches"][1], json!({"at_s": 1.6, "ms": 120.0}));
        assert_eq!(summary["gpu_ms_average"], 8.0);
        assert_eq!(summary["drawables_missed"], 3);
        assert_eq!(summary["nothing_shown"]["times"], 1);
        assert_eq!(summary["nothing_shown"]["seconds"], 5.0);
        assert_eq!(summary["nothing_shown"]["list"][0]["at_s"], 2.0);
        assert_eq!(summary["nothing_shown"]["seconds_before_the_end"], 3.0);
    }

    #[test]
    fn sees_that_no_new_frame_comes() {
        let mut frames = record(&[second(2000, 100, 10.0, [0, 100, 0, 0])]);
        let silent = |frames: &Frames, now| frames.silent(frames.main(&[]).unwrap(), now);
        assert_eq!(silent(&frames, 3_500.0), None);
        assert_eq!(silent(&frames, 17_000.0), Some((2_000.0, 15_000.0)));
        // the user is elsewhere, where games pause; that time doesn't count
        frames.front(2_000.0, true);
        frames.front(17_000.0, false);
        assert_eq!(silent(&frames, 40_000.0), None);
        frames.front(41_000.0, true);
        assert_eq!(silent(&frames, 42_000.0), None);
        assert_eq!(silent(&frames, 56_000.0), Some((2_000.0, 15_000.0)));
    }

    #[test]
    fn a_pause_behind_other_windows_is_no_slow_frame() {
        let folder = Folder::new();
        let mut frames = Frames::new(&folder.0);
        let mut text = format!("{START}\n");
        let mut read = |frames: &mut Frames, lines: &[String]| {
            text.push_str(&format!("{}\n", lines.join("\n")));
            std::fs::write(folder.0.join("frames-7.jsonl"), &text).unwrap();
            frames.read();
        };
        let pause = |t: u64| {
            json!({"type": "second", "t": t, "layer": 1, "frames": 1, "ms": 60_000.0,
                "ms_max": 60_000.0, "hist": [0, 0, 0, 1]})
            .to_string()
        };
        let hitch = json!({"type": "hitch", "t": 70_500, "layer": 1, "ms": 60_000.0}).to_string();
        // behind Hydra while it starts
        frames.front(1_500.0, false);
        read(&mut frames, &[second(2_000, 10, 100.0, [0, 0, 0, 10])]);
        frames.front(2_500.0, true);
        read(&mut frames, &[second(4_000, 100, 10.0, [0, 100, 0, 0])]);
        frames.front(9_500.0, true);
        read(&mut frames, &[second(9_000, 100, 10.0, [0, 100, 0, 0])]);
        // the user goes elsewhere for a minute
        frames.front(10_500.0, false);
        frames.front(69_500.0, false);
        frames.front(70_400.0, true);
        read(&mut frames, &[hitch, pause(71_000)]);
        read(&mut frames, &[second(72_000, 100, 10.0, [0, 100, 0, 0])]);
        let picture = frames.main(&[]).unwrap();
        assert_eq!((picture.frames, picture.drawn()), (300, 311));
        let summary = frames.summary(picture, 1_000.0, 72_000.0);
        assert_eq!(summary["fps_average"], 100.0);
        assert_eq!(summary["frame_worst_ms"], 15.0);
        assert_eq!(summary["hitches_over_50_ms"], 0);
        // a pause in front still counts
        assert_eq!(summary["nothing_shown"]["times"], 1);
        assert_eq!(summary["nothing_shown"]["seconds"], 4.0);
        assert_eq!(summary["frames_behind_other_windows"], 11);
    }

    fn unseen(t: u64, frames: u64, shown: u64, ms: Option<f64>) -> String {
        json!({"type": "second", "t": t, "layer": 1, "frames": frames, "shown": shown, "ms": ms,
            "ms_max": ms, "hist": [0, shown, 0, 0]})
        .to_string()
    }

    #[test]
    fn a_picture_that_stands_still_is_no_fast_game() {
        let mut lines = vec![second(2_000, 100, 10.0, [0, 100, 0, 0])];
        lines.push(unseen(3_000, 386, 28, Some(10.0)));
        lines.extend((4..=9).map(|t| unseen(t * 1_000, 600, 0, None)));
        let frames = record(&lines);
        let picture = frames.main(&[]).unwrap();
        assert_eq!(frames.frozen(picture), Some((3_000.0, 6_000.0)));
        let summary = frames.summary(picture, 1_000.0, 9_000.0);
        assert_eq!(summary["fps_average"], 100.0);
        assert_eq!(summary["frames_shown"], 128);
        assert_eq!(summary["frames_drawn"], 4_086);
        assert_eq!(summary["fps_drawn"], 510.8);
        assert_eq!(summary["picture_to_s"], 2.0);
        assert_eq!(summary["frozen"]["times"], 1);
        assert_eq!(summary["frozen"]["seconds"], 6.0);
        assert_eq!(summary["frozen"]["until_the_end_from_s"], 2.0);
        assert_eq!(summary["nothing_shown"]["seconds_before_the_end"], 6.0);

        // and it moves again
        lines.push(second(10_000, 100, 10.0, [0, 100, 0, 0]));
        let frames = record(&lines);
        let picture = frames.main(&[]).unwrap();
        assert_eq!(frames.frozen(picture), None);
        let summary = frames.summary(picture, 1_000.0, 10_000.0);
        assert_eq!(
            summary["frozen"]["list"],
            json!([{"at_s": 2.0, "seconds": 6.0}])
        );
        assert!(summary["frozen"]["until_the_end_from_s"].is_null());
        assert_eq!(summary["nothing_shown"]["times"], 1);
    }

    #[test]
    fn a_hidden_window_isnt_frozen() {
        let folder = Folder::new();
        let mut frames = Frames::new(&folder.0);
        frames.front(1_000.0, true);
        frames.front(2_000.0, true);
        frames.front(3_000.0, false);
        let lines: Vec<_> = (2..=20)
            .map(|t| match t {
                2 => second(2_000, 100, 10.0, [0, 100, 0, 0]),
                t => unseen(t * 1_000, 60, 0, None),
            })
            .collect();
        let text = format!("{START}\n{}\n", lines.join("\n"));
        std::fs::write(folder.0.join("frames-7.jsonl"), text).unwrap();
        frames.read();
        let picture = frames.main(&[]).unwrap();
        assert_eq!(frames.frozen(picture), None);
        assert_eq!(picture.behind, 18 * 60);
    }

    #[test]
    fn takes_the_games_picture_and_not_its_launchers() {
        let mut frames = record(&[second(2000, 500, 2.0, [500, 0, 0, 0])]);
        frames.pictures.insert(
            (9, 1),
            Picture {
                pid: 9,
                frames: 3,
                ..Picture::default()
            },
        );
        assert_eq!(frames.main(&[9]).unwrap().pid, 9);
        assert_eq!(frames.main(&[1]).unwrap().pid, 7);
    }

    #[test]
    fn says_nothing_it_does_not_know() {
        let line = r#"{"type":"second","t":2000,"layer":1,"frames":0,"gpu_ms":null}"#;
        let frames = record(&[line.to_string()]);
        let summary = frames.summary(frames.main(&[]).unwrap(), 1000.0, 2000.0);
        assert_eq!(summary["frozen"]["times"], 0);
        for unknown in [
            "fps_average",
            "fps_drawn",
            "fps_1_percent_low",
            "gpu_ms_average",
            "width",
        ] {
            assert!(summary[unknown].is_null(), "{unknown}");
        }
    }
}
