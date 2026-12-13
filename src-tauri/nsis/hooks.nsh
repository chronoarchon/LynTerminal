!include "LogicLib.nsh"

!macro NSIS_HOOK_PREINSTALL
  ; Gracefully terminate any running LynTerminal process so SQLite flushes & checkpoints WAL before backup/upgrade
  nsExec::Exec 'cmd.exe /C tasklist /FI "IMAGENAME eq lynterminal.exe" 2>NUL | find /I "lynterminal.exe" >NUL && taskkill /IM "lynterminal.exe" /T >NUL 2>&1'
  Pop $0
  Sleep 1200
  nsExec::Exec 'cmd.exe /C tasklist /FI "IMAGENAME eq lynterminal.exe" 2>NUL | find /I "lynterminal.exe" >NUL && taskkill /F /IM "lynterminal.exe" /T >NUL 2>&1'
  Pop $0
  Sleep 400

  ; Snapshot the current standard data directory, or the old custom directory
  ; when upgrading from <= 1.7.18, before the app data migration runs.
  StrCpy $R0 "$APPDATA\com.lynterminal.app"
  ${IfNot} ${FileExists} "$R0\lynterminal.db"
    StrCpy $R0 "$APPDATA\lynterminal"
  ${EndIf}
  ${If} ${FileExists} "$R0\lynterminal.db"
    CreateDirectory "$R0\backups"
    CopyFiles /SILENT "$R0\lynterminal.db" "$R0\backups\lynterminal_preinstall_latest.db"
    ${If} ${FileExists} "$R0\lynterminal.db-wal"
      CopyFiles /SILENT "$R0\lynterminal.db-wal" "$R0\backups\lynterminal_preinstall_latest.db-wal"
    ${EndIf}
    ${If} ${FileExists} "$R0\lynterminal.db-shm"
      CopyFiles /SILENT "$R0\lynterminal.db-shm" "$R0\backups\lynterminal_preinstall_latest.db-shm"
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Notify Windows Shell to refresh shortcut and Explorer icon caches after install or upgrade
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Remove legacy locations when the built-in purge checkbox is selected.
  ; Current database/backups now live in %APPDATA%\com.lynterminal.app, which
  ; the built-in Tauri checkbox removes directly.
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    RMDir /r "$APPDATA\lynterminal"
    ; Remove the legacy source too, otherwise the next launch can migrate it back.
    RMDir /r "$APPDATA\lyndesk"
  ${EndIf}

  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend
