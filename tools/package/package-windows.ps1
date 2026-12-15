# Release build of Hydra for Windows and its portable zip:
#   Hydra-Neo-<version>-<commit>-windows-x64.zip
#     Hydra\Hydra Neo.exe, the overlay hook DLL and Vulkan layer, the torrent bridge, the FFmpeg/dav1d DLLs,
#     the Visual C++ runtime, 7-Zip and Legendary (when prepared) beside it. check-dlls.py fails the run
#     when a program in it needs a DLL that neither the package nor Windows has.
#
# The sidecars sit beside the executable, where Hydra looks for them (paths
# below are in the repository): legendary\ (legendary/win32/x64:
# legendary.exe, managed.py, managed-legendary.pyz, managed-native,
# managed-runtime.json, python; with resources/legendary's LICENSE and
# NOTICE.md), 7z.exe and 7z.dll (binaries/). licenses\ holds the third-party
# license texts (NOTICE lists them); THIRD-PARTY-RUST.html in it comes from
# cargo-about, which CI must have.
# Left out on purpose: hydra-epic-process.exe/.json (Hydra stops Legendary's
# process trees with a Job Object), windows.vbs (shortcuts go through
# WScript.Shell directly), achievement.wav and the chat sound (inside the
# executable). Hydra checks managed.py and the zipapp's hashes itself before it
# runs them.
#
# The executable carries no build-machine paths: every local prefix (the
# home folder, Cargo's registry and git checkouts, rustup, the repository,
# the target folder) is remapped (--remap-path-prefix), all derived from
# this machine at run time. Third-party DLLs keep their build folders; the
# user name in them is rewritten to the same length (scrub-paths.py), and
# check-package.py fails the run if the home folder or the user name is
# still anywhere in the package.
#
# Needs what tools/env-windows.ps1 needs (vcpkg FFmpeg/dav1d, LLVM) and
# Python 3. Legendary comes from legendary/win32/x64, which
# tools/package/prepare-legendary.py downloads and verifies first; -SkipLegendary
# skips that step and keeps the old behavior (a warning when it is missing).
#
# Usage (from anywhere):
#   powershell -File tools/package/package-windows.ps1 [-OutDir <dir>] [-TargetDir <dir>] [-SkipBuild] [-SkipAchievementHook32] [-DebugBuild] [-SkipLegendary] [-LicensesHtml <path>]
#   -DebugBuild packages target\debug\hydra.exe (build or not): for checking
#   the packaging itself, never for sharing.
param(
  [string]$OutDir = "",
  [string]$TargetDir = "",
  [switch]$SkipBuild,
  [switch]$SkipAchievementHook32,
  [switch]$DebugBuild,
  [switch]$SkipLegendary,
  [string]$LicensesHtml = ""
)
$profileDir = if ($DebugBuild) { "debug" } else { "release" }
$ErrorActionPreference = "Stop"

$repo = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
if (-not $OutDir) { $OutDir = Join-Path $repo "target\package" }
if (-not $TargetDir) {
  $TargetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $repo "target" }
}
New-Item -ItemType Directory -Force $OutDir | Out-Null
$OutDir = (Resolve-Path $OutDir).Path
New-Item -ItemType Directory -Force $TargetDir | Out-Null
$TargetDir = (Resolve-Path $TargetDir).Path
if ($LicensesHtml) {
  if (-not (Test-Path -LiteralPath $LicensesHtml -PathType Leaf)) {
    throw "pre-generated licenses HTML not found: $LicensesHtml"
  }
  $LicensesHtml = (Resolve-Path -LiteralPath $LicensesHtml).Path
  if ((Get-Item -LiteralPath $LicensesHtml).Length -eq 0) {
    throw "pre-generated licenses HTML is empty: $LicensesHtml"
  }
}

$python = if (Get-Command python -ErrorAction SilentlyContinue) { "python" } else { "py" }
$homeDir = [Environment]::GetFolderPath("UserProfile")
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $homeDir ".cargo" }
$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $homeDir ".rustup" }

Set-Location $repo
. (Join-Path $repo "tools\env-windows.ps1") *> $null

