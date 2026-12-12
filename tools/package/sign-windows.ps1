# Code-signs the Windows zip of a release with the HYDRA SOFTWARE LTDA
# certificate (release.yml's sign-windows job; CodeSignTool, through SSL.com's
# eSigner action, does the signing between the two phases).
#
# Smart App Control blocks unsigned code that Windows doesn't already know,
# DLLs included. So every program and library in the package must be signed,
# by us or by its maker (Microsoft, the Python Software Foundation), or be a
# byte-for-byte copy of a widely used public file (public-binaries.json).
#
# Every signing counts against the eSigner plan (Tier 1: 240 a year), so
# signed copies are kept in the builds bucket under neo/signing-cache/ (a
# prefix that never expires), named by the SHA-256 of the unsigned file. A
# file whose bytes haven't changed since an earlier release (FFmpeg and dav1d
# until vcpkg rebuilds them, the prebuilt torrent bridge, an unchanged overlay
# DLL) reuses its signed copy and costs nothing. A cached copy is used only
# once it checks out: a valid, timestamped HYDRA SOFTWARE LTDA signature over
# exactly the unsigned file's bytes (signed-copy.py).
#
# Phases:
#   prepare -Zip <zip> -Work <dir> [-MaxSignings <n>]
#     unpacks the zip into <dir>\stage, puts cached signed copies in place and
#     copies each file still to sign to <dir>\to-sign as <sha256><extension>.
#     Writes count=<files to sign> to GITHUB_OUTPUT. Fails if more than
#     -MaxSignings (20) are left, so a broken cache can't spend the plan.
#   finish -Zip <zip> -Work <dir>
#     checks what CodeSignTool wrote to <dir>\signed, stores it in the cache,
#     puts it in place, fails if anything in the package is still unsigned,
#     and writes the zip again where it was.
#
# The cache is the builds bucket (BUCKET, S3_ENDPOINT and the AWS_* keys, as
# in release.yml's publish job); -LocalCache <dir> uses a folder instead, to
# try the script on a machine.
param(
  [Parameter(Mandatory, Position = 0)][ValidateSet("prepare", "finish")][string]$Phase,
  [Parameter(Mandatory)][string]$Zip,
  [Parameter(Mandatory)][string]$Work,
  [int]$MaxSignings = 20,
  [string]$LocalCache = ""
)
$ErrorActionPreference = "Stop"

$organization = "HYDRA SOFTWARE LTDA"
$cachePrefix = "neo/signing-cache"
$codeExtensions = ".exe", ".dll", ".pyd", ".node", ".sys"
$python = if (Get-Command python -ErrorAction SilentlyContinue) { "python" } else { "py" }
$checker = Join-Path $PSScriptRoot "signed-copy.py"
$public = Get-Content -Raw (Join-Path $PSScriptRoot "public-binaries.json") | ConvertFrom-Json

New-Item -ItemType Directory -Force $Work | Out-Null
$Work = (Resolve-Path $Work).Path
$Zip = (Resolve-Path $Zip).Path
$stage = Join-Path $Work "stage"
$toSign = Join-Path $Work "to-sign"
$signed = Join-Path $Work "signed"
$plan = Join-Path $Work "plan.json"

function Get-Sha256([string]$path) {
  (Get-FileHash -Algorithm SHA256 -LiteralPath $path).Hash.ToLowerInvariant()
}

function Get-CodeFiles {
  Get-ChildItem -LiteralPath $stage -Recurse -File |
    Where-Object { $codeExtensions -contains $_.Extension.ToLowerInvariant() }
}

