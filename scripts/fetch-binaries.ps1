param(
    [switch]$Force,
    [switch]$UseFullFfmpeg,
    [switch]$UseLocalFfmpeg,
    [string]$YtDlpVersion = "2025.03.31",
    [string]$MinimalFfmpegRepo = "KdirG/Serna",
    [string]$MinimalFfmpegTag = "ffmpeg-minimal-v7.1.1",
    [string]$FfmpegReleaseTag = "autobuild-2025-03-31-12-57",
    [string]$FfmpegAssetName = "ffmpeg-n7.1.1-7-g05390d6e4e-win64-gpl-7.1.zip"
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$ProjectRoot = Split-Path -Parent $PSScriptRoot
$BinDir = Join-Path $ProjectRoot "src-tauri\binaries"
$TargetTriple = "x86_64-pc-windows-msvc"

if (-not (Test-Path $BinDir)) {
    New-Item -ItemType Directory -Path $BinDir -Force | Out-Null
}

function Verify-Sha256FromSums {
    param(
        [string]$FilePath,
        [string]$AssetName,
        [string]$SumsUrl
    )
    Write-Host "[Serna] Verifying SHA-256 checksum for $AssetName..." -ForegroundColor Cyan
    $SumsText = (Invoke-WebRequest -Uri $SumsUrl -UseBasicParsing).Content
    $ExpectedHash = $null
    foreach ($line in ($SumsText -split "`r?`n")) {
        $trimmed = $line.Trim()
        if ($trimmed -match '^([0-9a-fA-F]{64})\s+\*?(.+)$') {
            $hash = $Matches[1].ToLowerInvariant()
            $name = $Matches[2].Trim()
            if ($name -eq $AssetName -or (Split-Path -Leaf $name) -eq $AssetName) {
                $ExpectedHash = $hash
                break
            }
        }
    }
    if (-not $ExpectedHash) {
        Remove-Item -Path $FilePath -Force -ErrorAction SilentlyContinue
        throw "SHA-256 entry for '$AssetName' not found in $SumsUrl"
    }
    $ActualHash = (Get-FileHash -Path $FilePath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($ActualHash -ne $ExpectedHash) {
        Remove-Item -Path $FilePath -Force -ErrorAction SilentlyContinue
        throw "SHA-256 mismatch for $AssetName! Expected $ExpectedHash, got $ActualHash"
    }
    Write-Host "[Serna] SHA-256 verified: $ActualHash" -ForegroundColor Green
}

# 1. Fetch pinned yt-dlp + verify official SHA2-256SUMS
$YtDlpDest = Join-Path $BinDir "yt-dlp-$TargetTriple.exe"
if ($Force -or -not (Test-Path $YtDlpDest)) {
    Write-Host "[Serna] Downloading pinned yt-dlp $YtDlpVersion..." -ForegroundColor Cyan
    $YtDlpBase = "https://github.com/yt-dlp/yt-dlp/releases/download/$YtDlpVersion"
    Invoke-WebRequest -Uri "$YtDlpBase/yt-dlp.exe" -OutFile $YtDlpDest -UseBasicParsing
    Verify-Sha256FromSums -FilePath $YtDlpDest -AssetName "yt-dlp.exe" -SumsUrl "$YtDlpBase/SHA2-256SUMS"
    Write-Host "[Serna] Saved verified $YtDlpDest" -ForegroundColor Green
} else {
    Write-Host "[Serna] yt-dlp already exists at $YtDlpDest (use -Force to re-download)" -ForegroundColor Yellow
}

# 2. Fetch pinned minimal ffmpeg (from KdirG/Serna releases) + verify SHA-256, with fallback to BtbN
$FfmpegDest = Join-Path $BinDir "ffmpeg-$TargetTriple.exe"
if ($Force -or -not (Test-Path $FfmpegDest)) {
    $LocalFfmpeg = Get-Command ffmpeg -ErrorAction SilentlyContinue
    if ($UseLocalFfmpeg -and $LocalFfmpeg -and (Test-Path $LocalFfmpeg.Source)) {
        Write-Host "[Serna] Copying local ffmpeg.exe from $($LocalFfmpeg.Source)..." -ForegroundColor Cyan
        Copy-Item -Path $LocalFfmpeg.Source -Destination $FfmpegDest -Force
        Write-Host "[Serna] Saved $FfmpegDest" -ForegroundColor Green
    } else {
        $MinimalDownloaded = $false
        if (-not $UseFullFfmpeg) {
            $MinimalAsset = "ffmpeg-$TargetTriple.exe"
            $MinimalBase = "https://github.com/$MinimalFfmpegRepo/releases/download/$MinimalFfmpegTag"
            Write-Host "[Serna] Downloading minimal Windows x64 ffmpeg ($MinimalFfmpegTag)..." -ForegroundColor Cyan
            try {
                & curl.exe -L --fail --silent --show-error -o $FfmpegDest "$MinimalBase/$MinimalAsset"
                if ($LASTEXITCODE -ne 0) {
                    throw "curl.exe exited with code $LASTEXITCODE"
                }
                Verify-Sha256FromSums -FilePath $FfmpegDest -AssetName $MinimalAsset -SumsUrl "$MinimalBase/checksums.sha256"
                $SizeMB = [math]::Round((Get-Item $FfmpegDest).Length / 1MB, 2)
                Write-Host "[Serna] Saved verified minimal ffmpeg ($SizeMB MB): $FfmpegDest" -ForegroundColor Green
                $MinimalDownloaded = $true
            } catch {
                Remove-Item -Path $FfmpegDest -Force -ErrorAction SilentlyContinue
                Write-Host "[Serna] Minimal ffmpeg release ($MinimalFfmpegTag) not available yet ($($_.Exception.Message)). Falling back to BtbN full build..." -ForegroundColor Yellow
            }
        }

        if (-not $MinimalDownloaded) {
            Write-Host "[Serna] Downloading pinned Windows x64 ffmpeg ($FfmpegReleaseTag)..." -ForegroundColor Cyan
            $TempDir = Join-Path ([System.IO.Path]::GetTempPath()) ("serna-ffmpeg-" + [System.Guid]::NewGuid().ToString("N"))
            New-Item -ItemType Directory -Path $TempDir -Force | Out-Null
            $ZipPath = Join-Path $TempDir $FfmpegAssetName
            $ExtractDir = Join-Path $TempDir "extracted"
            New-Item -ItemType Directory -Path $ExtractDir -Force | Out-Null

            try {
                $FfmpegBase = "https://github.com/BtbN/FFmpeg-Builds/releases/download/$FfmpegReleaseTag"
                & curl.exe -L --fail --silent --show-error -o $ZipPath "$FfmpegBase/$FfmpegAssetName"
                if ($LASTEXITCODE -ne 0) {
                    throw "curl.exe failed to download ffmpeg (exit code $LASTEXITCODE)"
                }
                Verify-Sha256FromSums -FilePath $ZipPath -AssetName $FfmpegAssetName -SumsUrl "$FfmpegBase/checksums.sha256"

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
                Write-Host "[Serna] Saved verified $FfmpegDest" -ForegroundColor Green
            } finally {
                if (Test-Path $TempDir) {
                    Remove-Item -Path $TempDir -Recurse -Force -ErrorAction SilentlyContinue
                }
            }
        }
    }
} else {
    Write-Host "[Serna] ffmpeg already exists at $FfmpegDest (use -Force to re-download)" -ForegroundColor Yellow
}

Write-Host "[Serna] Verified sidecar media binaries are ready." -ForegroundColor Green
