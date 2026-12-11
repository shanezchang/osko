#Requires -Version 5.1
param(
    [switch]$SkipBuild,
    [switch]$Launch
)

$ErrorActionPreference = 'Stop'

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$desktopDir = Join-Path $repoRoot 'desktop'
$tauriDir = Join-Path $desktopDir 'src-tauri'
$appDir = Join-Path $env:LOCALAPPDATA 'Osko\app'

if (-not $SkipBuild) {
    Write-Host "[osko] Building desktop frontend..." -ForegroundColor Cyan
    Push-Location $desktopDir
    try {
        pnpm install --frozen-lockfile=false
        if ($LASTEXITCODE -ne 0) { throw "pnpm install failed" }
        pnpm build
        if ($LASTEXITCODE -ne 0) { throw "pnpm build failed" }
    } finally {
        Pop-Location
    }

    Write-Host "[osko] Building Tauri v2 release host..." -ForegroundColor Cyan
    Push-Location $tauriDir
    try {
        cargo build --release --features custom-protocol
        if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }
    } finally {
        Pop-Location
    }
}

$exeSrc = Join-Path $tauriDir 'target\release\osko-desktop.exe'
$dllSrc = Join-Path $tauriDir 'target\release\WebView2Loader.dll'
if (-not (Test-Path $exeSrc)) {
    throw "Built binary not found: $exeSrc"
}

Get-Process -Name 'Osko','OskoApp' -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 400

New-Item -ItemType Directory -Force -Path $appDir | Out-Null
$exeDst = Join-Path $appDir 'OskoApp.exe'
Copy-Item -Path $exeSrc -Destination $exeDst -Force
if (Test-Path $dllSrc) {
    Copy-Item -Path $dllSrc -Destination (Join-Path $appDir 'WebView2Loader.dll') -Force
}

$startMenu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
$shortcutPath = Join-Path $startMenu 'Osko.lnk'
$shell = New-Object -ComObject WScript.Shell
$sc = $shell.CreateShortcut($shortcutPath)
$sc.TargetPath = $exeDst
$sc.WorkingDirectory = $appDir
$sc.IconLocation = "$exeDst,0"
$sc.Description = 'Osko — Hardware & Power Telemetry Workbench'
$sc.Save()

Write-Host "[osko] Installed OskoApp.exe to $exeDst" -ForegroundColor Green
Write-Host "[osko] Created Start Menu shortcut: $shortcutPath" -ForegroundColor Green

if ($Launch) {
    Start-Process -FilePath $exeDst
}
