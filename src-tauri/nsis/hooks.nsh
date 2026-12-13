!include "LogicLib.nsh"

!macro NSIS_HOOK_PREINSTALL
  ; Gracefully terminate any running LynTerminal process so SQLite flushes & checkpoints WAL before backup/upgrade
  nsExec::Exec 'cmd.exe /C tasklist /FI "IMAGENAME eq lynterminal.exe" 2>NUL | find /I "lynterminal.exe" >NUL && taskkill /IM "lynterminal.exe" /T >NUL 2>&1'
  Pop $0
  Sleep 1200
  nsExec::Exec 'cmd.exe /C tasklist /FI "IMAGENAME eq lynterminal.exe" 2>NUL | find /I "lynterminal.exe" >NUL && taskkill /F /IM "lynterminal.exe" /T >NUL 2>&1'
  Pop $0
  Sleep 400

  ; Snapshot live SQLite database (+ WAL/SHM) into %APPDATA%\lynterminal\backups\ before upgrade overwrites binaries
  ${If} ${FileExists} "$APPDATA\lynterminal\lynterminal.db"
    CreateDirectory "$APPDATA\lynterminal\backups"
    ClearErrors
    nsExec::Exec "powershell.exe -NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass -Command $\"$$dir = Join-Path $$env:APPDATA 'lynterminal'; $$db = Join-Path $$dir 'lynterminal.db'; $$bkDir = Join-Path $$dir 'backups'; New-Item -ItemType Directory -Force -Path $$bkDir | Out-Null; $$ts = Get-Date -Format 'yyyyMMdd_HHmmss'; $$dst = Join-Path $$bkDir ('lynterminal_preinstall_' + $$ts + '.db'); if (Test-Path -LiteralPath $$db) { Copy-Item -LiteralPath $$db -Destination $$dst -Force }; if (Test-Path -LiteralPath ($$db + '-wal')) { Copy-Item -LiteralPath ($$db + '-wal') -Destination ($$dst + '-wal') -Force }; if (Test-Path -LiteralPath ($$db + '-shm')) { Copy-Item -LiteralPath ($$db + '-shm') -Destination ($$dst + '-shm') -Force }$\""
    Pop $0
    ${If} $0 != "0"
      CopyFiles /SILENT "$APPDATA\lynterminal\lynterminal.db" "$APPDATA\lynterminal\backups\lynterminal_preinstall_latest.db"
      ${If} ${FileExists} "$APPDATA\lynterminal\lynterminal.db-wal"
        CopyFiles /SILENT "$APPDATA\lynterminal\lynterminal.db-wal" "$APPDATA\lynterminal\backups\lynterminal_preinstall_latest.db-wal"
      ${EndIf}
      ${If} ${FileExists} "$APPDATA\lynterminal\lynterminal.db-shm"
        CopyFiles /SILENT "$APPDATA\lynterminal\lynterminal.db-shm" "$APPDATA\lynterminal\backups\lynterminal_preinstall_latest.db-shm"
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Notify Windows Shell to refresh shortcut and Explorer icon caches after install or upgrade
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Tauri's built-in "Delete the application data" checkbox only removes folders
  ; named after the bundle identifier. LynTerminal's SQLite database and backups
  ; live in %APPDATA%\lynterminal, so include them in the same explicit purge.
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    RMDir /r "$APPDATA\lynterminal"
    ; Remove the legacy source too, otherwise the next launch can migrate it back.
    RMDir /r "$APPDATA\lyndesk"
  ${EndIf}

  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend
