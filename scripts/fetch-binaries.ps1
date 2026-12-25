param(
    [switch]$Force
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$ProjectRoot = Split-Path -Parent $PSScriptRoot
$BinDir = Join-Path $ProjectRoot "src-tauri\binaries"
$TargetTriple = "x86_64-pc-windows-msvc"

if (-not (Test-Path $BinDir)) {
    New-Item -ItemType Directory -Path $BinDir -Force | Out-Null
}

# 1. Fetch yt-dlp
$YtDlpDest = Join-Path $BinDir "yt-dlp-$TargetTriple.exe"
if ($Force -or -not (Test-Path $YtDlpDest)) {
    Write-Host "[Serna] Downloading latest yt-dlp.exe..." -ForegroundColor Cyan
    $YtDlpUrl = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe"
    Invoke-WebRequest -Uri $YtDlpUrl -OutFile $YtDlpDest -UseBasicParsing
    Write-Host "[Serna] Saved $YtDlpDest" -ForegroundColor Green
} else {
    Write-Host "[Serna] yt-dlp already exists at $YtDlpDest (use -Force to re-download)" -ForegroundColor Yellow
}

# 2. Fetch ffmpeg
$FfmpegDest = Join-Path $BinDir "ffmpeg-$TargetTriple.exe"
if ($Force -or -not (Test-Path $FfmpegDest)) {
    $LocalFfmpeg = Get-Command ffmpeg -ErrorAction SilentlyContinue
    if (-not $Force -and $LocalFfmpeg -and (Test-Path $LocalFfmpeg.Source)) {
        Write-Host "[Serna] Copying local ffmpeg.exe from $($LocalFfmpeg.Source)..." -ForegroundColor Cyan
        Copy-Item -Path $LocalFfmpeg.Source -Destination $FfmpegDest -Force
        Write-Host "[Serna] Saved $FfmpegDest" -ForegroundColor Green
    } else {
        Write-Host "[Serna] Downloading latest Windows x64 ffmpeg essentials build..." -ForegroundColor Cyan
        $TempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("serna-ffmpeg-" + [System.Guid]::NewGuid().ToString("N"))
        New-Item -ItemType Directory -Path $TempDir -Force | Out-Null
        $ZipPath = Join-Path $TempDir "ffmpeg.zip"
        $ExtractDir = Join-Path $TempDir "extracted"
        New-Item -ItemType Directory -Path $ExtractDir -Force | Out-Null

        try {
            $FfmpegUrl = "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip"
            & curl.exe -L --fail --silent --show-error -o $ZipPath $FfmpegUrl
            if ($LASTEXITCODE -ne 0) {
                throw "curl.exe failed to download ffmpeg (exit code $LASTEXITCODE)"
            }
            Write-Host "[Serna] Extracting ffmpeg.exe..." -ForegroundColor Cyan
            & tar.exe -xf $ZipPath -C $ExtractDir
            if ($LASTEXITCODE -ne 0) {
                Expand-Archive -Path $ZipPath -DestinationPath $ExtractDir -Force
            }

            $Found = Get-ChildItem -Path $ExtractDir -Filter "ffmpeg.exe" -Recurse | Select-Object -First 1
            if (-not $Found) {
                throw "ffmpeg.exe not found inside downloaded archive."
            }

            Copy-Item -Path $Found.FullName -Destination $FfmpegDest -Force
            Write-Host "[Serna] Saved $FfmpegDest" -ForegroundColor Green
        } finally {
            if (Test-Path $TempDir) {
                Remove-Item -Path $TempDir -Recurse -Force -ErrorAction SilentlyContinue
            }
        }
    }
} else {
    Write-Host "[Serna] ffmpeg already exists at $FfmpegDest (use -Force to re-download)" -ForegroundColor Yellow
}

Write-Host "[Serna] Sidecar media binaries are ready." -ForegroundColor Green
