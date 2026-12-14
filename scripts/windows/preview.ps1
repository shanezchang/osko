#Requires -Version 7.4
param([switch]$Build)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$desktop = Join-Path $repo 'desktop'
$native = Join-Path $desktop 'src-tauri'
$bin = Join-Path $repo 'daemon\target\release'
$data = Join-Path $repo 'daemon\target\preview'
$socket = Join-Path $data 'oskod.sock'
if ([Text.Encoding]::UTF8.GetByteCount($socket) -ge 108) {
    throw 'Repository path is too long for the local socket. Use a shorter checkout path.'
}
if ($Build) {
    $PSNativeCommandUseErrorActionPreference = $true
    pnpm --dir $desktop install --frozen-lockfile
    pnpm --dir $desktop build
    cargo build --locked --release --manifest-path (Join-Path $repo 'daemon\Cargo.toml')
    cargo build --locked --release --manifest-path (Join-Path $native 'Cargo.toml')
}
$client = Join-Path $native 'target\release\osko-desktop.exe'
$collector = Join-Path $bin 'oskod.exe'
if (!(Test-Path -LiteralPath $client) -or !(Test-Path -LiteralPath $collector)) {
    throw 'Release binaries not found. Run preview.ps1 -Build first.'
}
$null = New-Item -ItemType Directory -Force -Path $data
$envBlock = @{ OSKO_PREVIEW = '1'; OSKO_DATA_DIR = $data; WEBVIEW2_USER_DATA_FOLDER = (Join-Path $data 'webview') }
$lock = [IO.File]::Open((Join-Path $data 'preview.lock'), 'OpenOrCreate', 'ReadWrite', 'None')
try {
    $process = Start-Process -FilePath $collector -Environment $envBlock -WindowStyle Hidden -PassThru
    try {
        $deadline = [DateTime]::UtcNow.AddSeconds(15)
        do {
            if ($process.HasExited -or [DateTime]::UtcNow -gt $deadline) { throw 'Preview collector failed to start.' }
            Start-Sleep -Milliseconds 150
        } until (Test-Path -LiteralPath $socket)
        Write-Host "Osko preview: $data"
        Write-Host 'Close the preview window to exit and stop its collector.'
        $window = Start-Process -FilePath $client -Environment $envBlock -PassThru
        $window.WaitForExit()
        if ($window.ExitCode -ne 0) { throw "Desktop exited with code $($window.ExitCode)" }
    } finally {
        if (!$process.HasExited) {
            $ipc = [Net.Sockets.Socket]::new('Unix', 'Stream', 'Unspecified')
            try {
                $ipc.Connect([Net.Sockets.UnixDomainSocketEndPoint]::new($socket))
                [void]$ipc.Send([Text.Encoding]::UTF8.GetBytes('{"cmd":"shutdown"}' + "`n"))
            } finally {
                $ipc.Dispose()
                if (!$process.WaitForExit(6000)) { $process.Kill() }
            }
        }
    }
} finally {
    $lock.Dispose()
}
