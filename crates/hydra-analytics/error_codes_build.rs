// Shared by the build scripts of the crates that raise `cloud_save_*` errors
// (`include!`d, so it needs no build dependency). It writes
// `$OUT_DIR/error_codes.rs`: `pub const ERROR_CODES: &[&str]`, every
// `"cloud_save_*"` string literal in the crate's `src` (a whole literal, or the
// start of one followed by `:` and details). A code built at run time must be
// spelled out in a constant to be collected. The app gives these
// lists to `hydra_analytics::set_known_codes`: a code read from an error's text
// is sent only when it is one of them, never other text of that shape.

fn write_error_codes() {
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let src = manifest.join("src");
    println!("cargo:rerun-if-changed={}", src.display());
    println!(
        "cargo:rerun-if-changed={}",
        manifest.join("../hydra-analytics/error_codes_build.rs").display()
    );
    let mut codes = std::collections::BTreeSet::new();
    collect_error_codes(&src, &mut codes);
    let list: String = codes.iter().map(|c| format!("    {c:?},\n")).collect();
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("error_codes.rs");
    std::fs::write(
        out,
        format!(
            "/// The `cloud_save_*` codes in this crate's source (its build script).\n\
             pub const ERROR_CODES: &[&str] = &[\n{list}];\n"
        ),
    )
    .unwrap();
}

fn collect_error_codes(dir: &std::path::Path, codes: &mut std::collections::BTreeSet<String>) {
    const PREFIX: &str = "\"cloud_save_";
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_error_codes(&path, codes);
            continue;
        }
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let mut rest = text.as_str();
        while let Some(at) = rest.find(PREFIX) {
            let start = at + 1;
            let len = rest[start..]
                .bytes()
                .take_while(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_')
                .count();
            let code = &rest[start..start + len];
            // a whole literal or `code: details`, not a translation key or a
            // prefix of a code built at run time
            let after = &rest[start + len..];
            if (after.starts_with('"') || after.starts_with(':'))
                && code.len() > PREFIX.len() - 1
                && !code.starts_with("cloud_save_v2_")
            {
                codes.insert(code.to_string());
            }
            rest = &rest[start + len..];
        }
    }
}
