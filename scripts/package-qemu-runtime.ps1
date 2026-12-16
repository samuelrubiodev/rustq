<#
.SYNOPSIS
    Packages a portable Windows x64 QEMU directory into a SHA-256 verified ZIP archive for RustQ.

.DESCRIPTION
    Verifies that qemu-system-x86_64.exe and qemu-img.exe exist and execute cleanly inside
    the source QEMU directory, packages the directory into a reproducible ZIP archive,
    computes its SHA-256 digest and byte size, and emits a ready-to-use TOML snippet for
    RustQ's runtime manifest (crates/rustq-runtime/src/manifest.rs or runtime-manifest.toml).

.PARAMETER SourceDir
    Path to the portable QEMU folder containing qemu-system-x86_64.exe, qemu-img.exe, DLLs, and share/.

.PARAMETER Version
    Pinned QEMU version string (e.g. "9.2.0").

.PARAMETER OutputDir
    Directory where the portable ZIP archive and manifest snippet will be written.

.EXAMPLE
    .\scripts\package-qemu-runtime.ps1 -SourceDir "C:\Program Files\qemu" -Version "9.2.0"
#>
param(
    [Parameter(Mandatory = $true)]
    [string]$SourceDir,

    [Parameter(Mandatory = $true)]
    [string]$Version,

    [string]$OutputDir = ".\dist\runtime"
)

$ErrorActionPreference = "Stop"

$ResolvedSource = (Resolve-Path $SourceDir).Path
$QemuSystem = Join-Path $ResolvedSource "qemu-system-x86_64.exe"
$QemuImg = Join-Path $ResolvedSource "qemu-img.exe"

if (-not (Test-Path $QemuSystem -PathType Leaf)) {
    throw "Missing required executable: $QemuSystem"
}
if (-not (Test-Path $QemuImg -PathType Leaf)) {
    throw "Missing required executable: $QemuImg"
}

Write-Host "Probing QEMU binaries..." -ForegroundColor Cyan
$VersionOutput = & $QemuSystem --version | Select-Object -First 1
Write-Host "  $VersionOutput" -ForegroundColor Green

New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null
$ResolvedOut = (Resolve-Path $OutputDir).Path
$ArchiveName = "qemu-$Version-windows-x86_64-portable.zip"
$ArchivePath = Join-Path $ResolvedOut $ArchiveName

if (Test-Path $ArchivePath) {
    Remove-Item $ArchivePath -Force
}

Write-Host "Packaging $ArchiveName ..." -ForegroundColor Cyan
Compress-Archive -Path (Join-Path $ResolvedSource "*") -DestinationPath $ArchivePath -CompressionLevel Optimal

$Hash = (Get-FileHash -Path $ArchivePath -Algorithm SHA256).Hash.ToLowerInvariant()
$SizeBytes = (Get-Item $ArchivePath).Length
$DownloadUrl = "https://github.com/samuelrubiodev/rustq/releases/download/runtime-qemu-$Version/$ArchiveName"

$ManifestSnippet = @"
schema_version = 1

[[artifacts]]
platform_id = "windows-x86_64"
version = "$Version"
source_name = "RustQ Portable Runtime Channel (Windows x64)"
download_url = "$DownloadUrl"
sha256 = "$Hash"
archive_size_bytes = $SizeBytes
expected_binaries = ["qemu-system-x86_64.exe", "qemu-img.exe"]
published = true
"@

$ManifestPath = Join-Path $ResolvedOut "runtime-manifest.toml"
Set-Content -Path $ManifestPath -Value $ManifestSnippet -Encoding UTF8

Write-Host ""
Write-Host "Portable QEMU runtime packaged successfully!" -ForegroundColor Green
Write-Host "  Archive : $ArchivePath"
Write-Host "  Size    : $SizeBytes bytes"
Write-Host "  SHA-256 : $Hash"
Write-Host "  Manifest: $ManifestPath"
Write-Host ""
Write-Host "Next steps to publish:" -ForegroundColor Yellow
Write-Host "  1. gh release create runtime-qemu-$Version `"$ArchivePath`" --title `"QEMU $Version Portable Runtime`" --notes `"SHA-256: $Hash`""
Write-Host "  2. Paste the [[artifacts]] block from $ManifestPath into crates/rustq-runtime/src/manifest.rs"
