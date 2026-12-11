#Requires -Version 5.1
param(
    [string]$Tag = "",
    [switch]$PortableOnly
)

$ErrorActionPreference = 'Stop'

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$daemonDir = Join-Path $repoRoot 'daemon'
$desktopDir = Join-Path $repoRoot 'desktop'
$tauriDir = Join-Path $desktopDir 'src-tauri'
$distDir = Join-Path $repoRoot 'dist'

# Resolve version from Cargo.toml or explicit tag
$cargoToml = Get-Content (Join-Path $daemonDir 'Cargo.toml') -Raw
if ($cargoToml -match '(?m)^version\s*=\s*"([^"]+)"') {
    $cargoVer = $Matches[1]
} else {
    throw "Unable to read workspace version from daemon/Cargo.toml"
}

if ([string]::IsNullOrWhiteSpace($Tag)) {
    $Tag = "v$cargoVer"
}
$ver = $Tag.TrimStart('v')
if ($Tag -notmatch '^v[0-9]+\.[0-9]+\.[0-9]+([-.][0-9A-Za-z.]+)?$') {
    throw "Invalid release tag format: '$Tag' (expected vX.Y.Z)"
}

# Validate version parity across Windows desktop manifests
$pkgJson = Get-Content (Join-Path $desktopDir 'package.json') -Raw | ConvertFrom-Json
$tauriConf = Get-Content (Join-Path $tauriDir 'tauri.conf.json') -Raw | ConvertFrom-Json
$tauriCargo = Get-Content (Join-Path $tauriDir 'Cargo.toml') -Raw
$tauriCargoVer = if ($tauriCargo -match '(?m)^version\s*=\s*"([^"]+)"') { $Matches[1] } else { "" }

if ($cargoVer -ne $ver -or $pkgJson.version -ne $ver -or $tauriConf.version -ne $ver -or $tauriCargoVer -ne $ver) {
    throw "Version mismatch for ${Tag}: daemon=$cargoVer, desktop/package.json=$($pkgJson.version), tauri.conf.json=$($tauriConf.version), src-tauri/Cargo.toml=$tauriCargoVer"
}

New-Item -ItemType Directory -Force -Path $distDir | Out-Null

# 1. Build release oskod.exe & osko.exe
Write-Host "[osko] Building release daemon & CLI..." -ForegroundColor Cyan
Push-Location $daemonDir
try {
    cargo build --release -p oskod -p osko-cli
    if ($LASTEXITCODE -ne 0) { throw "daemon cargo build failed" }
} finally {
    Pop-Location
}

$oskodExe = Join-Path $daemonDir 'target\release\oskod.exe'
$oskoExe  = Join-Path $daemonDir 'target\release\osko.exe'

# Stage bundled daemon/CLI binaries for NSIS installer resource embedding
$stageResDir = Join-Path $tauriDir 'target\release-resources\bin'
New-Item -ItemType Directory -Force -Path $stageResDir | Out-Null
Copy-Item $oskodExe (Join-Path $stageResDir 'oskod.exe') -Force
Copy-Item $oskoExe  (Join-Path $stageResDir 'osko.exe')  -Force

# 2. Build desktop frontend & Tauri release binary (+ NSIS installer unless -PortableOnly)
Push-Location $desktopDir
try {
    pnpm install --frozen-lockfile=false
    if ($LASTEXITCODE -ne 0) { throw "pnpm install failed" }
    pnpm build
    if ($LASTEXITCODE -ne 0) { throw "pnpm build failed" }

    if (-not $PortableOnly) {
        Write-Host "[osko] Building Windows NSIS installer via Tauri CLI..." -ForegroundColor Cyan
        $overrideCfg = Join-Path $tauriDir 'target\tauri.release.override.json'
        @{
            bundle = @{
                resources = @{
                    "target/release-resources/bin/*" = "bin/"
                }
            }
        } | ConvertTo-Json -Depth 4 | Set-Content -Path $overrideCfg -Encoding UTF8

        pnpm tauri build --bundles nsis --config $overrideCfg
        if ($LASTEXITCODE -ne 0) { throw "pnpm tauri build --bundles nsis failed" }
    } else {
        Push-Location $tauriDir
        try {
            cargo build --release --features custom-protocol
            if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }
        } finally {
            Pop-Location
        }
    }
} finally {
    Pop-Location
}

$produced = @()