if (-not $SkipBuild) {
  # The last matching prefix wins, so the general ones come first.
  $remaps = [System.Collections.Generic.List[string]]::new()
  $remaps.Add("$homeDir=/user")
  $remaps.Add("$rustupHome=/rustup")
  $remaps.Add("$cargoHome=/cargo")
  $remaps.Add((Join-Path $cargoHome "git\checkouts") + "=/cargo/git")
  # No remap per registry source folder: "$cargoHome=/cargo" already covers
  # them, and adding one only when the folder exists changed the flags (so
  # every crate rebuilt) between a fresh machine and a restored CI cache.
  $remaps.Add("$repo=/src")
  $remaps.Add("$TargetDir=/target")
  # CARGO_ENCODED_RUSTFLAGS (0x1f-separated) keeps paths with spaces whole
  $flags = @($remaps | ForEach-Object { "--remap-path-prefix=$_" })
  # The same code links to the same file, so an overlay DLL that didn't
  # change since the last release reuses its signed copy (sign-windows.ps1)
  # instead of spending a signing: /Brepro stamps a hash of the file instead
  # of the build time, and /DEBUG:NONE drops the PDB, whose ID changes every
  # build (it lists rustc's temporary folder). The zip never carried the
  # PDBs, so backtraces on users' machines lose nothing. rust-lld and
  # link.exe both take these.
  $flags += "-Clink-arg=/Brepro", "-Clink-arg=/DEBUG:NONE"
  if ($env:RUSTFLAGS) { $flags += $env:RUSTFLAGS -split " " | Where-Object { $_ } }
  $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]0x1f
  Remove-Item Env:RUSTFLAGS -ErrorAction SilentlyContinue
  $env:CARGO_TARGET_DIR = $TargetDir
  $start = Get-Date
  # an array either way: `if` unwraps a one-element array to a string, and
  # PowerShell 7 splats a string one character at a time ("unexpected
  # argument '-'")
  $profileArgs = @()
  if (-not $DebugBuild) { $profileArgs += "--release" }
  & cargo build --locked -p hydra-gpui -p hydra-profile-cef -p hydra-overlay-hook -p hydra-overlay-vulkan -p hydra-achievement-hook @profileArgs
  if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
  if (-not $SkipAchievementHook32) {
    $installedTargets = @(& rustup target list --installed)
    if ($LASTEXITCODE -ne 0) { throw "rustup target list failed ($LASTEXITCODE)" }
    if ($installedTargets -notcontains "i686-pc-windows-msvc") {
      & rustup target add i686-pc-windows-msvc
      if ($LASTEXITCODE -ne 0) { throw "rustup target add failed ($LASTEXITCODE)" }
    }
    & cargo build --locked -p hydra-achievement-hook --lib --target i686-pc-windows-msvc @profileArgs
    if ($LASTEXITCODE -ne 0) { throw "cargo build (i686 achievement hook) failed ($LASTEXITCODE)" }
  }
  "build took {0:N0} min" -f ((Get-Date) - $start).TotalMinutes
}

$exe = Join-Path $TargetDir "$profileDir\hydra.exe"
if (-not (Test-Path $exe)) { throw "no $profileDir build at $exe" }

# the app's version: root VERSION file
$version = (Get-Content (Join-Path $repo "VERSION") -Raw).Trim()
if (-not $version) { throw "no version in VERSION" }
$commit = (& git -C $repo rev-parse --short HEAD 2>$null)
$commit = if ($LASTEXITCODE -eq 0 -and $commit) { $commit.Trim() } else { "local" }
$name = "Hydra-Neo-$version-$commit-windows-x64"
$stage = Join-Path $OutDir $name
$app = Join-Path $stage "Hydra"
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force $app | Out-Null

