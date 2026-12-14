<#
.SYNOPSIS
    Stages a lean, GUI-free VideoLAN libVLC runtime into `media_engine\vlc\` for OctoKing.
.DESCRIPTION
    Copies `libvlc.dll`, `libvlccore.dll`, license notices, and non-GUI playback/codec plugins
    from an existing VLC installation into `media_engine\vlc\` so OctoKing Media Player can
    ship or run self-contained while preserving LGPLv2.1+ replacement rights.
#>

param(
    [string]$VlcSource = "C:\Program Files\VideoLAN\VLC",
    [string]$TargetDir = (Join-Path (Split-Path -Parent $PSScriptRoot) "dist\media_engine\vlc")
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path (Join-Path $VlcSource "libvlc.dll"))) {
    throw "Could not find libvlc.dll in $VlcSource"
}

$pluginsSrc = Join-Path $VlcSource "plugins"
if (-not (Test-Path $pluginsSrc)) {
    throw "Could not find plugins directory in $VlcSource"
}

New-Item -ItemType Directory -Path $TargetDir -Force | Out-Null
$pluginsDst = Join-Path $TargetDir "plugins"
New-Item -ItemType Directory -Path $pluginsDst -Force | Out-Null

foreach ($f in @("libvlc.dll", "libvlccore.dll", "COPYING.txt", "AUTHORS.txt")) {
    $srcFile = Join-Path $VlcSource $f
    if (Test-Path $srcFile) {
        Copy-Item $srcFile -Destination $TargetDir -Force
    }
}

# Skip standalone VLC desktop UI, Lua scripting, and hardware window plugins (`gui`, `lua`, `control`).
$skipDirs = @("gui", "lua", "control", "services_discovery")
Get-ChildItem $pluginsSrc -Directory | Where-Object { $_.Name -notin $skipDirs } | ForEach-Object {
    $destSub = Join-Path $pluginsDst $_.Name
    Copy-Item $_.FullName -Destination $pluginsDst -Recurse -Force
}

$totalMb = [math]::Round(((Get-ChildItem $TargetDir -Recurse -File | Measure-Object -Property Length -Sum).Sum / 1MB), 2)
Write-Host "Staged isolated libVLC runtime at $TargetDir ($totalMb MB)."
