# =============================================================================
# LynTerminal - Modern Business OS & Point of Sale Universal Windows Installer
# Official Repository: https://github.com/chronoarchon/LynTerminal
# One-Line Install:
#   irm https://raw.githubusercontent.com/chronoarchon/LynTerminal/main/install.ps1 | iex
# =============================================================================

$fallbackTag = "v3.5.8"
$defaultAssetName = "lynterminal_3.5.8_x64-setup.exe"

function Invoke-LynTerminalInstall {
[CmdletBinding()]
param(
    [switch]$Silent,
    [switch]$NoRun
)

$prevErrorAction = $ErrorActionPreference
$ErrorActionPreference = "Stop"

try {
# Enforce TLS 1.2 (and TLS 1.3 where supported)
$tlsProtocols = [Net.SecurityProtocolType]::Tls12
if ([Enum]::GetNames([Net.SecurityProtocolType]) -contains "Tls13") {
    $tlsProtocols = $tlsProtocols -bor [Net.SecurityProtocolType]::Tls13
}
[Net.ServicePointManager]::SecurityProtocol = $tlsProtocols

function Write-Banner {
    Write-Host ""
    Write-Host " ==============================================================" -ForegroundColor Cyan
    Write-Host "    __                 ______                   _             _ " -ForegroundColor White
    Write-Host "   / /  __  _ __  _   /_  __/__  ______ _  ___ (_)__  ___ _  / / " -ForegroundColor White
    Write-Host "  / /__/ / / / / / /   / / / -_)/ __/  ' \/ -_) / _ \/ _ `/ / /  " -ForegroundColor White
    Write-Host " /____/\_./_/_/_/_/   /_/  \__//_/ /_/_/_/\__/_/_//_/\_,_/ /_/   " -ForegroundColor White
    Write-Host ""
    Write-Host "          LynTerminal - Modern Business OS & Point of Sale     " -ForegroundColor Green
    Write-Host "                 Universal Windows Setup Engine                " -ForegroundColor Gray
    Write-Host " ==============================================================" -ForegroundColor Cyan
    Write-Host ""
}

Write-Banner

# 1. Architecture Check
$is64Bit = [Environment]::Is64BitOperatingSystem
if (-not $is64Bit) {
    Write-Host "[!] LynTerminal requires a 64-bit operating system (x86_64)." -ForegroundColor Red
    throw "LynTerminal requires a 64-bit operating system (x86_64)."
}

# 2. Check for WebView2 Runtime
$wv2Installed = $false
$wv2Keys = @(
    "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
    "HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
    "HKCU:\Software\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
    "HKCU:\Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
)
foreach ($k in $wv2Keys) {
    if (Test-Path $k) {
        $props = Get-ItemProperty -Path $k -ErrorAction SilentlyContinue
        if ($props.pv -and ($props.pv -ne "0.0.0.0")) {
            $candidateDirs = @()
            if ($props.location) {
                $candidateDirs += $props.location
            }
            if (${env:ProgramFiles(x86)}) {
                $candidateDirs += (Join-Path ${env:ProgramFiles(x86)} "Microsoft\EdgeWebView\Application")
            }
            if ($env:ProgramFiles) {
                $candidateDirs += (Join-Path $env:ProgramFiles "Microsoft\EdgeWebView\Application")
            }
            if ($env:LOCALAPPDATA) {
                $candidateDirs += (Join-Path $env:LOCALAPPDATA "Microsoft\EdgeWebView\Application")
            }
            foreach ($baseDir in $candidateDirs) {
                $exePath = Join-Path $baseDir "$($props.pv)\msedgewebview2.exe"
                if (Test-Path $exePath) {
                    $wv2Installed = $true
                    break
                }
            }
            if ($wv2Installed) { break }
        }
    }
}
if (-not $wv2Installed -and $env:LOCALAPPDATA) {
    $localBase = Join-Path $env:LOCALAPPDATA "Microsoft\EdgeWebView\Application"
    if (Test-Path $localBase) {
        $foundExe = Get-ChildItem -Path $localBase -Filter "msedgewebview2.exe" -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($foundExe) { $wv2Installed = $true }
    }
}

if ($wv2Installed) {
    Write-Host "[+] Microsoft Edge WebView2 Runtime: Detected" -ForegroundColor Green
} else {
    Write-Host "[*] Installing Microsoft Edge WebView2 Runtime (required for LynTerminal)..." -ForegroundColor Yellow
    $wv2Installer = Join-Path ([System.IO.Path]::GetTempPath()) "MicrosoftEdgeWebview2Setup.exe"
    try {
        $wcWv = New-Object System.Net.WebClient
        $wcWv.DownloadFile("https://go.microsoft.com/fwlink/p/?LinkId=2124703", $wv2Installer)
        $wvProc = Start-Process -FilePath $wv2Installer -ArgumentList "/silent /install" -Wait -PassThru
        if ($wvProc.ExitCode -ne 0) {
            Write-Host "[!] WebView2 bootstrapper exited with code $($wvProc.ExitCode). Continuing to LynTerminal setup..." -ForegroundColor Yellow
        } else {
            Write-Host "[+] Microsoft Edge WebView2 Runtime installed." -ForegroundColor Green
        }
    } catch {
        Write-Host "[!] Auto-install WebView2 notice: $_. Continuing to LynTerminal setup..." -ForegroundColor Yellow
    } finally {
        if (Test-Path $wv2Installer) { Remove-Item $wv2Installer -Force -ErrorAction SilentlyContinue }
    }
}

# 3. Determine Download URL (Latest GitHub Release Asset)
$repo = "chronoarchon/LynTerminal"
$downloadUrl = "https://github.com/chronoarchon/LynTerminal/releases/download/$fallbackTag/$defaultAssetName"
$checksumsUrl = "https://github.com/chronoarchon/LynTerminal/releases/download/$fallbackTag/SHA256SUMS.txt"
$assetName = $defaultAssetName

Write-Host "[*] Checking latest release metadata from GitHub..." -ForegroundColor Gray
# Always fail closed: require SHA256 verification before executing downloaded installers.
$requireChecksums = $true
try {
    $releasesList = Invoke-RestMethod -Uri "https://api.github.com/repos/$repo/releases?per_page=5" -Headers @{ "User-Agent" = "LynTerminal-Installer" } -TimeoutSec 10
    $releaseInfo = $releasesList | Where-Object { -not $_.draft -and ($_.assets | Where-Object { $_.name -like "*x64-setup.exe" -or $_.name -like "*setup.exe" }) } | Select-Object -First 1
    $exeAsset = $releaseInfo.assets | Where-Object { $_.name -like "*x64-setup.exe" -or $_.name -like "*setup.exe" } | Select-Object -First 1
    if ($exeAsset -and $exeAsset.browser_download_url) {
        $downloadUrl = $exeAsset.browser_download_url
        $assetName = $exeAsset.name
        $sumsAsset = $releaseInfo.assets | Where-Object { $_.name -eq "SHA256SUMS.txt" } | Select-Object -First 1
        if ($sumsAsset -and $sumsAsset.browser_download_url) {
            $checksumsUrl = $sumsAsset.browser_download_url
            $requireChecksums = $true
        } elseif ($releaseInfo.tag_name) {
            $checksumsUrl = "https://github.com/$repo/releases/download/$($releaseInfo.tag_name)/SHA256SUMS.txt"
        }
        Write-Host "[+] Found release asset: $assetName" -ForegroundColor Green
    }
} catch {
    Write-Host "[*] Using direct fallback release URL ($fallbackTag)" -ForegroundColor Gray
}

# 4. Download & Verify Binary
$tempDir = [System.IO.Path]::GetTempPath()
$installerPath = Join-Path $tempDir "lynterminal_setup.exe"

Write-Host "[*] Downloading installer to temporary directory..." -ForegroundColor Cyan
Write-Host "    Target: $installerPath" -ForegroundColor DarkGray

try {
    $wc = New-Object System.Net.WebClient
    $wc.Headers.Add("User-Agent", "LynTerminal-Installer")
    $wc.DownloadFile($downloadUrl, $installerPath)
    if (-not (Test-Path $installerPath)) { throw "Downloaded file missing." }
    $fileSize = (Get-Item $installerPath).Length
    if ($fileSize -lt 1048576) {
        throw "Downloaded installer is unexpectedly small ($fileSize bytes)."
    }
    $headerBytes = New-Object byte[] 2
    $fs = [System.IO.File]::OpenRead($installerPath)
    try {
        $bytesRead = $fs.Read($headerBytes, 0, 2)
    } finally {
        $fs.Dispose()
    }
    if ($bytesRead -lt 2 -or $headerBytes[0] -ne 0x4D -or $headerBytes[1] -ne 0x5A) {
        throw "Downloaded installer does not have a valid Windows PE (MZ) signature."
    }
    $fileSizeMb = [math]::Round($fileSize / 1MB, 2)
    Write-Host "[+] Download complete: $fileSizeMb MB verified." -ForegroundColor Green

    # Verify SHA256 against release SHA256SUMS.txt (enforced whenever published in release)
    $sumsText = $null
    try {
        $wcSums = New-Object System.Net.WebClient
        $wcSums.Headers.Add("User-Agent", "LynTerminal-Installer")
        $sumsText = $wcSums.DownloadString($checksumsUrl)
    } catch {
        if ($requireChecksums) {
            Remove-Item $installerPath -Force -ErrorAction SilentlyContinue
            throw "Failed to download required SHA256SUMS.txt: $_"
        }
    }
    if ($null -ne $sumsText) {
        $escapedAsset = [regex]::Escape($assetName)
        $match = [regex]::Match($sumsText, "(?im)^([a-f0-9]{64})\s+(?:\./)?$escapedAsset\s*$")
        if ($match.Success) {
            $expectedHash = $match.Groups[1].Value.ToLowerInvariant()
            $actualHash = (Get-FileHash -Path $installerPath -Algorithm SHA256).Hash.ToLowerInvariant()
            if ($actualHash -ne $expectedHash) {
                Remove-Item $installerPath -Force -ErrorAction SilentlyContinue
                throw "SHA256 verification failed for $assetName (expected $expectedHash, got $actualHash)."
            }
            Write-Host "[+] SHA256 checksum verified against SHA256SUMS.txt" -ForegroundColor Green
        } else {
            Remove-Item $installerPath -Force -ErrorAction SilentlyContinue
            throw "SHA256SUMS.txt did not contain an entry for $assetName."
        }
    }
} catch {
    Write-Host "[!] Failed to download or verify installer package: $_" -ForegroundColor Red
    Write-Host "[*] Please download manually from: https://github.com/$repo/releases" -ForegroundColor Yellow
    throw
}

# 5. Execute Setup (unless -NoRun was requested)
if ($NoRun) {
    Write-Host "[+] Installer verified and staged at: $installerPath (skipping execution due to -NoRun)." -ForegroundColor Green
    return
}

Write-Host "[*] Launching installer package..." -ForegroundColor Cyan
if ($Silent) {
    $proc = Start-Process -FilePath $installerPath -ArgumentList "/S" -Wait -PassThru
    if ($proc.ExitCode -ne 0) {
        throw "Installer exited with code $($proc.ExitCode)"
    }
    Write-Host "[+] LynTerminal installed silently." -ForegroundColor Green
} else {
    Start-Process -FilePath $installerPath
    Write-Host "[+] Installation wizard started. Complete the on-screen steps." -ForegroundColor Green
}

Write-Host ""
Write-Host "==============================================================" -ForegroundColor Cyan
Write-Host " [OK] Setup launched! Welcome to LynTerminal Business OS.      " -ForegroundColor Green
Write-Host "==============================================================" -ForegroundColor Cyan
Write-Host ""
} finally {
    $ErrorActionPreference = $prevErrorAction
}
}

$isSilent = ($args -contains "-Silent") -or ($env:LYNTERMINAL_SILENT -eq "1")
$isNoRun = ($args -contains "-NoRun") -or ($env:LYNTERMINAL_NO_RUN -eq "1")
Invoke-LynTerminalInstall -Silent:$isSilent -NoRun:$isNoRun
