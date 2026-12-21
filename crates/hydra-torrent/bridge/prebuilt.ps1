# The committed builds of the libtorrent bridge (prebuilt/<triplet>), so
# Neo's builds skip compiling libtorrent, Boost and OpenSSL through vcpkg
# (hydra-torrent's build script links them). Each bundle records a hash of
# the bridge's inputs (inputs.sha256): every file in this folder except
# build/, prebuilt/ and vcpkg_installed/, this script included.
#
#   pwsh crates/hydra-torrent/bridge/prebuilt.ps1 update   rebuild this platform's bundle
#   pwsh crates/hydra-torrent/bridge/prebuilt.ps1 verify   fail if any bundle is stale
#
# The "Torrent bridge prebuilts" workflow runs `update` on every platform and
# commits the results. Runs on Windows PowerShell 5.1 and PowerShell 7.
#
# `update` needs Git and a C++ toolchain (Visual Studio C++ Build Tools with
# the Desktop development with C++ workload on Windows; build-essential,
# ninja and pkg-config on Linux). vcpkg (pinned by vcpkg.json's
# builtin-baseline), CMake and CTest come from vcpkg, in ~/.cache/hydra
# (HYDRA_NATIVE_CACHE). HYDRA_TORRENT_SANITIZE=1 builds with sanitizers,
# HYDRA_GIT_EXECUTABLE picks the Git executable, CMAKE_GENERATOR the CMake
# generator.
param(
  [Parameter(Mandatory = $true)][ValidateSet("update", "verify")][string]$Command
)
$ErrorActionPreference = "Stop"

$source = $PSScriptRoot
# crates/hydra-torrent/bridge -> the repository
$repo = (Resolve-Path (Join-Path $source "../../..")).Path
$prebuiltRoot = Join-Path $source "prebuilt"
$stampName = "inputs.sha256"
$noticesName = "THIRD_PARTY_NOTICES.txt"
# Build output and bundles live in this folder but never shape the binary.
$ignoredDirs = @("build", "prebuilt", "vcpkg_installed")
$onWindows = [Environment]::OSVersion.Platform -eq [PlatformID]::Win32NT
$utf8 = New-Object System.Text.UTF8Encoding $false

function Invoke-Checked([string]$Exe, [string[]]$Arguments, [string]$WorkingDirectory = $repo) {
  Push-Location $WorkingDirectory
  try {
    & $Exe @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Exe failed ($LASTEXITCODE)" }
  } finally {
    Pop-Location
  }
}

