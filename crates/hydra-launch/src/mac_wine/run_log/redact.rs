//! Takes personal data out of what a run's logs get, before it is written:
//! the user's name and folders, account names and ids, addresses, tokens, the
//! Mac's name and serial number. What a pattern can't know (names) is given
//! as words of this Mac; secrets of a launch are learned from its arguments.
//!
//! It rather takes too much than too little: a log that says `[ID]` where a
//! harmless number was is still of use.

use std::borrow::Cow;
use std::path::Path;
use std::sync::OnceLock;

use regex::{Captures, Regex};
use serde_json::{Map, Value};

const SECRET: &str = "[REDACTED]";
const USER: &str = "[USER]";
const ACCOUNT: &str = "[ACCOUNT]";
const COMPUTER: &str = "[COMPUTER]";
const ID: &str = "[ID]";
/// A name this short is part of too many words to be looked for by itself.
/// Folders of the user are found by their place.
const SHORTEST: usize = 3;
/// From here on a name also counts inside of another word (`anna_backup`).
const UNMISTAKABLE: usize = 5;

struct Patterns {
    home: Regex,
    volume: Regex,
    steam_id: Regex,
    steam_folder: Regex,
    named: Regex,
    option: Regex,
    login: Regex,
    hex_id: Regex,
    ip: Regex,
    ip6: Regex,
    mac: Regex,
    opaque: Regex,
    address: Regex,
}

fn patterns() -> &'static Patterns {
    static PATTERNS: OnceLock<Patterns> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        let new = |text: &str| Regex::new(text).expect("a valid pattern");
        Patterns {
            home: new(r#"(?i)([/\\]+(?:users|home)[/\\]+)((?:[^/\\"'<>|:*?\r\n]|'\p{L})+)"#),
            volume: new(r#"(?i)([/\\]+volumes[/\\]+)((?:[^/\\"'<>|:*?\r\n]|'\p{L})+)"#),
            steam_id: new(r"\b7656119\d{10}\b|\[?\b[UGIMPCgT]:[0-5]:\d{3,}\]?|\bSTEAM_[0-5]:[01]:\d+"),
            steam_folder: new(r"(?i)(userdata[/\\]+)\d+"),
            named: new(concat!(
                r#"(?i)\b((?:steam|epic|rockstar|social ?club|ubisoft|uplay|origin|ea|gog|xbox|psn|battle\.?net|discord)?"#,
                r#"[ _-]?(?:account|user|persona|profile|player|display|login|member|machine|device|host|computer)"#,
                r#"[ _-]?(?:name|id|guid|tag|login)|(?:steam|epic|rockstar|social ?club|ubisoft|uplay|discord)[ _-]?(?:id|name|user)"#,
                r#"|nick ?name|gamer ?tag|serial(?:[ _-]?(?:number|no))?|account|username)"#,
                r#"("?\s*[=:]\s*)("[^"\r\n]*"|'[^'\r\n]*'|[^\s,;&"'<>\])}]+)"#
            )),
            option: new(concat!(
                r#"(?i)((?:^|[\s"'])[-+/]{1,2}[a-z0-9_-]*(?:auth|pass|pwd|token|secret|ticket|login|user|account|session|credential|license|cd_?key|api_?key)[a-z0-9_-]*)"#,
                r#"([=:]|\s+)("[^"\r\n]*"|'[^'\r\n]*'|[^\s"']+)"#
            )),
            login: new(r#"(?i)((?:^|[\s"'])[-+/]{1,2}login\s+)(\S+)(\s+)([^\s"'-][^\s"']*)"#),
            hex_id: new(r"\b[0-9A-Fa-f]{32}\b"),
            ip: new(r"\b(?:(?:25[0-5]|2[0-4]\d|1?\d?\d)\.){3}(?:25[0-5]|2[0-4]\d|1?\d?\d)\b"),
            ip6: new(r"(?i)\b(?:[0-9a-f]{1,4}:){7}[0-9a-f]{1,4}\b|\b(?:fe80|fd[0-9a-f]{2}|2[0-9a-f]{3})(?::[0-9a-f]{0,4}){2,7}"),
            mac: new(r"(?i)\b[0-9a-f]{2}(?::[0-9a-f]{2}){5}\b|\b[0-9a-f]{2}(?:-[0-9a-f]{2}){5}\b"),
            address: new(r#"([A-Za-z][A-Za-z0-9+.-]*://[^\s?"'<>]*)\?[^\s"'<>]+"#),
            opaque: new(r"[A-Za-z0-9+_-]{40,}={0,2}"),
        }
    })
}

/// A word to take out, in any case of letters.
#[derive(Clone, Debug)]
struct Word {
    pattern: Regex,
    /// Letters around it make it another word.
    whole: bool,
    replacement: &'static str,
    length: usize,
}

/// What knows this Mac's names, and the secrets of one launch.
#[derive(Clone, Debug, Default)]
pub struct Redactor {
    words: Vec<Word>,
}

/// The names to look for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Names {
    /// The home folder, wherever it is.
    pub home: Option<String>,
    /// The short and the full name of the user.
    pub user: Vec<String>,
    /// Names and ids of the user's accounts.
    pub accounts: Vec<String>,
    /// The Mac's names, its serial number and its UUID.
    pub computer: Vec<String>,
}

