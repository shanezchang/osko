#Requires -Version 5.1
param(
    [switch]$SkipBuild,
    [switch]$NoAutoStart
)

$ErrorActionPreference = 'Stop'

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$daemonDir = Join-Path $repoRoot 'daemon'
$installRoot = Join-Path $env:LOCALAPPDATA 'Osko'
$binDir = Join-Path $installRoot 'bin'
$localCliDir = Join-Path $env:USERPROFILE '.local\bin'
$taskName = 'OskoDaemon'

if (-not $SkipBuild) {
    Write-Host "[osko] Building release oskod & osko..." -ForegroundColor Cyan
    Push-Location $daemonDir
    try {
        cargo build --release -p oskod -p osko-cli
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE" }
    } finally {
        Pop-Location
    }
}

$oskodSrc = Join-Path $daemonDir 'target\release\oskod.exe'
$oskoSrc  = Join-Path $daemonDir 'target\release\osko.exe'
if (-not (Test-Path $oskodSrc) -or -not (Test-Path $oskoSrc)) {
    throw "Release binaries not found in $daemonDir\target\release"
}

Write-Host "[osko] Stopping existing oskod installed at $binDir..." -ForegroundColor Cyan
$installedOskod = Join-Path $binDir 'oskod.exe'
Get-CimInstance Win32_Process -Filter "Name='oskod.exe'" -ErrorAction SilentlyContinue |
    Where-Object { $_.ExecutablePath -eq $installedOskod } |
    ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Start-Sleep -Milliseconds 400

New-Item -ItemType Directory -Force -Path $binDir | Out-Null
Copy-Item -Path $oskodSrc -Destination (Join-Path $binDir 'oskod.exe') -Force
Copy-Item -Path $oskoSrc  -Destination (Join-Path $binDir 'osko.exe')  -Force

if (Test-Path $localCliDir) {
    Copy-Item -Path $oskoSrc -Destination (Join-Path $localCliDir 'osko.exe') -Force
    Write-Host "[osko] Installed CLI to $localCliDir\osko.exe" -ForegroundColor Green
}

$vbsLauncher = Join-Path $binDir 'start-oskod-hidden.vbs'
$vbsBody = @"
Set WshShell = CreateObject("WScript.Shell")
rc = WshShell.Run("""$installedOskod""", 0, True)
WScript.Quit rc
"@
# UTF-16LE with BOM preserves non-ASCII (e.g. Chinese) user profile paths in WSH.
Set-Content -Path $vbsLauncher -Value $vbsBody -Encoding Unicode

if (-not $NoAutoStart) {
    Write-Host "[osko] Registering user-level logon task '$taskName'..." -ForegroundColor Cyan
    $action = New-ScheduledTaskAction -Execute 'wscript.exe' -Argument "`"$vbsLauncher`""
    $trigger = New-ScheduledTaskTrigger -AtLogOn -User $env:USERNAME
    $settings = New-ScheduledTaskSettingsSet `
        -AllowStartIfOnBatteries `
        -DontStopIfGoingOnBatteries `
        -ExecutionTimeLimit ([TimeSpan]::Zero) `
        -MultipleInstances IgnoreNew `
        -RestartCount 3 `
        -RestartInterval (New-TimeSpan -Minutes 1)
    Register-ScheduledTask -TaskName $taskName -Action $action -Trigger $trigger -Settings $settings -Force | Out-Null
    Write-Host "[osko] Scheduled task '$taskName' registered (no admin required)." -ForegroundColor Green
}

Write-Host "[osko] Launching background oskod..." -ForegroundColor Cyan
if (-not $NoAutoStart) {
    Start-ScheduledTask -TaskName $taskName
} else {
    Start-Process -FilePath 'wscript.exe' -ArgumentList "`"$vbsLauncher`"" -WindowStyle Hidden
}
Start-Sleep -Seconds 3

$oskoExe = Join-Path $binDir 'osko.exe'
& $oskoExe status
