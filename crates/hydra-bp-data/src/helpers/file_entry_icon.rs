//! Which Phosphor icon (fill weight, 22px) the file explorer shows for an
//! entry. The UI draws the icon by its name.

/// A Phosphor icon of the file explorer. [`FileIcon::phosphor_name`] is the
/// icon's kebab-case name (e.g. `file-c-sharp`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FileIcon {
    AppleLogo,
    Disc,
    FileArchive,
    Headphones,
    FileC,
    FileCode,
    FileCpp,
    FileCSharp,
    FileCss,
    FileCsv,
    FileDoc,
    FileHtml,
    File,
    Image,
    FileIni,
    FileJs,
    FileJsx,
    FileLock,
    FileMd,
    FilePy,
    FileSql,
    FileSvg,
    FileTs,
    FileTsx,
    FileTxt,
    VideoCamera,
    FloppyDisk,
    Folder,
    LinuxLogo,
    TerminalWindow,
    WindowsLogo,
    FilePdf,
}

impl FileIcon {
    pub fn phosphor_name(self) -> &'static str {
        match self {
            FileIcon::AppleLogo => "apple-logo",
            FileIcon::Disc => "disc",
            FileIcon::FileArchive => "file-archive",
            FileIcon::Headphones => "headphones",
            FileIcon::FileC => "file-c",
            FileIcon::FileCode => "file-code",
            FileIcon::FileCpp => "file-cpp",
            FileIcon::FileCSharp => "file-c-sharp",
            FileIcon::FileCss => "file-css",
            FileIcon::FileCsv => "file-csv",
            FileIcon::FileDoc => "file-doc",
            FileIcon::FileHtml => "file-html",
            FileIcon::File => "file",
            FileIcon::Image => "image",
            FileIcon::FileIni => "file-ini",
            FileIcon::FileJs => "file-js",
            FileIcon::FileJsx => "file-jsx",
            FileIcon::FileLock => "file-lock",
            FileIcon::FileMd => "file-md",
            FileIcon::FilePy => "file-py",
            FileIcon::FileSql => "file-sql",
            FileIcon::FileSvg => "file-svg",
            FileIcon::FileTs => "file-ts",
            FileIcon::FileTsx => "file-tsx",
            FileIcon::FileTxt => "file-txt",
            FileIcon::VideoCamera => "video-camera",
            FileIcon::FloppyDisk => "floppy-disk",
            FileIcon::Folder => "folder",
            FileIcon::LinuxLogo => "linux-logo",
            FileIcon::TerminalWindow => "terminal-window",
            FileIcon::WindowsLogo => "windows-logo",
            FileIcon::FilePdf => "file-pdf",
        }
    }
}

/// The icon size; the weight is "fill".
pub const ICON_SIZE: f32 = 22.0;

const IMAGE: &[&str] = &[
    "jpg", "jpeg", "jpe", "jfif", "pjpeg", "pjp", "png", "apng", "gif", "webp", "bmp", "dib",
    "ico", "cur", "tif", "tiff", "avif", "heic", "heif", "jxl", "psd", "xcf", "raw", "dng", "cr2",
    "cr3", "nef", "arw", "orf", "rw2", "raf", "pef", "srw",
];

const AUDIO: &[&str] = &[
    "mp3", "mp2", "mpa", "wav", "wave", "ogg", "oga", "opus", "flac", "m4a", "aac", "adts", "wma",
    "aiff", "aif", "aifc", "ape", "alac", "amr", "mka", "weba", "mid", "midi", "kar", "mod", "xm",
    "it", "s3m", "umx", "ac3", "dts", "tta", "wv", "ra",
];

const VIDEO: &[&str] = &[
    "mp4", "m4v", "avi", "mkv", "mov", "qt", "wmv", "webm", "mpeg", "mpg", "mpe", "mpv", "m2v",
    "flv", "f4v", "3gp", "3g2", "ogv", "m2ts", "mts", "vob", "asf", "rm", "rmvb", "divx",
];

const ARCHIVE: &[&str] = &[
    "zip", "rar", "7z", "tar", "gz", "tgz", "xz", "txz", "bz", "bz2", "tbz", "tbz2", "z", "zst",
    "tzst", "lz", "lzma", "lz4", "cab", "ar", "cpio", "apk", "xapk", "apks", "aab", "jar", "war",
    "ear", "whl", "egg", "nupkg", "vsix", "gem",
];

const DISC: &[&str] = &[
    "iso", "bin", "cue", "img", "ccd", "sub", "mdf", "mds", "nrg", "cdi", "gdi", "chd", "ecm",
    "pbp", "cso", "nes", "fds", "unf", "unif", "sfc", "smc", "fig", "swc", "gb", "gbc", "gba",
    "n64", "z64", "v64", "nds", "dsi", "3ds", "cia", "cxi", "cci", "gcm", "rvz", "wbfs", "wad",
    "wia", "wua", "wud", "wux", "gcz", "dol", "nsp", "xci", "nro", "nso", "nca", "ncz", "xcz",
    "sms", "gg", "sg", "smd", "gen", "32x", "68k", "pce", "sgx", "a26", "a52", "a78", "j64", "lnx",
    "st", "msa", "stx", "ws", "wsc", "ngp", "ngc", "col", "int", "vec", "tap", "tzx", "dsk", "adf",
    "ipf", "elf", "prx", "pkg", "vpk", "3dsx",
];

