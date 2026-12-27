param(
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"
Push-Location $PSScriptRoot
try {
    if (-not $SkipBuild) {
        & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "build.ps1")
        if ($LASTEXITCODE -ne 0) {
            throw "build.ps1 failed with exit code $LASTEXITCODE"
        }
    }

    $distDir = Join-Path $PSScriptRoot "dist"
    if (-not (Test-Path $distDir)) {
        New-Item -ItemType Directory -Path $distDir | Out-Null
    }

    # 1. Build Inno Setup Installer
    $iscc = Get-Command iscc -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source
    if (-not $iscc) {
        $iscc = Get-ChildItem `
            "${env:ProgramFiles}\Inno Setup*", `
            "${env:ProgramFiles(x86)}\Inno Setup*", `
            "${env:LOCALAPPDATA}\Programs\Inno Setup*" `
            -Filter "ISCC.exe" -Recurse -ErrorAction SilentlyContinue |
            Select-Object -First 1 -ExpandProperty FullName
    }
    if (-not $iscc) {
        throw "Inno Setup compiler (ISCC.exe) not found."
    }

    $issPath = Join-Path $PSScriptRoot "installer\AutumnDeck.iss"
    & $iscc $issPath
    if ($LASTEXITCODE -ne 0) {
        throw "ISCC.exe failed with exit code $LASTEXITCODE"
    }

    # 2. Build Clean Portable ZIP (tests self-healing AutumnXamlTap.dll ACL automatically)
    $stageDir = Join-Path $distDir "portable_stage"
    if (Test-Path $stageDir) {
        Remove-Item $stageDir -Recurse -Force
    }
    New-Item -ItemType Directory -Path $stageDir | Out-Null

    Copy-Item (Join-Path $PSScriptRoot "AutumnDeck.exe") $stageDir
    $wdExe = Join-Path $PSScriptRoot "AutumnWatchdog.exe"
    if (Test-Path $wdExe) { Copy-Item $wdExe $stageDir }
    Copy-Item (Join-Path $PSScriptRoot "AutumnXamlTap.dll") $stageDir
    Copy-Item (Join-Path $PSScriptRoot "assets\AutumnDeck.ico") $stageDir
    $starterMp4 = Join-Path $PSScriptRoot "assets\Autumn_Sanctuary_Starter.mp4"
    if (Test-Path $starterMp4) {
        $wpStage = Join-Path $stageDir "Wallpapers"
        New-Item -ItemType Directory -Path $wpStage | Out-Null
        Copy-Item $starterMp4 $wpStage
    }
    $cosmosSrc = Join-Path $PSScriptRoot "Cosmos"
    if (Test-Path $cosmosSrc) {
        Copy-Item $cosmosSrc (Join-Path $stageDir "Cosmos") -Recurse -Force
    }
    $modelsSrc = Join-Path $PSScriptRoot "Models"
    if (Test-Path $modelsSrc) {
        Copy-Item $modelsSrc (Join-Path $stageDir "Models") -Recurse -Force
    }
    $noticesSrc = Join-Path $PSScriptRoot "THIRD_PARTY_NOTICES.md"
    if (Test-Path $noticesSrc) {
        Copy-Item $noticesSrc $stageDir
    }

    $portableMarker = @"
AutumnDeck Portable Mode
Keep this file beside AutumnDeck.exe to store all settings, themes, wallpapers, caches, and logs inside .\Data\ with zero Windows Registry entries.
You can also toggle Portable Mode inside AutumnDeck Studio -> Settings (desktop builds).
"@
    Set-Content -Path (Join-Path $stageDir "portable.txt") -Value $portableMarker -Encoding UTF8

    $appVersion = "2.2.9"
    $readme = @"
AutumnDeck v$appVersion (True Portable Edition)
=========================================

Requirements:
- Windows 11 64-bit (22H2 / 23H2 / 24H2 / 26H2) recommended for native XAML taskbar transparency
- Windows 10 64-bit (2004+) supported for Virtual Docks, Desktop Widgets, and Video Wallpaper

Quick Start:
1. Extract all files in this folder together (keep AutumnDeck.exe, AutumnXamlTap.dll,
   and portable.txt in the same directory).
2. Right-click AutumnDeck-$appVersion-Portable.zip -> Properties -> check 'Unblock' before extracting.
3. Double-click AutumnDeck.exe.
   - True Portable Mode is active by default via portable.txt (or .\Data\config.ini): all config,
     backups, themes, wallpapers, TapCache, and diagnostics stay inside .\Data\ beside AutumnDeck.exe,
     with zero AppData folders and zero Windows Registry / Task Scheduler startup entries.
   - Required permissions on AutumnXamlTap.dll are verified and repaired automatically.
   - Right-click the tray icon or run AutumnDeck.exe again to open AutumnDeck Studio.

Helpful Commands:
- Open Studio:            AutumnDeck.exe --settings
- Start minimized:        AutumnDeck.exe --minimized
- Force portable mode:    AutumnDeck.exe --portable
- Exit cleanly:           AutumnDeck.exe --quit
- Restore native taskbar: AutumnDeck.exe --restore
- Clean uninstall prep:   AutumnDeck.exe --uninstall-cleanup
"@
    Set-Content -Path (Join-Path $stageDir "README.txt") -Value $readme -Encoding UTF8

    $zipPath = Join-Path $distDir "AutumnDeck-$appVersion-Portable.zip"
    if (Test-Path $zipPath) {
        Remove-Item $zipPath -Force
    }
    Compress-Archive -Path (Join-Path $stageDir "*") -DestinationPath $zipPath -CompressionLevel Optimal
    Remove-Item $stageDir -Recurse -Force

    $setupExe = Join-Path $distDir "AutumnDeck-Setup-$appVersion.exe"
    $setupHash = (Get-FileHash -Path $setupExe -Algorithm SHA256).Hash.ToLowerInvariant()
    $portableHash = (Get-FileHash -Path $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
    $latestManifest = [ordered]@{
        version         = $appVersion
        tag             = "v$appVersion"
        setup_url       = "https://github.com/Shreyas123g/AutumnDeck/releases/download/v$appVersion/AutumnDeck-Setup-$appVersion.exe"
        setup_sha256    = $setupHash
        portable_url    = "https://github.com/Shreyas123g/AutumnDeck/releases/download/v$appVersion/AutumnDeck-$appVersion-Portable.zip"
        portable_sha256 = $portableHash
        release_url     = "https://github.com/Shreyas123g/AutumnDeck/releases/tag/v$appVersion"
        notes           = "Spotlight Search (Alt + Space & Dock icon with live image previews, Recent Launches & Auto-Match themes), expanded Dynamic Notch utilities & Drop Shelf Converter, Online Community Wallpapers & in-app Skin/Wallpaper submissions with review rules, Day-to-Night sky clock, widget/popup/corner fixes, and ~50% lower steady-state RAM with instant Spotlight open."
    }
    $latestJsonPath = Join-Path $distDir "latest.json"
    ($latestManifest | ConvertTo-Json -Depth 3) | Set-Content -Path $latestJsonPath -Encoding UTF8

    Write-Host ""
    Write-Host "PACKAGE_OK"
    Write-Host "  Installer: $setupExe ($((Get-Item $setupExe).Length) bytes, sha256=$setupHash)"
    Write-Host "  Portable:  $zipPath ($((Get-Item $zipPath).Length) bytes, sha256=$portableHash)"
    Write-Host "  Manifest:  $latestJsonPath"
} finally {
    Pop-Location
}