# The bridge's inputs, as repository paths with "/", in ordinal order so
# every machine and locale hashes them the same way.
function Get-Inputs {
  $files = New-Object System.Collections.Generic.List[string]
  $walk = {
    param([string]$dir)
    foreach ($entry in Get-ChildItem -LiteralPath $dir -Force) {
      if ($entry.PSIsContainer) {
        if ($dir -ne $source -or $ignoredDirs -notcontains $entry.Name) { & $walk $entry.FullName }
      } else {
        $files.Add($entry.FullName.Substring($repo.Length + 1).Replace("\", "/"))
      }
    }
  }
  & $walk $source
  $sorted = $files.ToArray()
  [Array]::Sort($sorted, [StringComparer]::Ordinal)
  return $sorted
}

function Get-InputsHash {
  $sha = [System.Security.Cryptography.SHA256]::Create()
  $stream = New-Object System.IO.MemoryStream
  foreach ($file in Get-Inputs) {
    # Line endings depend on the checkout, not on what gets built.
    $content = [IO.File]::ReadAllText((Join-Path $repo $file), $utf8).Replace("`r`n", "`n")
    $bytes = $utf8.GetBytes("$file`0$content`0")
    $stream.Write($bytes, 0, $bytes.Length)
  }
  $stream.Position = 0
  return ([BitConverter]::ToString($sha.ComputeHash($stream)) -replace "-", "").ToLowerInvariant()
}

function Get-Triplet {
  $arch = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString().ToLowerInvariant()
  if ($arch -ne "x64" -and $arch -ne "arm64") { throw "Unsupported architecture: $arch" }
  $platform = if ($onWindows) {
    "windows-static"
  } elseif ([System.Runtime.InteropServices.RuntimeInformation]::IsOSPlatform([System.Runtime.InteropServices.OSPlatform]::Linux)) {
    "linux"
  } elseif ([System.Runtime.InteropServices.RuntimeInformation]::IsOSPlatform([System.Runtime.InteropServices.OSPlatform]::OSX)) {
    "osx"
  } else {
    throw "Unsupported platform"
  }
  return "$arch-$platform"
}

function Get-Baseline {
  $manifest = Get-Content -LiteralPath (Join-Path $source "vcpkg.json") -Raw | ConvertFrom-Json
  return $manifest."builtin-baseline"
}

# Git from a standard installation folder (never PATH), or HYDRA_GIT_EXECUTABLE.
function Get-Git {
  $candidates = if ($env:HYDRA_GIT_EXECUTABLE) {
    @($env:HYDRA_GIT_EXECUTABLE)
  } elseif ($onWindows) {
    $programFiles = if ($env:ProgramFiles) { $env:ProgramFiles } else { "C:\Program Files" }
    @(Join-Path $programFiles "Git\cmd\git.exe")
  } else {
    @("/usr/bin/git", "/usr/local/bin/git", "/opt/homebrew/bin/git")
  }
  foreach ($candidate in $candidates) {
    if ([IO.Path]::IsPathRooted($candidate) -and (Test-Path -LiteralPath $candidate -PathType Leaf)) { return $candidate }
  }
  throw "Git was not found in a standard installation directory. Set HYDRA_GIT_EXECUTABLE to its absolute executable path."
}

# vcpkg at the manifest's baseline, in the cache.
function Install-Vcpkg([string]$cache, [string]$baseline) {
  $git = Get-Git
  $vcpkg = Join-Path $cache "v-$($baseline.Substring(0, 8))"
  if (-not (Test-Path -LiteralPath (Join-Path $vcpkg ".git"))) {
    New-Item -ItemType Directory -Force $vcpkg | Out-Null
    Invoke-Checked $git @("init", $vcpkg)
  }
  # a fresh clone has no HEAD yet (Windows PowerShell turns redirected
  # stderr into errors, which Stop would make fatal)
  $ErrorActionPreference = "Continue"
  $current = & $git -C $vcpkg rev-parse HEAD 2>$null
  $code = $LASTEXITCODE
  $ErrorActionPreference = "Stop"
  if ($code -ne 0 -or "$current".Trim() -ne $baseline) {
    Invoke-Checked $git @("-C", $vcpkg, "fetch", "--depth=1", "https://github.com/microsoft/vcpkg.git", $baseline)
    Invoke-Checked $git @("-C", $vcpkg, "checkout", "--detach", $baseline)
  }
  $exe = Join-Path $vcpkg $(if ($onWindows) { "vcpkg.exe" } else { "vcpkg" })
  if (-not (Test-Path -LiteralPath $exe)) {
    if ($onWindows) {
      $systemRoot = if ($env:SystemRoot) { $env:SystemRoot } else { "C:\Windows" }
      Invoke-Checked (Join-Path $systemRoot "System32\cmd.exe") @("/d", "/c", "bootstrap-vcpkg.bat", "-disableMetrics") $vcpkg
    } else {
      Invoke-Checked (Join-Path $vcpkg "bootstrap-vcpkg.sh") @("-disableMetrics")
    }
  }
  return @{ Root = $vcpkg; Exe = $exe }
}

# vcpkg's CMake bundle, so CMake and CTest need not be on PATH: `vcpkg fetch
# cmake` prints the executable's path after any download progress.
function Get-CmakeTools([string]$vcpkgExe) {
  Write-Host "Resolving CMake through vcpkg..."
  Push-Location (Split-Path $vcpkgExe)
  try {
    $output = & $vcpkgExe fetch cmake
    if ($LASTEXITCODE -ne 0) { throw "Unable to obtain CMake through vcpkg: exit $LASTEXITCODE" }
  } finally {
    Pop-Location
  }
  $cmake = "$(@($output)[-1])".Trim()
  $ctest = Join-Path (Split-Path $cmake) $(if ($onWindows) { "ctest.exe" } else { "ctest" })
  if (-not $cmake -or -not [IO.Path]::IsPathRooted($cmake) -or -not (Test-Path -LiteralPath $cmake) -or -not (Test-Path -LiteralPath $ctest)) {
    throw "vcpkg returned an incomplete CMake/CTest bundle: $($output -join ' ')"
  }
  return @{ Cmake = $cmake; Ctest = $ctest }
}

# CMake names its Visual Studio generators by version and year; only the version
# comes from the installation (its productLineVersion is not always the year).
function Get-GeneratorArgs([string]$arch, [string]$cmake) {
  if (-not $onWindows) { return @() }
  $generator = $env:CMAKE_GENERATOR
  if (-not $generator) {
    $programFilesX86 = if (${env:ProgramFiles(x86)}) { ${env:ProgramFiles(x86)} } else { "C:\Program Files (x86)" }
    $vswhere = Join-Path $programFilesX86 "Microsoft Visual Studio\Installer\vswhere.exe"
    $json = & $vswhere -latest -products "*" -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -format json
    if ($LASTEXITCODE -ne 0) { throw "Install Visual Studio C++ Build Tools with the Desktop development with C++ workload." }
    $installations = $json | Out-String | ConvertFrom-Json
    $installation = @($installations)[0]
    if (-not $installation) {
      throw "No Visual Studio C++ toolchain found. Install the Desktop development with C++ workload."
    }
    $version = "Visual Studio $($installation.installationVersion.Split('.')[0])"
    $capabilities = & $cmake -E capabilities | Out-String | ConvertFrom-Json
    $generator = $capabilities.generators | ForEach-Object { $_.name } | Where-Object { $_ -like "$version *" } | Select-Object -First 1
    if (-not $generator) { throw "CMake has no generator for $version. Set CMAKE_GENERATOR." }
  }
  $arguments = @("-G", $generator)
  if ($generator.StartsWith("Visual Studio ")) { $arguments += @("-A", $(if ($arch -eq "arm64") { "ARM64" } else { "x64" })) }
  return $arguments
}

# Builds, tests and installs the bridge into its build folder's stage.
function Invoke-Compile {
  $triplet = Get-Triplet
  $baseline = Get-Baseline
  $short = $baseline.Substring(0, 8)
  $cache = if ($env:HYDRA_NATIVE_CACHE) { $env:HYDRA_NATIVE_CACHE } else { Join-Path ([Environment]::GetFolderPath("UserProfile")) ".cache/hydra" }
  $vcpkg = Install-Vcpkg $cache $baseline
  $tools = Get-CmakeTools $vcpkg.Exe
  $build = Join-Path $source "build/$triplet-$short"
  $stage = Join-Path $build "stage"
  $installed = Join-Path $cache "i-$short"
  $sanitize = if ($env:HYDRA_TORRENT_SANITIZE -eq "1") { "ON" } else { "OFF" }
  $configure = @("--fresh", "-S", $source, "-B", $build) + @(Get-GeneratorArgs $triplet.Split("-")[0] $tools.Cmake) + @(
    "-DCMAKE_TOOLCHAIN_FILE=$(Join-Path $vcpkg.Root 'scripts/buildsystems/vcpkg.cmake')",
    "-DVCPKG_INSTALLED_DIR=$installed",
    "-DVCPKG_TARGET_TRIPLET=$triplet",
    "-DCMAKE_BUILD_TYPE=Release",
    "-DHYDRA_TORRENT_SANITIZE=$sanitize",
    "-DCMAKE_INSTALL_PREFIX=$stage"
  )
  Invoke-Checked $tools.Cmake $configure
  Invoke-Checked $tools.Cmake @("--build", $build, "--config", "Release", "--parallel")
  Invoke-Checked $tools.Ctest @("--test-dir", $build, "-C", "Release", "--output-on-failure")
  Invoke-Checked $tools.Cmake @("--install", $build, "--config", "Release")
  return @{ Triplet = $triplet; Stage = $stage; Installed = $installed }
}

# One notice file for every port built into the bridge. Ports with the same
# license text (all of Boost, for one) share a section; vcpkg-* ports are
# build helpers and ship nothing.
function Write-DependencyNotices([string]$installed, [string]$triplet, [string]$file) {
  $share = Join-Path $installed "$triplet/share"
  $names = @(Get-ChildItem -LiteralPath $share -Directory | ForEach-Object { $_.Name })
  [Array]::Sort($names, [StringComparer]::Ordinal)
  $texts = New-Object System.Collections.Generic.List[string]
  # keyed by the exact text (PowerShell's @{} ignores case)
  $ports = New-Object 'System.Collections.Generic.Dictionary[string,System.Collections.Generic.List[string]]' ([StringComparer]::Ordinal)
  foreach ($name in $names) {
    $copyright = Join-Path $share "$name/copyright"
    if ($name.StartsWith("vcpkg-") -or -not (Test-Path -LiteralPath $copyright -PathType Leaf)) { continue }
    $text = [IO.File]::ReadAllText($copyright, $utf8).Replace("`r`n", "`n").Replace("`r", "`n").Trim()
    if (-not $ports.ContainsKey($text)) {
      $texts.Add($text)
      $ports[$text] = New-Object System.Collections.Generic.List[string]
    }
    $ports[$text].Add($name)
  }
  $rule = "=" * 72
  $parts = @("Third-party notices for the libtorrent bridge ($triplet).`n")
  foreach ($text in $texts) {
    $parts += "$rule`n$($ports[$text] -join ', ')`n$rule`n`n$text`n"
  }
  [IO.File]::WriteAllText($file, ($parts -join "`n"), $utf8)
}

function Update-Prebuilt {
  $built = Invoke-Compile
  $dir = Join-Path $prebuiltRoot $built.Triplet
  if (Test-Path -LiteralPath $dir) { Remove-Item -LiteralPath $dir -Recurse -Force }
  New-Item -ItemType Directory -Force $dir | Out-Null
  foreach ($name in "bin", "lib") {
    $location = Join-Path $built.Stage $name
    if (Test-Path -LiteralPath $location) { Copy-Item -LiteralPath $location -Destination (Join-Path $dir $name) -Recurse }
  }
  Write-DependencyNotices $built.Installed $built.Triplet (Join-Path $dir $noticesName)
  [IO.File]::WriteAllText((Join-Path $dir $stampName), "$(Get-InputsHash)`n", $utf8)
  Write-Host "Updated the prebuilt torrent bridge in $dir"
}

# Fails unless every bundle, whatever its platform, matches the inputs.
function Test-Prebuilt {
  $hash = Get-InputsHash
  $stale = @()
  foreach ($dir in Get-ChildItem -LiteralPath $prebuiltRoot -Directory) {
    $stamp = Join-Path $dir.FullName $stampName
    if (-not (Test-Path -LiteralPath $stamp) -or ([IO.File]::ReadAllText($stamp)).Trim() -ne $hash) { $stale += $dir.Name }
  }
  if ($stale.Count) {
    Write-Host "Out of date prebuilt torrent bridges: $($stale -join ', ')"
    exit 1
  }
  Write-Host "Every prebuilt torrent bridge matches its inputs."
}

if ($Command -eq "update") { Update-Prebuilt } else { Test-Prebuilt }
