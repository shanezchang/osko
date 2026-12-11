#Requires -Version 5.1
param(
    [switch]$PurgeData
)

$ErrorActionPreference = 'Stop'

$installRoot = Join-Path $env:LOCALAPPDATA 'Osko'
$localCli = Join-Path $env:USERPROFILE '.local\bin\osko.exe'
$taskName = 'OskoDaemon'

Write-Host "[osko] Stopping oskod..." -ForegroundColor Cyan
$installedOskod = Join-Path $installRoot 'bin\oskod.exe'
Get-CimInstance Win32_Process -Filter "Name='oskod.exe'" -ErrorAction SilentlyContinue |
    Where-Object { $_.ExecutablePath -eq $installedOskod } |
    ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }

if (Get-ScheduledTask -TaskName $taskName -ErrorAction SilentlyContinue) {
    Unregister-ScheduledTask -TaskName $taskName -Confirm:$false
    Write-Host "[osko] Removed scheduled task '$taskName'." -ForegroundColor Green
}

if (Test-Path $localCli) {
    Remove-Item $localCli -Force -ErrorAction SilentlyContinue
}

if ($PurgeData) {
    if (Test-Path $installRoot) {
        Remove-Item $installRoot -Recurse -Force
        Write-Host "[osko] Purged all telemetry data at $installRoot." -ForegroundColor Yellow
    }
} else {
    $binDir = Join-Path $installRoot 'bin'
    if (Test-Path $binDir) {
        Remove-Item $binDir -Recurse -Force
    }
    Write-Host "[osko] Uninstalled binaries; preserved telemetry history at $installRoot." -ForegroundColor Green
}