Copy-Item $exe (Join-Path $app "Hydra Neo.exe")
$profileWeb = Join-Path $repo "web\dist-embed"
if (-not (Test-Path (Join-Path $profileWeb "embed.html"))) { throw "no web profile at $profileWeb (yarn build:embed in web/)" }
Copy-Item -Recurse $profileWeb (Join-Path $app "profile-web")
$cefHelper = Join-Path $TargetDir "$profileDir\hydra-profile-cef-helper.exe"
if (-not (Test-Path $cefHelper)) { throw "no CEF helper at $cefHelper" }
Copy-Item $cefHelper $app
$cefArchive = if ($env:CEF_PATH -and (Test-Path (Join-Path $env:CEF_PATH "archive.json"))) { Get-Item (Join-Path $env:CEF_PATH "archive.json") } else { Get-ChildItem (Join-Path $TargetDir "$profileDir\build") -Recurse -Filter archive.json -ErrorAction SilentlyContinue | Where-Object { $_.Directory.Name -like "cef_*" } | Select-Object -First 1 }
if (-not $cefArchive) { throw "no CEF runtime under $TargetDir\$profileDir\build" }
Get-ChildItem $cefArchive.Directory.FullName | Where-Object { $_.Name -notin @("include", "libcef_dll", "cmake", "CMakeLists.txt", "archive.json", "bootstrap.exe", "bootstrapc.exe") -and $_.Extension -ne ".lib" } | Copy-Item -Recurse -Destination $app
$overlayHook = Join-Path $TargetDir "$profileDir\hydra_overlay_hook.dll"
if (-not (Test-Path $overlayHook)) { throw "no overlay hook at $overlayHook" }
Copy-Item $overlayHook $app
$overlayLayer = Join-Path $TargetDir "$profileDir\hydra_overlay_vulkan.dll"
if (-not (Test-Path $overlayLayer)) { throw "no overlay Vulkan layer at $overlayLayer" }
Copy-Item $overlayLayer $app
$achievementHook = Join-Path $TargetDir "$profileDir\hydra_achievement_hook.dll"
if (-not (Test-Path $achievementHook)) { throw "no achievement hook at $achievementHook" }
Copy-Item $achievementHook $app
$achievementHook32 = Join-Path $TargetDir "i686-pc-windows-msvc\$profileDir\hydra_achievement_hook.dll"
if (-not (Test-Path $achievementHook32)) { throw "no 32-bit achievement hook at $achievementHook32" }
Copy-Item $achievementHook32 (Join-Path $app "hydra_achievement_hook32.dll")
Copy-Item (Join-Path $repo "crates\hydra-torrent\bridge\prebuilt\x64-windows-static\bin\hydra_torrent_bridge.dll") $app
# FFmpeg, dav1d and what they link (vcpkg's runtime DLLs) are copied below,
# with their licenses
# The Visual C++ runtime, app-local: Windows doesn't have it until something
# installs the redistributable, and nothing installs the zip (Hydra Neo.exe
# wouldn't start: "MSVCP140.dll was not found"). From the newest Visual
# Studio, not System32: C++ built with a newer toolset than its runtime can crash.
$vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw "no Visual Studio with the C++ x64 tools (vswhere)" }
$redistVersion = (Get-Content -Raw (Join-Path $vs "VC\Auxiliary\Build\Microsoft.VCRedistVersion.default.txt")).Trim()
$crt = Get-ChildItem -Directory (Join-Path $vs "VC\Redist\MSVC\$redistVersion\x64") -Filter "Microsoft.VC*.CRT" | Select-Object -First 1
if (-not $crt) { throw "no Visual C++ runtime in $vs\VC\Redist\MSVC\$redistVersion\x64" }
foreach ($dll in "msvcp140", "vcruntime140", "vcruntime140_1") { Copy-Item (Join-Path $crt.FullName "$dll.dll") $app }
"Visual C++ runtime {0} from {1}" -f $redistVersion, $crt.FullName
Copy-Item (Join-Path $repo "binaries\7z.exe"), (Join-Path $repo "binaries\7z.dll") $app
# Hydra's license and notice (Apache 2.0, sections 4(a) and 4(d))
Copy-Item (Join-Path $repo "LICENSE"), (Join-Path $repo "NOTICE") $app
# The third-party license texts, in licenses\ beside the executable (NOTICE
# lists them). Legendary's are in legendary\ below.
$licenses = Join-Path $app "licenses"
New-Item -ItemType Directory -Force $licenses | Out-Null
# 7-Zip (7z.exe and 7z.dll are 26.06), and the LGPL text its license points to
Copy-Item (Join-Path $repo "binaries\7-Zip-License-26.06.txt") (Join-Path $licenses "7-Zip-License.txt")
Copy-Item (Join-Path $repo "binaries\7-Zip-NOTICE.txt"), (Join-Path $repo "binaries\LGPL-2.1.txt") $licenses
# UnRAR, compiled into the executable (hydra-archive's rar feature)
Copy-Item (Join-Path $repo "crates\hydra-archive\LICENSE-UNRAR") $licenses
# the torrent bridge's libraries
Copy-Item (Join-Path $repo "crates\hydra-torrent\bridge\prebuilt\x64-windows-static\THIRD_PARTY_NOTICES.txt") (Join-Path $licenses "torrent-bridge-THIRD_PARTY_NOTICES.txt")
# the fonts embedded in the executable (SIL Open Font License)
Copy-Item (Join-Path $repo "crates\hydra-gpui\assets\fonts\OFL.txt") (Join-Path $licenses "OFL-NotoSans.txt")
Copy-Item (Join-Path $repo "crates\hydra-gpui\assets\fonts\OFL-SpaceGrotesk.txt") $licenses
# The DLLs in vcpkg's bin\ (FFmpeg, dav1d and anything else there), with
# vcpkg's copyright file for the port of each as <port>-copyright.txt. The
# owners come from vcpkg's installed\vcpkg\info\<port>_<version>_<triplet>.list.
# Ports installed for the build only stay out: pkgconf is the build's
# PKG_CONFIG (tools/env-windows.ps1) and nothing in the package loads its
# DLL, and every DLL shipped is one more to code-sign (sign-windows.ps1).
# check-dlls.py below fails the run if a program turns out to need one.
$buildOnlyPorts = @("pkgconf")
$triplet = Split-Path $env:FFMPEG_DIR -Leaf
$installed = Split-Path $env:FFMPEG_DIR -Parent
$owners = @{}
foreach ($list in Get-ChildItem (Join-Path $installed "vcpkg\info") -Filter "*_$triplet.list") {
  if ($list.BaseName -notmatch "^(?<port>[^_]+)_(?<version>.+)_$([regex]::Escape($triplet))$") { continue }
  $owner = @{ Port = $Matches.port; Version = $Matches.version }
  foreach ($line in Get-Content $list.FullName) {
    if ($line -match "^$([regex]::Escape($triplet))/bin/(?<dll>[^/]+\.dll)$") { $owners[$Matches.dll.ToLowerInvariant()] = $owner }
  }
}
$ports = @{}
$ffmpegDlls = @()
foreach ($dll in Get-ChildItem (Join-Path $env:FFMPEG_DIR "bin") -Filter "*.dll") {
  $owner = $owners[$dll.Name.ToLowerInvariant()]
  if (-not $owner) { throw "no vcpkg port lists $($dll.Name), so its license can't be shipped" }
  if ($buildOnlyPorts -contains $owner.Port) { continue }
  Copy-Item $dll.FullName $app
  $ports[$owner.Port] = $owner.Version
  if ($owner.Port -eq "ffmpeg") { $ffmpegDlls += $dll.Name }
}
foreach ($port in $ports.Keys) {
  $copyright = Join-Path $env:FFMPEG_DIR "share\$port\copyright"
  if (-not (Test-Path $copyright)) { throw "no copyright file for vcpkg's $port at $copyright" }
  Copy-Item $copyright (Join-Path $licenses "$port-copyright.txt")
}
# FFmpeg's notice, like build-ffmpeg-linux.sh's. The license is the one this
# build reports itself (libavutil's license string): only an LGPL build may
# ship with Hydra.
if (-not $ports.ContainsKey("ffmpeg")) { throw "no FFmpeg DLLs from vcpkg's ffmpeg port in $env:FFMPEG_DIR\bin" }
$ffmpegVersion = $ports["ffmpeg"]
$avutil = Get-ChildItem (Join-Path $env:FFMPEG_DIR "bin") -Filter "avutil-*.dll" | Select-Object -First 1
$avutilText = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($avutil.FullName))
$ffmpegLicense = [regex]::Match($avutilText, "libavutil license: (LGPL version (2\.1|3) or later)").Groups[1].Value
if (-not $ffmpegLicense) { throw "the FFmpeg in $env:FFMPEG_DIR isn't licensed under the LGPL (a GPL or nonfree build?): Hydra can't ship it" }
# the LGPL 3 is the GPL 3 plus extra permissions: ship both texts
if ($ffmpegLicense -like "LGPL version 3*") { Copy-Item (Join-Path $repo "resources\umu\LICENSE") (Join-Path $licenses "GPL-3.0.txt") }
$vcpkgRoot = Split-Path $installed -Parent
$vcpkgCommit = try { & git -C $vcpkgRoot rev-parse HEAD 2>$null } catch { $null }
$portSource = if ($LASTEXITCODE -eq 0 -and $vcpkgCommit) { "https://github.com/microsoft/vcpkg/tree/$($vcpkgCommit.Trim())/ports/ffmpeg" } else { "https://github.com/microsoft/vcpkg/tree/master/ports/ffmpeg" }
$ffmpegNotice = @(
  "FFmpeg $ffmpegVersion is distributed under the GNU $ffmpegLicense, built by vcpkg's ffmpeg port (its build scripts and patches: $portSource).",
  "Source: https://ffmpeg.org/releases/ffmpeg-$ffmpegVersion.tar.xz",
  "License texts: ffmpeg-copyright.txt; dav1d (BSD-2-Clause), which FFmpeg uses for AV1: dav1d-copyright.txt.",
  "The FFmpeg DLLs beside Hydra Neo.exe ($($ffmpegDlls -join ', ')) are dynamically linked and may be replaced with compatible builds."
)
[IO.File]::WriteAllText((Join-Path $licenses "FFmpeg-NOTICE.txt"), ($ffmpegNotice -join "`n") + "`n", [Text.UTF8Encoding]::new($false))
# the Rust crates' licenses (cargo-about with about.toml and about.hbs). CI
# must have it; a local run without it only warns.
# keep in sync with ABOUT_VERSION in .github/workflows/build.yml
$aboutInstall = "cargo install --locked cargo-about@0.9.3 --features cli"
if ($LicensesHtml) {
  Copy-Item -LiteralPath $LicensesHtml (Join-Path $licenses "THIRD-PARTY-RUST.html")
} elseif (Get-Command cargo-about -ErrorAction SilentlyContinue) {
  & cargo about generate --locked --fail -o (Join-Path $licenses "THIRD-PARTY-RUST.html") (Join-Path $repo "about.hbs")
  if ($LASTEXITCODE -ne 0) { throw "cargo about generate failed ($LASTEXITCODE)" }
} elseif ($env:CI) {
  throw "cargo-about isn't installed ($aboutInstall)"
} else {
  Write-Warning "cargo-about isn't installed ($aboutInstall): this package has no licenses\THIRD-PARTY-RUST.html"
}
# Legendary (a Job Object stops its process trees, no hydra-epic-process.exe)
if (-not $SkipLegendary) {
  & $python -I (Join-Path $PSScriptRoot "prepare-legendary.py") --platform win32 --arch x64
  if ($LASTEXITCODE -ne 0) { throw "prepare-legendary failed" }
}
$legendary = Join-Path $repo "legendary\win32\x64"
$dst = Join-Path $app "legendary"
$hasLegendary = Test-Path (Join-Path $legendary "legendary.exe")
if ($hasLegendary) {
  New-Item -ItemType Directory -Force $dst | Out-Null
  foreach ($item in "legendary.exe", "managed.py", "managed-legendary.pyz", "managed-native", "managed-runtime.json", "python") {
    $source = Join-Path $legendary $item
    if (Test-Path $source) { Copy-Item -Recurse $source $dst }
  }
  foreach ($item in "LICENSE", "NOTICE.md") {
    Copy-Item (Join-Path $repo "resources\legendary\$item") $dst
  }
} else {
  Write-Warning "no legendary\win32\x64 (-SkipLegendary): Epic installs won't work in this package"
}

& $python -I (Join-Path $PSScriptRoot "check-dlls.py") $app
if ($LASTEXITCODE -ne 0) { throw "a program in the package needs a DLL that the package doesn't have (see above)" }
& $python -I (Join-Path $PSScriptRoot "scrub-paths.py") $app $homeDir
if ($LASTEXITCODE -ne 0) { throw "scrub-paths failed" }
& $python -I (Join-Path $PSScriptRoot "check-package.py") $app $homeDir
if ($LASTEXITCODE -ne 0) { throw "the package still has build-machine paths (see above)" }

$zip = Join-Path $OutDir "$name.zip"
if (Test-Path $zip) { Remove-Item -Force $zip }
Compress-Archive -Path $app -DestinationPath $zip
"{0} ({1:N0} MB)" -f $zip, ((Get-Item $zip).Length / 1MB)