impl Redactor {
    pub fn new(names: &Names) -> Redactor {
        let mut redactor = Redactor::default();
        if let Some(home) = names.home.as_deref().filter(|home| home.len() > 1) {
            redactor.add(home, "~");
            redactor.add(&home.replace('/', "\\"), "~");
            redactor.add(&home.replace('/', "\\\\"), "~");
        }
        for name in &names.user {
            redactor.add(name, USER);
        }
        for name in &names.accounts {
            redactor.add(name, ACCOUNT);
        }
        for name in &names.computer {
            redactor.add(name, COMPUTER);
            // "Ann's Mac" is "Anns-Mac" on the network
            let network: String = name
                .chars()
                .filter(|c| !matches!(c, '\'' | '\u{2019}'))
                .map(|c| if c == ' ' { '-' } else { c })
                .collect();
            redactor.add(&network, COMPUTER);
        }
        redactor
    }

    fn add(&mut self, word: &str, replacement: &'static str) {
        let word = word.trim();
        let length = word.chars().count();
        if length < SHORTEST {
            return;
        }
        let pattern = format!("(?i){}", regex::escape(word));
        if self.words.iter().any(|w| w.pattern.as_str() == pattern) {
            return;
        }
        let Ok(pattern) = Regex::new(&pattern) else {
            return;
        };
        self.words.push(Word {
            pattern,
            whole: length < UNMISTAKABLE,
            replacement,
            length,
        });
        // a name in a longer one must not spoil that
        self.words.sort_by_key(|w| std::cmp::Reverse(w.length));
    }

    /// Shows a folder as `name`: what leads to it can hold names that only
    /// the user knows, as can the folder itself.
    pub fn place(&mut self, folder: &Path, name: &'static str) {
        let real = folder.canonicalize().ok();
        for folder in [Some(folder), real.as_deref()].into_iter().flatten() {
            if folder.parent().is_none() {
                continue;
            }
            let path = folder.to_string_lossy();
            for path in [
                path.to_string(),
                path.replace('/', "\\"),
                path.replace('/', "\\\\"),
            ] {
                self.add(&path, name);
            }
        }
        for word in &mut self.words {
            // not the start of another folder's name
            word.whole |= word.replacement == name;
        }
    }