# 3. Copy NSIS setup.exe into dist/
if (-not $PortableOnly) {
    $nsisDir = Join-Path $tauriDir 'target\release\bundle\nsis'
    $nsisExe = Get-ChildItem -Path $nsisDir -Filter '*.exe' -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $nsisExe) {
        throw "NSIS installer not found in $nsisDir"
    }
    $setupDest = Join-Path $distDir "Osko-$Tag-windows-x64-setup.exe"
    Copy-Item $nsisExe.FullName $setupDest -Force
    $produced += $setupDest
}

# 4. Assemble self-contained portable ZIP (GUI + daemon + CLI + zero-build logon installer)
$portableRoot = Join-Path $distDir ".portable-staging-$Tag"
if (Test-Path $portableRoot) { Remove-Item $portableRoot -Recurse -Force }
$portableAppDir = Join-Path $portableRoot 'Osko'
$portableBinDir = Join-Path $portableAppDir 'bin'
New-Item -ItemType Directory -Force -Path $portableBinDir | Out-Null

$desktopExe = Join-Path $tauriDir 'target\release\osko-desktop.exe'
$webviewDll = Join-Path $tauriDir 'target\release\WebView2Loader.dll'
Copy-Item $desktopExe (Join-Path $portableAppDir 'Osko.exe') -Force
if (Test-Path $webviewDll) {
    Copy-Item $webviewDll (Join-Path $portableAppDir 'WebView2Loader.dll') -Force
}
Copy-Item $oskodExe (Join-Path $portableBinDir 'oskod.exe') -Force
Copy-Item $oskoExe  (Join-Path $portableBinDir 'osko.exe')  -Force

# Include zero-build helper to register the user-level 24/7 logon task
$setupHelper = @'
#Requires -Version 5.1
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$installRoot = Join-Path $env:LOCALAPPDATA 'Osko'
$binDir = Join-Path $installRoot 'bin'
$localCliDir = Join-Path $env:USERPROFILE '.local\bin'
$taskName = 'OskoDaemon'
$installedOskod = Join-Path $binDir 'oskod.exe'

Get-CimInstance Win32_Process -Filter "Name='oskod.exe'" -ErrorAction SilentlyContinue |
    Where-Object { $_.ExecutablePath -eq $installedOskod } |
    ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Start-Sleep -Milliseconds 300

New-Item -ItemType Directory -Force -Path $binDir | Out-Null
Copy-Item (Join-Path $here 'bin\oskod.exe') $installedOskod -Force
Copy-Item (Join-Path $here 'bin\osko.exe')  (Join-Path $binDir 'osko.exe') -Force
if (Test-Path $localCliDir) {
    Copy-Item (Join-Path $here 'bin\osko.exe') (Join-Path $localCliDir 'osko.exe') -Force
}

$vbs = Join-Path $binDir 'start-oskod-hidden.vbs'
$vbsBody = @"
Set WshShell = CreateObject("WScript.Shell")
rc = WshShell.Run("""$installedOskod""", 0, True)
WScript.Quit rc
"@
Set-Content -Path $vbs -Value $vbsBody -Encoding Unicode

$action = New-ScheduledTaskAction -Execute 'wscript.exe' -Argument "`"$vbs`""
$trigger = New-ScheduledTaskTrigger -AtLogOn -User $env:USERNAME
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1)
Register-ScheduledTask -TaskName $taskName -Action $action -Trigger $trigger -Settings $settings -Force | Out-Null
Start-ScheduledTask -TaskName $taskName
Start-Sleep -Seconds 2
& (Join-Path $binDir 'osko.exe') status
'@
Set-Content -Path (Join-Path $portableAppDir 'setup-daemon.ps1') -Value $setupHelper -Encoding UTF8

$zipDest = Join-Path $distDir "Osko-$Tag-windows-x64-portable.zip"
if (Test-Path $zipDest) { Remove-Item $zipDest -Force }
Compress-Archive -Path $portableAppDir -DestinationPath $zipDest -CompressionLevel Optimal
Remove-Item $portableRoot -Recurse -Force
$produced += $zipDest

Write-Host "`n[osko] Packaged Windows release artifacts:" -ForegroundColor Green
foreach ($f in $produced) {
    $hash = (Get-FileHash -Path $f -Algorithm SHA256).Hash.ToLowerInvariant()
    Write-Host ("  {0}  {1}" -f $hash, (Split-Path $f -Leaf))
}