# Unsigned on purpose: a listed public file with its listed hash, or anything
# in a listed folder.
function Test-Public([string]$relative, [string]$sha256) {
  foreach ($entry in $public.files) {
    if ($entry.path -eq $relative) {
      if ($entry.sha256 -eq $sha256) { return $true }
      Write-Warning "$relative isn't the public file public-binaries.json lists ($sha256): signing it"
      return $false
    }
  }
  foreach ($folder in $public.folders) {
    if ($relative.StartsWith($folder.path + "\", [StringComparison]::OrdinalIgnoreCase)) { return $true }
  }
  $false
}

# Whether the file carries its own signature. Get-AuthenticodeSignature also
# reports a file as Valid when a catalog on this machine lists its hash, and a
# user's machine may not have that catalog: only an embedded signature counts.
# PE layout, as in signed-copy.py
$dosHeaderSize = 0x40
$peHeaderPointer = 0x3C       # e_lfanew: where the PE signature starts
$optionalHeaderStart = 24     # after "PE\0\0" and the COFF header
$pe32PlusMagic = 0x20B
$pe32DataDirectory = 96       # where the data directory starts in the optional header
$pe32PlusDataDirectory = 112
$securityEntryOffset = 4 * 8  # the certificate table's entry: index 4, 8 bytes each

function Test-EmbeddedSignature([string]$path) {
  $bytes = [IO.File]::ReadAllBytes($path)
  if ($bytes.Length -lt $dosHeaderSize -or $bytes[0] -ne 0x4D -or $bytes[1] -ne 0x5A) { throw "$path isn't a PE file" }
  $optional = [BitConverter]::ToInt32($bytes, $peHeaderPointer) + $optionalHeaderStart
  $isPe32Plus = [BitConverter]::ToUInt16($bytes, $optional) -eq $pe32PlusMagic
  $directories = $optional + $(if ($isPe32Plus) { $pe32PlusDataDirectory } else { $pe32DataDirectory })
  # the certificate table's address: zero when the file carries no signature
  [BitConverter]::ToUInt32($bytes, $directories + $securityEntryOffset) -ne 0
}

function Test-OurSignature([string]$path) {
  $signature = Get-AuthenticodeSignature -LiteralPath $path
  $signature.Status -eq "Valid" -and $signature.TimeStamperCertificate -and
    $signature.SignerCertificate.Subject -match "(^|, )O=$([regex]::Escape($organization))(,|$)"
}

# Exit 0 when $signedPath is $unsignedPath with our signature added.
function Test-SignedCopy([string]$unsignedPath, [string]$signedPath) {
  $ErrorActionPreference = "Continue"  # signed-copy.py reports on stderr
  & $python -I $checker $unsignedPath $signedPath
  $LASTEXITCODE -eq 0 -and (Test-OurSignature $signedPath)
}

function Get-CachedCopy([string]$key, [string]$destination) {
  if ($LocalCache) {
    $source = Join-Path $LocalCache $key
    if (-not (Test-Path -LiteralPath $source)) { return $false }
    Copy-Item -LiteralPath $source $destination
    return $true
  }
  $ErrorActionPreference = "Continue"  # a missing key is an error on stderr
  $uri = "s3://$env:BUCKET/$cachePrefix/$key"
  $out = & aws s3 cp $uri $destination --endpoint-url $env:S3_ENDPOINT --only-show-errors 2>&1
  if ($LASTEXITCODE -eq 0) { return $true }
  if ("$out" -match "\(404\)|Not Found|does not exist") { return $false }
  throw "couldn't read ${uri}: $out"
}

function Save-CachedCopy([string]$source, [string]$key) {
  if ($LocalCache) {
    New-Item -ItemType Directory -Force $LocalCache | Out-Null
    Copy-Item -Force -LiteralPath $source (Join-Path $LocalCache $key)
    return
  }
  & aws s3 cp $source "s3://$env:BUCKET/$cachePrefix/$key" --endpoint-url $env:S3_ENDPOINT --only-show-errors
  if ($LASTEXITCODE -ne 0) { throw "couldn't store $key in the signing cache" }
}

if ($Phase -eq "prepare") {
  foreach ($dir in $stage, $toSign, $signed) {
    if (Test-Path $dir) { Remove-Item -Recurse -Force $dir }
    New-Item -ItemType Directory $dir | Out-Null
  }
  Expand-Archive -LiteralPath $Zip -DestinationPath $stage
  $entries = [System.Collections.Generic.List[object]]::new()
  $reused = 0
  foreach ($file in Get-CodeFiles) {
    $relative = $file.FullName.Substring($stage.Length + 1)
    if (Test-EmbeddedSignature $file.FullName) {
      $signature = Get-AuthenticodeSignature -LiteralPath $file.FullName
      if ($signature.Status -eq "Valid") { continue }
      throw "$relative has a signature that doesn't check out: $($signature.Status) ($($signature.StatusMessage))"
    }
    $sha256 = Get-Sha256 $file.FullName
    if (Test-Public $relative $sha256) { continue }
    $key = $sha256 + $file.Extension.ToLowerInvariant()
    $cached = Join-Path $Work "cached$($file.Extension)"
    if (Get-CachedCopy $key $cached) {
      if (Test-SignedCopy $file.FullName $cached) {
        Move-Item -Force -LiteralPath $cached $file.FullName
        $reused++
        "reused   $relative"
        continue
      }
      Write-Warning "the cached copy of $relative ($key) doesn't check out: signing it again"
      Remove-Item -Force -LiteralPath $cached
    }
    Copy-Item -Force -LiteralPath $file.FullName (Join-Path $toSign $key)
    $entries.Add([pscustomobject]@{ path = $relative; key = $key })
    "to sign  $relative"
  }
  # the same bytes at two paths are signed once
  $count = @($entries | Select-Object -ExpandProperty key -Unique).Count
  ConvertTo-Json -InputObject $entries.ToArray() | Set-Content -Encoding utf8 $plan
  "$reused reused from the signing cache, $count to sign"
  if ($env:GITHUB_OUTPUT) { Add-Content -Encoding utf8 $env:GITHUB_OUTPUT "count=$count" }
  if ($count -gt $MaxSignings) {
    throw "$count files to sign is more than -MaxSignings ($MaxSignings): check the signing cache before spending the plan's signings"
  }
  # a cache miss leaves aws's exit code behind, and the step's pwsh wrapper
  # would fail on it
  exit 0
}

# finish
# ForEach-Object unrolls the array (Windows PowerShell passes it whole)
$entries = @(Get-Content -Raw $plan | ConvertFrom-Json | ForEach-Object { $_ })
foreach ($entry in $entries) {
  $result = Join-Path $signed $entry.key
  if (-not (Test-Path -LiteralPath $result)) { throw "CodeSignTool returned no $($entry.key) ($($entry.path))" }
  if (-not (Test-SignedCopy (Join-Path $toSign $entry.key) $result)) {
    throw "the signed $($entry.path) isn't the file sent to be signed with a valid, timestamped $organization signature"
  }
  Copy-Item -Force -LiteralPath $result (Join-Path $stage $entry.path)
  "signed   $($entry.path)"
}
foreach ($key in @($entries | Select-Object -ExpandProperty key -Unique)) {
  Save-CachedCopy (Join-Path $signed $key) $key
}
$left = foreach ($file in Get-CodeFiles) {
  $relative = $file.FullName.Substring($stage.Length + 1)
  if (Test-EmbeddedSignature $file.FullName) {
    $status = (Get-AuthenticodeSignature -LiteralPath $file.FullName).Status
    if ($status -ne "Valid") { "$relative ($status)" }
  } elseif (-not (Test-Public $relative (Get-Sha256 $file.FullName))) {
    "$relative (unsigned)"
  }
}
if ($left) { throw "still unsigned or invalid in the package:`n  $($left -join "`n  ")" }
Remove-Item -Force -LiteralPath $Zip
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $Zip
"{0} ({1:N0} MB), every program and library signed or public" -f $Zip, ((Get-Item -LiteralPath $Zip).Length / 1MB)
exit 0
