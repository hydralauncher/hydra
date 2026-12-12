# Recompiles the overlay hook's shaders (crates/hydra-overlay-hook/shaders/overlay.hlsl)
# to the DXBC blobs the DLL embeds. Needs fxc.exe from the Windows SDK.
$ErrorActionPreference = "Stop"
$fxc = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin" -Recurse -Filter fxc.exe |
    Where-Object { $_.FullName -match "\\x64\\" } |
    Sort-Object FullName -Descending |
    Select-Object -First 1
if (-not $fxc) { throw "fxc.exe not found: install the Windows 10/11 SDK" }
$folder = Join-Path $PSScriptRoot "..\crates\hydra-overlay-hook\shaders"
$source = Join-Path $folder "overlay.hlsl"
& $fxc.FullName /nologo /T vs_5_0 /E vertex_main /O3 /Fo (Join-Path $folder "overlay_vs.dxbc") $source
if ($LASTEXITCODE -ne 0) { throw "vertex shader failed" }
& $fxc.FullName /nologo /T ps_5_0 /E pixel_main /O3 /Fo (Join-Path $folder "overlay_ps.dxbc") $source
if ($LASTEXITCODE -ne 0) { throw "pixel shader failed" }