    /// Text without anything personal in it.
    pub fn text(&self, text: &str) -> String {
        let p = patterns();
        // a UTF-16 text on a byte stream has a zero after each letter
        let mut out = if text.contains('\0') {
            text.replace('\0', "")
        } else {
            text.to_string()
        };
        for word in &self.words {
            word.replace(&mut out);
        }
        out = hydra_core::logger::redact(&out).into_owned();
        let mut replace = |pattern: &Regex, with: &dyn Fn(&Captures<'_>) -> String| {
            if let Cow::Owned(new) = pattern.replace_all(&out, |c: &Captures<'_>| with(c)) {
                out = new;
            }
        };
        replace(&p.address, &|c| format!("{}?{SECRET}", &c[1]));
        replace(&p.home, &|c| match c[2].to_lowercase().as_str() {
            "public" | "shared" | "default" | "steamuser" => c[0].to_string(),
            _ => format!("{}{USER}", &c[1]),
        });
        replace(&p.volume, &|c| format!("{}[DISK]", &c[1]));
        replace(&p.steam_id, &|_| ID.into());
        replace(&p.steam_folder, &|c| format!("{}{ID}", &c[1]));
        replace(&p.login, &|c| format!("{}{SECRET}{}{SECRET}", &c[1], &c[3]));
        replace(&p.option, &|c| {
            // `-user -windowed`: the next word is an option of its own
            if c[2].trim().is_empty() && c[3].starts_with(['-', '+']) {
                c[0].to_string()
            } else {
                format!("{}{}{SECRET}", &c[1], &c[2])
            }
        });
        replace(&p.named, &|c| format!("{}{}{SECRET}", &c[1], &c[2]));
        replace(&p.hex_id, &|_| ID.into());
        replace(&p.mac, &|_| "[MAC]".into());
        replace(&p.ip6, &|_| "[IP]".into());
        replace(&p.ip, &|c| match &c[0] {
            "127.0.0.1" | "0.0.0.0" => c[0].to_string(),
            _ => "[IP]".into(),
        });
        replace(&p.opaque, &|c| {
            let has = |test: fn(&char) -> bool| c[0].chars().any(|c| test(&c));
            let mixed = has(char::is_ascii_digit)
                && has(char::is_ascii_uppercase)
                && has(char::is_ascii_lowercase);
            // `_ZN4dxvk...`: a C++ name in a crash message
            if mixed && !c[0].starts_with("_Z") {
                SECRET.into()
            } else {
                c[0].to_string()
            }
        });
        out
    }

    /// A program's arguments. Values of those that name a secret go, and
    /// count as secrets in everything written from now on.
    pub fn arguments(&mut self, arguments: &[String]) -> Vec<String> {
        let mut shown = Vec::new();
        let mut hidden = 0;
        for argument in arguments {
            let plain = argument.trim_matches('"');
            if hidden > 0 {
                hidden -= 1;
                if !plain.starts_with(['-', '+']) {
                    self.learn(plain);
                    shown.push(SECRET.to_string());
                    continue;
                }
                hidden = 0;
            }
            let (name, value) = match plain.split_once(['=', ':']) {
                Some((name, value)) => (name, Some(value)),
                None => (plain, None),
            };
            if names_a_secret(name) {
                match value {
                    Some(value) => {
                        self.learn(value.trim_matches('"'));
                        shown.push(format!("{name}={SECRET}"));
                        continue;
                    }
                    // Steam's takes the name and the password
                    None if name.trim_start_matches(['-', '+', '/']) == "login" => hidden = 2,
                    None if name.starts_with(['-', '+', '/']) => hidden = 1,
                    None => {}
                }
            }
            shown.push(argument.clone());
        }
        // by themselves they are fine; the names of this Mac are not
        shown.iter().map(|argument| self.text(argument)).collect()
    }

    /// The value of a variable for the log.
    pub fn variable(&mut self, name: &str, value: &str) -> String {
        if names_a_secret(name) {
            self.learn(value);
            return SECRET.into();
        }
        self.text(value)
    }

    fn learn(&mut self, secret: &str) {
        // "1" or "true" isn't one
        if secret.chars().count() >= UNMISTAKABLE - 1 {
            self.add(secret, SECRET);
        }
    }

    /// Every text of a JSON value; its keys are ours.
    pub fn json(&self, value: &mut Value) {
        match value {
            Value::String(text) => *text = self.text(text),
            Value::Array(values) => values.iter_mut().for_each(|value| self.json(value)),
            Value::Object(map) => map.values_mut().for_each(|value| self.json(value)),
            _ => {}
        }
    }
}

impl Word {
    fn replace(&self, text: &mut String) {
        let replaced = self.pattern.replace_all(text, |c: &Captures<'_>| {
            let found = c.get(0).expect("the whole match");
            let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
            let inside = letter(text[..found.start()].chars().next_back())
                || letter(text[found.end()..].chars().next());
            if self.whole && inside {
                found.as_str().to_string()
            } else {
                self.replacement.to_string()
            }
        });
        if let Cow::Owned(new) = replaced {
            *text = new;
        }
    }
}

