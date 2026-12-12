//! Where in the code something happened: file names and stack frames without
//! anything of the PC they were built or run on.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

const MAX_FRAMES: usize = 40;
const MAX_FUNCTION: usize = 200;

/// One stack frame, as the crash file keeps it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Frame {
    pub function: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
}

impl Frame {
    /// The place itself, when nothing names its function. PostHog groups
    /// errors by function and file, so the line is part of the name.
    pub fn at(file: &str, line: u32) -> Self {
        let name = file.rsplit('/').next().unwrap_or(file);
        Frame {
            function: format!("{name}:{line}"),
            file: Some(file.to_string()),
            line: Some(line),
        }
    }

    fn in_app(&self) -> bool {
        match &self.file {
            Some(file) => file.starts_with("crates/hydra-"),
            None => self.function.trim_start_matches('<').starts_with("hydra"),
        }
    }
}

/// A source file without the folders of the PC that built it:
/// `crates/<crate>/src/..`, `<crate>-<version>/src/..` (Cargo's registry) or
/// `library/..` (Rust's own). Anything else keeps only the file's name.
pub fn clean_file(raw: &str) -> String {
    let file = raw.replace('\\', "/");
    if let Some((_, rest)) = file.split_once("/registry/src/") {
        // <index>/<crate>-<version>/src/..
        if let Some((_, rest)) = rest.split_once('/') {
            return rest.to_string();
        }
    }
    if let Some(at) = file.rfind("/crates/") {
        return file[at + 1..].to_string();
    }
    if file.starts_with("crates/") || file.starts_with("library/") {
        return file;
    }
    if file.contains("/rustc/")
        && let Some(at) = file.find("/library/")
    {
        return file[at + 1..].to_string();
    }
    file.rsplit('/').next().unwrap_or_default().to_string()
}

/// Code whose name says which download host or debrid service is used: it is
/// never sent.
fn names_a_service(text: &str) -> bool {
    const PARTS: [&str; 4] = ["hosters", "debrid", "hoster_browser", "torbox"];
    PARTS.iter().any(|part| text.contains(part))
}

/// Whether a file (already clean) may be sent.
pub fn is_public(file: &str) -> bool {
    !names_a_service(file)
}

/// A panic's place (already clean) as it may be sent.
pub fn public_place(file: String, line: u32) -> (String, u32) {
    if is_public(&file) {
        (file, line)
    } else {
        ("other".into(), 0)
    }
}

/// A symbol without its `::h0123456789abcdef` hash. `None` when it isn't one
/// (unresolved, or a path).
fn clean_function(raw: &str) -> Option<String> {
    let mut symbol = raw.trim();
    if let Some(at) = symbol.rfind("::h")
        && symbol.len() - at == 19
        && symbol[at + 3..].bytes().all(|b| b.is_ascii_hexdigit())
    {
        symbol = &symbol[..at];
    }
    if symbol.is_empty() || symbol == "<unknown>" || symbol.contains(['/', '\\', '@', '"']) {
        return None;
    }
    Some(symbol.chars().take(MAX_FUNCTION).collect())
}

/// The frames every panic goes through before the code that panicked.
fn is_panic_frame(function: &str) -> bool {
    const PREFIXES: [&str; 10] = [
        "std::panicking",
        "std::sys::backtrace",
        "std::backtrace",
        "core::panicking",
        "core::result::unwrap_failed",
        "core::option::",
        "core::cell::panic",
        "alloc::boxed",
        "rust_begin_unwind",
        "__rust",
    ];
    let function = function.trim_start_matches('<');
    PREFIXES.iter().any(|p| function.starts_with(p)) || function.contains("panic_hook")
}

/// A captured backtrace's frames, the panicking function first. `file` and
/// `line` are the panic's own place (already clean): they are there even when
/// the build has no symbols.
pub fn frames(backtrace: &str, file: &str, line: u32) -> Vec<Frame> {
    let mut frames: Vec<Frame> = Vec::new();
    let mut named = false;
    for text in backtrace.lines().map(str::trim_start) {
        if let Some((index, symbol)) = text.split_once(": ")
            && !index.is_empty()
            && index.bytes().all(|b| b.is_ascii_digit())
        {
            // Rust's short backtrace: between the two markers
            if symbol.contains("__rust_end_short_backtrace") {
                frames.clear();
                named = false;
                continue;
            }
            if symbol.contains("__rust_begin_short_backtrace") {
                break;
            }
            let function = clean_function(symbol);
            named = function.is_some();
            if let Some(function) = function {
                frames.push(Frame {
                    function,
                    file: None,
                    line: None,
                });
            }
        } else if let Some(at) = text.strip_prefix("at ")
            && named
            && let Some(frame) = frames.last_mut()
        {
            // <file>:<line>[:<column>], the file may hold a drive's colon
            let mut parts = at.rsplitn(3, ':');
            let (last, middle, first) = (parts.next(), parts.next(), parts.next());
            let number = |text: Option<&str>| text.and_then(|t| t.trim().parse::<u32>().ok());
            let place = match (number(middle), number(last), first) {
                (Some(line), Some(_), Some(file)) => Some((file, line)),
                (None, Some(line), _) => at
                    .rsplit_once(':')
                    .map(|(file, _)| file)
                    .map(|file| (file, line)),
                _ => None,
            };
            if let Some((file, line)) = place {
                frame.file = Some(clean_file(file));
                frame.line = Some(line);
            }
        }
    }
    let start = frames
        .iter()
        .position(|f| !is_panic_frame(&f.function))
        .unwrap_or(frames.len());
    frames.drain(..start);
    frames.retain(|f| !names_a_service(&f.function) && f.file.as_deref().is_none_or(is_public));
    frames.truncate(MAX_FRAMES);
    match frames.first_mut() {
        Some(top) if top.file.as_deref().is_none_or(|f| f == file) => {
            top.file = Some(file.to_string());
            top.line = Some(line);
        }
        _ => frames.insert(0, Frame::at(file, line)),
    }
    frames
}

/// PostHog's `$exception_list`. `frames`: the failing function first.
pub fn exception(
    kind: &str,
    value: &str,
    handled: bool,
    synthetic: bool,
    frames: &[Frame],
) -> Value {
    // PostHog wants the entry point first and the failing function last
    let frames: Vec<Value> = frames
        .iter()
        .rev()
        .map(|f| {
            let mut frame = json!({
                "platform": "custom",
                "lang": "rust",
                "function": f.function,
                "in_app": f.in_app(),
                "resolved": true,
            });
            if let (Some(file), Some(object)) = (&f.file, frame.as_object_mut()) {
                object.insert("filename".into(), json!(file));
                object.insert("lineno".into(), json!(f.line));
            }
            frame
        })
        .collect();
    json!([{
        "type": kind,
        "value": value,
        "mechanism": { "handled": handled, "synthetic": synthetic },
        "stacktrace": { "type": "raw", "frames": frames },
    }])
}
