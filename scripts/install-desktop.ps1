param(
    [switch]$SkipBuild,
    [switch]$Launch
)

$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent $PSScriptRoot
$installDir = Join-Path $env:LOCALAPPDATA "Programs\My-Rust-TV"
$targetExe = Join-Path $installDir "my-rust-tv.exe"

function Resolve-Cargo {
    $cmd = Get-Command cargo -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $fallback = Join-Path $env:USERPROFILE ".cargo\bin\cargo.exe"
    if (Test-Path $fallback) { return $fallback }
    throw "cargo not found. Please install Rust toolchain first: https://rustup.rs/"
}

if (-not $SkipBuild) {
    $cargo = Resolve-Cargo
    foreach ($extraBin in @(
        (Join-Path $env:USERPROFILE ".cargo\bin"),
        "C:\msys64\mingw64\bin",
        "C:\msys64\ucrt64\bin"
    )) {
        if ((Test-Path $extraBin) -and ($env:PATH -notlike "*$extraBin*")) {
            $env:PATH = "$extraBin;$env:PATH"
        }
    }
    Write-Host "[1/3] Building release binary..." -ForegroundColor Cyan
    Push-Location $repoRoot
    try {
        & $cargo build --release
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build --release failed (exit code: $LASTEXITCODE)"
        }
    } finally {
        Pop-Location
    }
}

$builtExe = Join-Path $repoRoot "target\release\my-rust-tv.exe"
if (-not (Test-Path $builtExe)) {
    throw "Release binary not found: $builtExe"
}

Write-Host "[2/3] Installing to $installDir ..." -ForegroundColor Cyan
$running = Get-Process -Name "my-rust-tv" -ErrorAction SilentlyContinue
if ($running) {
    Write-Host "Stopping running My-Rust-TV instance before updating..." -ForegroundColor Yellow
    $running | Stop-Process -Force
    Start-Sleep -Milliseconds 400
}

New-Item -ItemType Directory -Force -Path $installDir | Out-Null
Copy-Item -Path $builtExe -Destination $targetExe -Force

Write-Host "[3/3] Creating Desktop and Start Menu shortcuts..." -ForegroundColor Cyan
$shell = New-Object -ComObject WScript.Shell

$desktopPath = [Environment]::GetFolderPath("Desktop")
$startMenuPath = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs"
$shortcuts = @(
    (Join-Path $desktopPath "My-Rust-TV.lnk"),
    (Join-Path $startMenuPath "My-Rust-TV.lnk")
)

foreach ($lnkPath in $shortcuts) {
    $shortcut = $shell.CreateShortcut($lnkPath)
    $shortcut.TargetPath = $targetExe
    $shortcut.WorkingDirectory = $installDir
    $shortcut.IconLocation = "$targetExe,0"
    $shortcut.Description = "My-Rust-TV - Binance USD-M Futures Desktop Client"
    $shortcut.Save()
}

Write-Host "Installed! Double-click 'My-Rust-TV' on your Desktop to launch." -ForegroundColor Green

if ($Launch) {
    Start-Process -FilePath $targetExe
}
