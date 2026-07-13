# Build BearCompress installer via Inno Setup 6.
#   .\scripts\build-installer.ps1 -Edition full
#   .\scripts\build-installer.ps1 -Edition lite
#   .\scripts\build-installer.ps1 -Edition full -SkipBuild
#
# Prerequisites:
#   - Inno Setup 6 (iscc.exe on PATH, or default install path)
#   - For full: Tauri build (npm run tauri build) or cargo build --release

param(
    [ValidateSet("full", "lite")]
    [string]$Edition = "full",
    [switch]$SkipBuild,
    [switch]$SkipIscc
)

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Set-Location $Root

$Dist = Join-Path $Root "dist"
$Staging = Join-Path $Dist "staging"
$InstallerDir = Join-Path $Root "assets\installer"

# egui binary (bearcompress-egui crate)
$AppExe = Join-Path $Root "target\release\bearcompress-egui.exe"
$Assets7z = Join-Path $Root "assets\7z"

function Find-Iscc {
    $cmd = Get-Command iscc.exe -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $candidates = @(
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
    )
    foreach ($c in $candidates) {
        if (Test-Path $c) { return $c }
    }
    return $null
}

Write-Host "=== build-installer ($Edition) ==="
Write-Host ""

if (-not $SkipBuild) {
    Write-Host "[1/3] cargo build --release -p bearcompress-egui..."
    cargo build --release -p bearcompress-egui
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
} else {
    Write-Host "[1/3] skip build (-SkipBuild)"
}

if (-not (Test-Path $AppExe) -and -not (Test-Path $AppExeFallback)) {
    throw "No binary found. Build first or provide -SkipBuild with an existing binary."
}

Write-Host "[2/3] staging -> $Staging"
if (Test-Path $Staging) { Remove-Item $Staging -Recurse -Force }
New-Item -ItemType Directory -Force -Path $Staging | Out-Null

# Copy binary
Copy-Item -Force $AppExe (Join-Path $Staging "bearcompress.exe")
Write-Host "  copied bearcompress-egui.exe as bearcompress.exe"

# Copy CLI binary
$CliExe = Join-Path $Root "target\release\bearcompress.exe"
if (Test-Path $CliExe) {
    Copy-Item -Force $CliExe (Join-Path $Staging "bearcompress-cli.exe")
    Write-Host "  copied CLI binary (bearcompress.exe -> bearcompress-cli.exe)"
} else {
    Write-Warning "CLI binary not found at $CliExe — build with: cargo build --release -p bearcompress-cli"
}

# Copy 7z assets
$staging7z = Join-Path $Staging "7z"
New-Item -ItemType Directory -Force -Path $staging7z | Out-Null
Copy-Item -Force (Join-Path $Assets7z "*") $staging7z
Write-Host "  copied 7z assets"

Write-Host "[3/3] Inno Setup"
if ($SkipIscc) {
    Write-Host "  skip (-SkipIscc). Staging ready at $Staging"
    exit 0
}

$Iscc = Find-Iscc
if (-not $Iscc) {
    Write-Warning "iscc.exe not found. Install Inno Setup 6 or add to PATH."
    Write-Host "Staging ready at $Staging"
    Write-Host "Compile manually: iscc /DEdition=$Edition `"$InstallerDir\bearcompress.iss`""
    exit 0
}

$Iss = Join-Path $InstallerDir "bearcompress.iss"
& $Iscc "/DEdition=$Edition" $Iss
if ($LASTEXITCODE -ne 0) { throw "ISCC failed" }

$OutDir = Join-Path $Dist "installer"
$OutFile = Join-Path $OutDir "BearCompress-setup-$Edition.exe"
Write-Host ""
Write-Host "Done."
if (Test-Path $OutFile) {
    Write-Host "Installer: $OutFile"
    $size = (Get-Item $OutFile).Length / 1MB
    Write-Host "Size: $([math]::Round($size, 1)) MB"
} else {
    Write-Host "Check output under $OutDir"
}