const SCRIPT: &[&str] = &[
    "sh", "bash", "zsh", "fish", "ksh", "csh", "tcsh", "cmd", "bat", "ps1", "psm1", "psd1", "vbs",
    "vbe", "wsf", "wsh", "command", "run",
];

const SAVE: &[&str] = &[
    "mcr", "mcd", "mc", "mci", "psu", "ps2", "max", "cbs", "xps", "sps", "psv", "vmem", "srm",
    "sav", "save", "state", "sgm", "dsv", "dst", "gci", "vmu", "dci", "duc", "eep", "eeprom",
    "fla", "flash", "nv", "nvm", "sa1", "fra", "fs",
];

const PATCH: &[&str] = &[
    "ips", "bps", "ups", "xdelta", "xdelta3", "vcdiff", "ppf", "aps",
];

const CODE: &[&str] = &[
    "go", "rs", "rb", "php", "java", "swift", "kt", "kts", "scala", "pl", "pm", "lua", "r", "dart",
    "groovy", "clj", "cljs", "elm", "ex", "exs", "erl", "hrl", "hs", "ml", "mli", "nim", "cr",
    "zig", "odin", "v", "wgsl", "vue", "svelte", "astro", "gradle", "toml", "yaml", "yml", "json",
    "jsonc", "json5", "xml", "xaml", "proto", "graphql", "gql", "sol", "tf", "tfvars", "hcl",
    "ipynb",
];

/// The icons of single extensions.
fn direct_icon(extension: &str) -> Option<FileIcon> {
    use FileIcon::*;
    Some(match extension {
        "c" | "h" => FileC,
        "cs" => FileCSharp,
        "cpp" | "cxx" | "cc" | "c++" | "hpp" | "hxx" | "hh" => FileCpp,
        "css" | "scss" | "less" | "sass" => FileCss,
        "csv" | "tsv" | "xls" | "xlsx" | "xlsm" | "ods" => FileCsv,
        "doc" | "docx" | "gdoc" | "odt" | "rtf" | "tex" | "ppt" | "pptx" | "odp" | "epub"
        | "mobi" | "azw" | "azw3" => FileDoc,
        "html" | "htm" | "xhtml" => FileHtml,
        "ini" | "cfg" | "conf" | "config" | "properties" => FileIni,
        "js" | "mjs" | "cjs" => FileJs,
        "jsx" => FileJsx,
        "lock" | "env" | "pem" | "key" | "crt" | "cer" | "pfx" | "p12" | "asc" | "sig" => FileLock,
        "md" | "markdown" | "mdx" | "rst" => FileMd,
        "py" | "pyw" => FilePy,
        "sql" | "sqlite" | "sqlite3" | "db" => FileSql,
        "svg" => FileSvg,
        "ts" => FileTs,
        "tsx" => FileTsx,
        "txt" | "text" | "log" | "nfo" => FileTxt,
        "exe" | "msi" | "msp" | "msu" | "appx" | "appxbundle" | "msix" | "msixbundle"
        | "appinstaller" | "com" | "scr" | "dll" | "sys" => WindowsLogo,
        "appimage" | "deb" | "udeb" | "rpm" | "flatpak" | "flatpakref" | "flatpakrepo" | "snap"
        | "desktop" => LinuxLogo,
        "dmg" | "app" | "ipa" | "xip" | "mpkg" => AppleLogo,
        "pdf" => FilePdf,
        _ => return None,
    })
}

/// The icons shared by groups of extensions, in order.
const GROUPS: &[(&[&str], FileIcon)] = &[
    (IMAGE, FileIcon::Image),
    (AUDIO, FileIcon::Headphones),
    (VIDEO, FileIcon::VideoCamera),
    (ARCHIVE, FileIcon::FileArchive),
    (DISC, FileIcon::Disc),
    (SCRIPT, FileIcon::TerminalWindow),
    (SAVE, FileIcon::FloppyDisk),
    (PATCH, FileIcon::FileCode),
    (CODE, FileIcon::FileCode),
];

/// The icon of a normalized extension.
pub fn icon_for_extension(extension: &str) -> FileIcon {
    let extension = extension
        .strip_prefix('.')
        .unwrap_or(extension)
        .to_lowercase();
    direct_icon(&extension)
        .or_else(|| {
            GROUPS
                .iter()
                .find(|(list, _)| list.contains(&extension.as_str()))
                .map(|(_, icon)| *icon)
        })
        .unwrap_or(FileIcon::File)
}

/// A folder (an `.app` folder is the Apple logo), or the file's extension's
/// icon.
pub fn entry_icon(name: &str, is_directory: bool, extension: &str) -> FileIcon {
    if is_directory {
        if name.to_lowercase().ends_with(".app") {
            return FileIcon::AppleLogo;
        }
        return FileIcon::Folder;
    }
    icon_for_extension(extension)
}

/// [`entry_icon`] for a `hydra_core::file_explorer` entry.
pub fn directory_entry_icon(entry: &hydra_core::file_explorer::DirectoryEntry) -> FileIcon {
    entry_icon(&entry.name, entry.is_directory, &entry.extension)
}