fn names_a_secret(name: &str) -> bool {
    let name = name.to_lowercase().replace(['_', '-', '+', '/'], "");
    [
        "auth",
        "pass",
        "pwd",
        "token",
        "secret",
        "ticket",
        "login",
        "user",
        "account",
        "session",
        "credential",
        "license",
        "cdkey",
        "apikey",
        "email",
        "cookie",
        "epicid",
        "steamid",
        "nickname",
        "persona",
    ]
    .iter()
    .any(|part| name.contains(part))
}

/// The values of these keys in Valve's text format, wherever they are.
fn vdf_values(text: &str, keys: &[&str]) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split('"').skip(1).step_by(2);
            let key = parts.next()?;
            let value = parts.next()?;
            keys.iter()
                .any(|wanted| wanted.eq_ignore_ascii_case(key))
                .then(|| value.to_string())
        })
        .collect()
}

/// The account names in Steam's list of who signed in here. Nothing else of
/// that folder is read.
fn steam_accounts(steam: &Path) -> Vec<String> {
    std::fs::read_to_string(steam.join("config/loginusers.vdf"))
        .map(|text| vdf_values(&text, &["AccountName", "PersonaName"]))
        .unwrap_or_default()
}

fn output(program: &str, arguments: &[&str]) -> Option<String> {
    let output = hydra_core::process::command(program)
        .args(arguments)
        .stdin(std::process::Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    Some(text.trim().to_string()).filter(|text| !text.is_empty())
}

fn computer() -> Vec<String> {
    let mut names = Vec::new();
    for name in ["ComputerName", "LocalHostName", "HostName"] {
        names.extend(output("/usr/sbin/scutil", &["--get", name]));
    }
    let host = output("/bin/hostname", &[]).unwrap_or_default();
    names.extend(host.split('.').next().map(str::to_string));
    names.push(host);
    let registry = output("/usr/sbin/ioreg", &["-rd1", "-c", "IOPlatformExpertDevice"]);
    for line in registry.unwrap_or_default().lines() {
        if line.contains("IOPlatformSerialNumber") || line.contains("IOPlatformUUID") {
            names.extend(line.split('"').nth(3).map(str::to_string));
        }
    }
    // not personal, and part of other texts
    names.retain(|name| {
        ![
            "localhost",
            "mac",
            "macbook",
            "macbook pro",
            "macbook air",
            "mac mini",
        ]
        .contains(&name.to_lowercase().as_str())
    });
    names
}

fn full_name() -> Option<String> {
    // SAFETY: getpwuid_r fills `entry`, whose texts lie in `buffer`, which
    // outlives their use here.
    unsafe {
        let mut entry: libc::passwd = std::mem::zeroed();
        let mut buffer = vec![0 as libc::c_char; 4096];
        let mut found = std::ptr::null_mut();
        let failed = libc::getpwuid_r(
            libc::getuid(),
            &mut entry,
            buffer.as_mut_ptr(),
            buffer.len(),
            &mut found,
        );
        if failed != 0 || found.is_null() || entry.pw_gecos.is_null() {
            return None;
        }
        let name = std::ffi::CStr::from_ptr(entry.pw_gecos).to_string_lossy();
        Some(name.into_owned()).filter(|name| !name.trim().is_empty())
    }
}

/// The names of this Mac and its user. Runs small programs of macOS, so once.
pub fn names_of_this_mac() -> Names {
    static COMPUTER: OnceLock<Vec<String>> = OnceLock::new();
    let home = std::env::var("HOME").ok();
    let mut user: Vec<String> = ["USER", "LOGNAME"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .collect();
    if let Some(full) = full_name() {
        // the parts too: a game shows a first name
        user.extend(full.split_whitespace().map(str::to_string));
        user.push(full);
    }
    // the Windows Steam client's folder isn't read, not even for this: its ids
    // and names are found by their form only
    let accounts = hydra_core::steam_apps::steam_location()
        .iter()
        .flat_map(|steam| steam_accounts(steam))
        .collect();
    Names {
        home,
        user,
        accounts,
        computer: COMPUTER.get_or_init(computer).clone(),
    }
}

/// The texts in a record of Hydra's that name the user, at any depth.
pub fn account_names(record: &Map<String, Value>) -> Vec<String> {
    fn collect(key: &str, value: &Value, found: &mut Vec<String>) {
        const KEYS: [&str; 10] = [
            "id",
            "userid",
            "username",
            "displayname",
            "email",
            "accountid",
            "epicaccountid",
            "steamid",
            "nickname",
            "hydraid",
        ];
        match value {
            Value::String(text) if KEYS.contains(&key.to_lowercase().as_str()) => {
                found.push(text.clone());
            }
            Value::Object(map) => map
                .iter()
                .for_each(|(key, value)| collect(key, value, found)),
            Value::Array(values) => values.iter().for_each(|value| collect(key, value, found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    for (key, value) in record {
        collect(key, value, &mut found);
    }
    found
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Everything here is made up.
    pub(crate) const PERSONAL: [&str; 17] = [
        "zelda.quimby",
        "Quimby",
        "zq_plays",
        "Princess Zed",
        "Zeldas-Moonbook",
        "Zelda\u{2019}s Moonbook",
        "C02FAKESERIAL",
        "76561190000000001",
        "[U:1:39734273]",
        "zelda@example.org",
        "0123456789abcdef0123456789ABCDEF",
        "hunter2hunter2",
        "exchange-code-made-up",
        "192.168.7.23",
        "aa:bb:cc:dd:ee:ff",
        "eyJhbGciOi.eyJzdWIiOi.c2lnbmF0dXJl",
        "Zq3kP0fAkE9sEcReTvAlUe7LoNgEnOuGh2BeOpAqUe5x",
    ];

    pub(crate) fn made_up() -> Names {
        Names {
            home: Some("/Users/zelda.quimby".into()),
            user: vec![
                "zelda.quimby".into(),
                "Zelda Quimby".into(),
                "Zelda".into(),
                "Quimby".into(),
            ],
            accounts: vec!["zq_plays".into(), "Princess Zed".into()],
            computer: vec!["Zelda\u{2019}s Moonbook".into(), "C02FAKESERIAL".into()],
        }
    }

    pub(crate) fn assert_clean(text: &str) {
        for secret in PERSONAL {
            assert!(
                !text.to_lowercase().contains(&secret.to_lowercase()),
                "{secret} is in: {text}"
            );
        }
    }

    #[test]
    fn takes_out_every_made_up_secret_in_any_surroundings() {
        let mut redactor = Redactor::new(&made_up());
        // these have no form of their own: only the launch tells
        redactor.learn("hunter2hunter2");
        redactor.learn("exchange-code-made-up");
        for secret in PERSONAL {
            for around in [
                "{}",
                "err:module: loading {} failed",
                r#"{"value":"{}","n":1}"#,
                r"C:\Games\{}\save.dat",
                "path=/data/{}/x",
                "<{}>",
                "https://example.org/?q={}&b=1",
            ] {
                assert_clean(&redactor.text(&around.replace("{}", secret)));
            }
        }
    }

    #[test]
    fn finds_the_home_folder_in_every_spelling() {
        let redactor = Redactor::new(&made_up());
        for (path, wanted) in [
            ("/Users/zelda.quimby/Games/a.exe", "~/Games/a.exe"),
            (r"Z:\Users\zelda.quimby\Games\a.exe", r"Z:~\Games\a.exe"),
            (r"Z:\\Users\\Zelda.Quimby\\Games", r"Z:~\\Games"),
            (r"C:\users\zelda.quimby\AppData", r"C:~\AppData"),
        ] {
            assert_eq!(redactor.text(path), wanted);
        }
        // nobody told it these names
        let nobody = Redactor::default();
        assert_eq!(nobody.text("/Users/someone/x"), "/Users/[USER]/x");
        assert_eq!(nobody.text(r"C:\users\some one\x"), r"C:\users\[USER]\x");
        assert_eq!(nobody.text("/Volumes/Ann's disk/x"), "/Volumes/[DISK]/x");
        assert_eq!(nobody.text("'/Users/o'neil' x"), "'/Users/[USER]' x");
        assert_eq!(nobody.text(r"C:\users\Public\x"), r"C:\users\Public\x");
    }

    #[test]
    fn hides_the_credentials_of_a_launch_and_remembers_them() {
        let mut redactor = Redactor::default();
        let arguments: Vec<String> = [
            "/games/a.exe",
            "-windowed",
            "-AUTH_PASSWORD=exchange-code-made-up",
            "-epicusername=zq_plays",
            "-login",
            "zq_plays",
            "hunter2hunter2",
            "--password",
            "another made up one",
            "-dx11",
            "-nouser",
            "-ResX=1920",
        ]
        .map(String::from)
        .to_vec();
        let shown = redactor.arguments(&arguments).join(" ");
        assert_clean(&shown);
        assert!(!shown.contains("another"));
        for kept in ["/games/a.exe", "-windowed", "-dx11", "-ResX=1920"] {
            assert!(shown.contains(kept), "{kept}: {shown}");
        }
        // the game prints its own command line
        let printed = "started with exchange-code-made-up as ZQ_plays, hunter2hunter2";
        assert_clean(&redactor.text(printed));
    }

    #[test]
    fn hides_credentials_in_a_printed_command_line() {
        let redactor = Redactor::default();
        for line in [
            "GET https://example.org/start?code=exchange-code-made-up&name=zq_plays done",
            r#"CreateProcess "C:\a.exe" -AUTH_PASSWORD=exchange-code-made-up -x"#,
            "steam.exe -login zq_plays hunter2hunter2",
            "a.exe -token hunter2hunter2 -windowed",
            "Social Club nickname: zq_plays",
            "RockstarId=zq_plays",
            r#""AccountName"		"x" accountName="Princess Zed""#,
        ] {
            assert_clean(&redactor.text(line));
        }
    }

    #[test]
    fn keeps_what_a_developer_needs() {
        let mut names = made_up();
        names.user.push("al".into());
        names.user.push("dan".into());
        let redactor = Redactor::new(&names);
        for line in [
            "0024:err:module:import_dll Library MSVCP140.dll (which is needed by L\"C:\\\\Games\\\\a.exe\") not found",
            "wine: Unhandled page fault on read access to 0000000000000010 at address 000000014000A0B0 (thread 0130)",
            "err:   DxgiSwapChain::Present: failed 0x887a0005",
            "danger: a global alert",
            "_ZN4dxvk11D3D11Device20CreateGeometryShaderEPKvmP18ID3D11ClassLinkagePP20ID3D11GeometryShader",
            "{6b3b2502-6e51-45b3-90ee-9884265e8df3} is not known",
            "sha256 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
            "connected to 127.0.0.1:8080",
        ] {
            assert_eq!(redactor.text(line), line);
        }
    }

    #[test]
    fn sees_through_utf_16_and_json() {
        let redactor = Redactor::new(&made_up());
        let wide: String = "user zelda.quimby"
            .chars()
            .flat_map(|c| [c, '\0'])
            .collect();
        assert_clean(&redactor.text(&wide));
        let mut value =
            serde_json::json!({"account": ["zq_plays", {"path": "/Users/zelda.quimby"}], "n": 3});
        redactor.json(&mut value);
        assert_clean(&value.to_string());
        assert_eq!(value["n"], 3);
    }

    #[test]
    fn reads_account_names_only() {
        let text = "\"users\"\n{\n\t\"76561190000000001\"\n\t{\n\t\t\"AccountName\"\t\t\"zq_plays\"\n\t\t\"PersonaName\"\t\t\"Princess Zed\"\n\t\t\"Other\"\t\"x\"\n";
        let found = vdf_values(text, &["AccountName", "PersonaName"]);
        assert_eq!(found, ["zq_plays", "Princess Zed"]);
        let user = serde_json::json!({"id": "zq1", "profile": {"displayName": "Princess Zed"}, "theme": "dark"});
        let mut found = account_names(user.as_object().unwrap());
        found.sort();
        assert_eq!(found, ["Princess Zed", "zq1"]);
    }
}
