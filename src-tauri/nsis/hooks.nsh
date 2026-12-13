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
  ${If} $UpdateMode <> 1
    ; Silent uninstall has no interactive checkbox page. Treat it as an explicit
    ; full uninstall; updates remain protected by the UpdateMode guard above.
    ${If} ${Silent}
      StrCpy $DeleteAppDataCheckboxState 1
    ${EndIf}
    ${If} $DeleteAppDataCheckboxState = 1
      ; Use the process APPDATA environment variable and cmd's recursive remove
      ; so cleanup is independent of NSIS shell-folder context and read-only bits.
      nsExec::Exec 'cmd.exe /C if exist "%APPDATA%\com.lynterminal.app" (attrib -R /S /D "%APPDATA%\com.lynterminal.app\*" 2>NUL & rmdir /S /Q "%APPDATA%\com.lynterminal.app")'
      Pop $0
      nsExec::Exec 'cmd.exe /C if exist "%LOCALAPPDATA%\com.lynterminal.app" (attrib -R /S /D "%LOCALAPPDATA%\com.lynterminal.app\*" 2>NUL & rmdir /S /Q "%LOCALAPPDATA%\com.lynterminal.app")'
      Pop $0
      ; Remove legacy roots so old data cannot migrate back on next launch.
      nsExec::Exec 'cmd.exe /C if exist "%APPDATA%\lynterminal" (attrib -R /S /D "%APPDATA%\lynterminal\*" 2>NUL & rmdir /S /Q "%APPDATA%\lynterminal")'
      Pop $0
      nsExec::Exec 'cmd.exe /C if exist "%APPDATA%\lyndesk" (attrib -R /S /D "%APPDATA%\lyndesk\*" 2>NUL & rmdir /S /Q "%APPDATA%\lyndesk")'
      Pop $0
    ${EndIf}
  ${EndIf}

  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend
