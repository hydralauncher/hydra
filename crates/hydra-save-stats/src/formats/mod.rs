//! Container, compression and crypto formats more than one game can use. Each
//! is compiled only for the games that need it; a shared decoder exposes more
//! than any one game reads, hence the `dead_code` allowances.

#[cfg(any(
    feature = "red-dead-redemption-2",
    feature = "dark-souls-3",
    feature = "dark-souls-remastered",
    feature = "euro-truck-simulator-2",
    feature = "grand-theft-auto-5",
    feature = "hollow-knight",
    feature = "hollow-knight-silksong",
    feature = "repo",
    feature = "terraria",
    feature = "persona-5-royal"
))]
#[allow(dead_code)]
pub mod aes;
#[cfg(any(
    feature = "elden-ring",
    feature = "sekiro",
    feature = "dark-souls-3",
    feature = "dark-souls-remastered"
))]
#[allow(dead_code)]
pub mod bnd4;
#[cfg(feature = "repo")]
#[allow(dead_code)]
pub mod easy_save_3;
#[cfg(any(
    feature = "clair-obscur-expedition-33",
    feature = "lies-of-p",
    feature = "stellar-blade",
    feature = "mortal-shell-2",
    feature = "lego-batman-legacy-of-the-dark-knight",
    feature = "silent-hill-f",
    feature = "silent-hill-townfall",
    feature = "silent-hill-2",
    feature = "persona-3-reload",
    feature = "life-is-strange-remastered",
    feature = "life-is-strange-2"
))]
#[allow(dead_code)]
pub mod gvas;
#[cfg(feature = "valheim")]
#[allow(dead_code)]
pub mod gzip;
#[cfg(any(
    feature = "marvels-spider-man-remastered",
    feature = "marvels-spider-man-2",
    feature = "marvels-spider-man-miles-morales"
))]
#[allow(dead_code)]
pub mod insomniac_dat1;
#[cfg(feature = "baldurs-gate-3")]
#[allow(dead_code)]
pub mod lsf;
#[cfg(feature = "baldurs-gate-3")]
#[allow(dead_code)]
pub mod lspk;
#[cfg(feature = "balatro")]
#[allow(dead_code)]
pub mod lua_table;
#[cfg(any(
    feature = "cyberpunk-2077",
    feature = "baldurs-gate-3",
    feature = "the-witcher-3",
    feature = "crimson-desert"
))]
#[allow(dead_code)]
pub mod lz4;
#[cfg(any(
    feature = "elden-ring",
    feature = "sekiro",
    feature = "black-myth-wukong",
    feature = "baldurs-gate-3",
    feature = "dark-souls-3",
    feature = "dark-souls-remastered",
    feature = "grand-theft-auto-san-andreas-definitive",
    feature = "life-is-strange-before-the-storm-remastered"
))]
#[allow(dead_code)]
pub mod md5;
#[cfg(any(
    feature = "the-last-of-us-part-1",
    feature = "the-last-of-us-part-2-remastered"
))]
#[allow(dead_code)]
pub mod nd_save;
#[cfg(any(feature = "control-ultimate-edition", feature = "control-resonant"))]
#[allow(dead_code)]
pub mod northlight;
#[cfg(feature = "baldurs-gate-3")]
#[allow(dead_code)]
pub mod osiris;
#[cfg(feature = "black-myth-wukong")]
#[allow(dead_code)]
pub mod protobuf;
#[cfg(any(feature = "red-dead-redemption-2", feature = "grand-theft-auto-5"))]
#[allow(dead_code)]
pub mod rage;
#[cfg(feature = "lego-batman-legacy-of-the-dark-knight")]
#[allow(dead_code)]
pub mod rc4;
#[cfg(feature = "resident-evil-2-remake")]
#[allow(dead_code)]
pub mod re_engine_dsss;
#[cfg(feature = "resident-evil-4-remake")]
#[allow(dead_code)]
pub mod re_engine_lime;
#[cfg(any(
    feature = "resident-evil-requiem",
    feature = "pragmata",
    feature = "onimusha-way-of-the-sword"
))]
#[allow(dead_code)]
pub mod re_engine_mandarin;
#[cfg(feature = "resident-evil-4-remake")]
#[allow(dead_code)]
pub mod re_engine_tree;
#[cfg(any(feature = "god-of-war", feature = "god-of-war-ragnarok"))]
#[allow(dead_code)]
pub mod santa_monica;
#[cfg(feature = "euro-truck-simulator-2")]
#[allow(dead_code)]
pub mod scs_sii;
#[cfg(feature = "repo")]
#[allow(dead_code)]
pub mod sha1;
#[cfg(feature = "crimson-desert")]
#[allow(dead_code)]
pub mod sha256;
#[cfg(feature = "valheim")]
#[allow(dead_code)]
pub mod sha512;
#[cfg(any(feature = "hollow-knight", feature = "hollow-knight-silksong"))]
#[allow(dead_code)]
pub mod team_cherry;
#[cfg(any(feature = "stardew-valley", feature = "crimson-desert"))]
#[allow(dead_code)]
pub mod xml;
