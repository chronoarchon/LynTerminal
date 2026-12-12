@echo off
setlocal EnableDelayedExpansion

title LynTerminal Installer
color 0F

echo.
echo  ==============================================================
echo     __                 ______                   _             _ 
echo    / /  __  _ __  _   /_  __/__  ______ _  ___ (_)__  ___ _  / / 
echo   / /__/ / / / / / /   / / / -_)/ __/  ' \/ -_) / _ \/ _ `/ / /  
echo  /____/\_./_/_/_/_/   /_/  \__//_/ /_/_/_/\__/_/_//_/\_,_/ /_/   
echo.
echo           LynTerminal - Modern Business OS & Point of Sale
echo                    Universal Windows Installer
echo  ==============================================================
echo.

:: 1. Architecture Check
if "%PROCESSOR_ARCHITECTURE%" neq "AMD64" (
    if "%PROCESSOR_ARCHITEW6432%" neq "AMD64" (
        echo [ERROR] 32-bit Windows is not supported. LynTerminal requires 64-bit Windows.
        pause
        exit /b 1
    )
)

echo [*] Target Platform: Windows 64-bit (x86_64)
echo [*] Fetching latest release binary from GitHub Releases...

:: 2. Download Installer using PowerShell with TLS 1.2+
set "ASSET_NAME=lynterminal_1.7.12_x64-setup.exe"
set "INSTALLER_URL=https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.12/%ASSET_NAME%"
set "CHECKSUMS_URL=https://github.com/chronoarchon/LynTerminal/releases/download/v1.7.12/SHA256SUMS.txt"
set "DEST_FILE=%TEMP%\lynterminal_1.7.12_setup.exe"

powershell -NoProfile -ExecutionPolicy Bypass -Command ^
    "[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12 -bor [Net.SecurityProtocolType]::Tls13; " ^
    "$wc = New-Object System.Net.WebClient; " ^
    "$wc.Headers.Add('User-Agent', 'LynTerminal-Installer'); " ^
    "Write-Host '[*] Downloading LynTerminal v1.7.12...'; " ^
    "$dest = $env:DEST_FILE; " ^
    "$wc.DownloadFile($env:INSTALLER_URL, $dest); " ^
    "if (-not (Test-Path $dest) -or (Get-Item $dest).Length -lt 1048576) { exit 1 } " ^
    "$hdr = New-Object byte[] 2; $fs = [System.IO.File]::OpenRead($dest); try { $n = $fs.Read($hdr, 0, 2) } finally { $fs.Dispose() }; " ^
    "if ($n -lt 2 -or $hdr[0] -ne 0x4D -or $hdr[1] -ne 0x5A) { Remove-Item $dest -Force -ErrorAction SilentlyContinue; Write-Host '[ERROR] Invalid PE signature'; exit 1 } " ^
    "$sums = $null; try { $wc2 = New-Object System.Net.WebClient; $wc2.Headers.Add('User-Agent', 'LynTerminal-Installer'); $sums = $wc2.DownloadString($env:CHECKSUMS_URL) } catch { if ($_.Exception.Message -notmatch '\(404\)') { Write-Host '[ERROR] Checksum download failed'; exit 2 } } " ^
    "if ($null -ne $sums) { $m = [regex]::Match($sums, '(?im)^([a-f0-9]{64})\s+(?:\./)?' + [regex]::Escape($env:ASSET_NAME) + '\s*$'); if (-not $m.Success) { Remove-Item $dest -Force -ErrorAction SilentlyContinue; Write-Host '[ERROR] Missing checksum entry'; exit 2 } $h = (Get-FileHash -Path $dest -Algorithm SHA256).Hash.ToLowerInvariant(); if ($h -ne $m.Groups[1].Value.ToLowerInvariant()) { Remove-Item $dest -Force -ErrorAction SilentlyContinue; Write-Host '[ERROR] SHA256 mismatch'; exit 2 } Write-Host '[+] SHA256 verified.' } " ^
    "Write-Host ('[+] Download complete (' + (Get-Item $dest).Length + ' bytes).')"

if %ERRORLEVEL% neq 0 (
    echo.
    echo [ERROR] Failed to download installer package from GitHub.
    echo Please check your internet connection or download manually from:
    echo https://github.com/chronoarchon/LynTerminal/releases/latest
    echo.
    pause
    exit /b 1
)

:: 3. Launch the Installer
echo.
echo [*] Launching LynTerminal Setup Wizard...
start "" "%DEST_FILE%"

echo [+] Installation initialized successfully!
echo.
timeout /t 5 >nul
exit /b 0
