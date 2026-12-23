use super::*;

fn key(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|p| p.to_string()).collect()
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "hydra-recomp-settings-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn inserts_into_an_existing_section() {
    let out = set_text_value(
        "[video]\nvsync=1\n\n[audio]\nvolume=5\n",
        Format::Ini,
        &key(&["video", "fullscreen"]),
        &json!(true),
    )
    .unwrap();
    assert_eq!(
        out,
        "[video]\nvsync=1\nfullscreen=true\n\n[audio]\nvolume=5\n"
    );
}

#[test]
fn replaces_a_value_only_inside_its_section() {
    let out = set_text_value(
        "[video]\nmode=1\n[audio]\nmode=2\n",
        Format::Ini,
        &key(&["audio", "mode"]),
        &json!(9),
    )
    .unwrap();
    assert_eq!(out, "[video]\nmode=1\n[audio]\nmode=9\n");
}

#[test]
fn adds_a_missing_section() {
    let out = set_text_value(
        "[video]\nvsync=1\n",
        Format::Ini,
        &key(&["audio", "volume"]),
        &json!(5),
    )
    .unwrap();
    assert_eq!(out, "[video]\nvsync=1\n\n[audio]\nvolume=5\n");
}

#[test]
fn keeps_crlf_line_endings() {
    let out = set_text_value(
        "[video]\r\nvsync=1\r\n",
        Format::Ini,
        &key(&["video", "vsync"]),
        &json!(0),
    )
    .unwrap();
    assert_eq!(out, "[video]\r\nvsync=0\r\n");
}

#[test]
fn toml_inline_comments_are_not_part_of_the_value() {
    let contents = "[video]\nscale = 2 # twice\nname = \"a # b\"\n";
    assert_eq!(
        read_text_value(contents, Format::Toml, &key(&["video", "scale"])),
        Some(json!(2))
    );
    assert_eq!(
        read_text_value(contents, Format::Toml, &key(&["video", "name"])),
        Some(json!("a # b"))
    );
}

#[test]
fn toml_strings_are_quoted_and_escaped() {
    let out = set_text_value(
        "[ui]\nlang = \"en\"\n",
        Format::Toml,
        &key(&["ui", "lang"]),
        &json!("pt\"BR"),
    )
    .unwrap();
    assert_eq!(out, "[ui]\nlang = \"pt\\\"BR\"\n");
}

#[test]
fn kv_space_uses_a_space_separator() {
    let out = set_text_value("a 1\n", Format::KvSpace, &key(&["b"]), &json!(2)).unwrap();
    assert_eq!(out, "a 1\nb 2\n");
    assert_eq!(
        read_text_value(&out, Format::KvSpace, &key(&["b"])),
        Some(json!(2))
    );
}

#[test]
fn lua_only_touches_top_level_keys() {
    let contents = "return {\n  speed = 1,\n  nested = {\n    speed = 2,\n  },\n}\n";
    let out = set_text_value(contents, Format::LuaTable, &key(&["speed"]), &json!(7)).unwrap();
    assert_eq!(
        out,
        "return {\n  speed = 7,\n  nested = {\n    speed = 2,\n  },\n}\n"
    );
    assert_eq!(
        read_text_value(contents, Format::LuaTable, &key(&["speed"])),
        Some(json!(1))
    );
}

#[test]
fn lua_adds_a_missing_key_before_the_closing_brace() {
    let out = set_text_value(
        "return {\n  a = 1,\n}\n",
        Format::LuaTable,
        &key(&["b"]),
        &json!("x"),
    )
    .unwrap();
    assert_eq!(out, "return {\n  a = 1,\n  b = \"x\",\n}\n");
}

#[test]
fn lua_one_line_table_keeps_its_entries() {
    let out = set_text_value(
        "return { textSpeed = 1, name = \"a,b\" }",
        Format::LuaTable,
        &key(&["volume"]),
        &json!(3),
    )
    .unwrap();
    assert_eq!(
        out,
        "return {\n  textSpeed = 1,\n  name = \"a,b\",\n  volume = 3,\n}\n"
    );
    let replaced = set_text_value(
        "return { textSpeed = 1 }",
        Format::LuaTable,
        &key(&["textSpeed"]),
        &json!(2),
    )
    .unwrap();
    assert_eq!(replaced, "return {\n  textSpeed = 2,\n}\n");
}

#[test]
fn lua_blank_file_starts_an_empty_table() {
    let out = set_text_value("", Format::LuaTable, &key(&["a"]), &json!(1)).unwrap();
    assert_eq!(out, "return {\n  a = 1,\n}\n");
}

#[test]
fn lua_with_an_unknown_shape_fails_instead_of_being_rewritten() {
    for contents in [
        "local t = { a = 1 } return t\n",
        "local t = { a = 1 }\nreturn t\n",
        "print('hi')\n",
        "return { a = 1 } .. x\n",
    ] {
        assert!(
            set_text_value(contents, Format::LuaTable, &key(&["b"]), &json!(2)).is_err(),
            "{contents:?}"
        );
    }
}

#[test]
fn an_empty_file_is_seeded_before_the_change() {
    let dir = scratch("seed");
    let path = dir.join("settings.ini");
    let mut seed = Map::new();
    seed.insert("version".to_string(), json!(3));
    let updated = render_file(
        &path,
        Format::Ini,
        &seed,
        &[(key(&["video", "vsync"]), json!(true))],
    )
    .unwrap()
    .unwrap();
    assert_eq!(updated, "version=3\n\n[video]\nvsync=true\n");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn an_unchanged_file_is_not_rewritten() {
    let dir = scratch("unchanged");
    let path = dir.join("settings.ini");
    fs::write(&path, "[video]\nvsync=1\n").unwrap();
    let updated = render_file(
        &path,
        Format::Ini,
        &Map::new(),
        &[(key(&["video", "vsync"]), json!(1))],
    )
    .unwrap();
    assert!(updated.is_none());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn json_slider_round_trips_through_the_file() {
    let slider = SliderSpec {
        min: 0.0,
        max: 100.0,
        step: 5.0,
        factor: 0.01,
        integer: false,
        unit: "%".to_string(),
    };
    let stored = slider_stored(&slider, "35").unwrap();
    assert_eq!(stored, json!(0.35));
    let dir = scratch("slider");
    let path = dir.join("config.json");
    fs::write(&path, "{\"audio\":{\"other\":true}}").unwrap();
    let updated = render_file(
        &path,
        Format::Json,
        &Map::new(),
        &[(key(&["audio", "volume"]), stored)],
    )
    .unwrap()
    .unwrap();
    let root: Value = serde_json::from_str(&updated).unwrap();
    assert_eq!(root["audio"]["other"], json!(true));
    let read = json_get(&root, &key(&["audio", "volume"])).unwrap();
    assert_eq!(slider_display(&slider, read), Some(35.0));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn json_that_is_not_an_object_fails_the_save() {
    let dir = scratch("json-array");
    let path = dir.join("config.json");
    fs::write(&path, "[1,2]").unwrap();
    let result = render_file(&path, Format::Json, &Map::new(), &[(key(&["a"]), json!(1))]);
    assert!(result.is_err());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn the_byte_order_mark_is_written_back() {
    let dir = scratch("bom");
    let ini = dir.join("settings.ini");
    fs::write(&ini, "\u{feff}[video]\nvsync=1\n").unwrap();
    let updated = render_file(
        &ini,
        Format::Ini,
        &Map::new(),
        &[(key(&["video", "vsync"]), json!(0))],
    )
    .unwrap()
    .unwrap();
    assert_eq!(updated, "\u{feff}[video]\nvsync=0\n");
    let json_file = dir.join("config.json");
    fs::write(&json_file, "\u{feff}{\"a\":1}").unwrap();
    let updated = render_file(
        &json_file,
        Format::Json,
        &Map::new(),
        &[(key(&["a"]), json!(2))],
    )
    .unwrap()
    .unwrap();
    assert!(updated.starts_with('\u{feff}'));
    let plain = dir.join("plain.ini");
    fs::write(&plain, "[video]\nvsync=1\n").unwrap();
    let updated = render_file(
        &plain,
        Format::Ini,
        &Map::new(),
        &[(key(&["video", "vsync"]), json!(0))],
    )
    .unwrap()
    .unwrap();
    assert!(!updated.starts_with('\u{feff}'));
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_failed_write_restores_the_files_already_replaced() {
    let dir = scratch("rollback");
    let first = dir.join("first.ini");
    let created = dir.join("created.ini");
    let blocker = dir.join("blocker");
    fs::write(&first, "old").unwrap();
    fs::write(&blocker, "file").unwrap();
    let writes = [
        PendingWrite {
            path: first.clone(),
            original: Some(b"old".to_vec()),
            updated: "new".to_string(),
        },
        PendingWrite {
            path: created.clone(),
            original: None,
            updated: "new".to_string(),
        },
        PendingWrite {
            path: blocker.join("inside.ini"),
            original: None,
            updated: "new".to_string(),
        },
    ];
    assert!(commit_writes(&writes).is_err());
    assert_eq!(fs::read_to_string(&first).unwrap(), "old");
    assert!(!created.exists());
    let leftovers = fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().ends_with(".hydra-tmp"))
        .count();
    assert_eq!(leftovers, 0);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn a_successful_commit_replaces_every_file() {
    let dir = scratch("commit");
    let first = dir.join("first.ini");
    fs::write(&first, "old").unwrap();
    let second = dir.join("nested").join("second.ini");
    let writes = [
        PendingWrite {
            path: first.clone(),
            original: Some(b"old".to_vec()),
            updated: "new".to_string(),
        },
        PendingWrite {
            path: second.clone(),
            original: None,
            updated: "second".to_string(),
        },
    ];
    commit_writes(&writes).unwrap();
    assert_eq!(fs::read_to_string(&first).unwrap(), "new");
    assert_eq!(fs::read_to_string(&second).unwrap(), "second");
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn saved_values_are_read_from_a_one_line_lua_table() {
    let read = |text: &str, name: &str| {
        saved_text_value(text.to_string(), Format::LuaTable, &[name.to_string()])
    };
    let text = "return { textSpeed = 1, name = \"a, b\" }";
    assert_eq!(read(text, "textSpeed"), Some(serde_json::json!(1)));
    assert_eq!(read(text, "name"), Some(serde_json::json!("a, b")));
    assert_eq!(
        read("\u{feff}return {\n  textSpeed = 2,\n}\n", "textSpeed"),
        Some(serde_json::json!(2))
    );
}

#[test]
fn saved_values_are_read_after_a_byte_order_mark() {
    let key = ["Video".to_string(), "Width".to_string()];
    let text = "\u{feff}[Video]\nWidth=1280\n".to_string();
    assert_eq!(
        saved_text_value(text, Format::Ini, &key),
        Some(serde_json::json!(1280))
    );
}
