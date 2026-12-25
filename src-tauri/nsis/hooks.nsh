!include "LogicLib.nsh"
!include "FileFunc.nsh"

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
    System::Call 'kernel32::GetTickCount() i .R1'
    StrCpy $R2 "$R0\backups\lynterminal_preinstall_$R1"
    StrCpy $R3 0

    ClearErrors
    CopyFiles /SILENT "$R0\lynterminal.db" "$R2.db"
    ${If} ${Errors}
      StrCpy $R3 1
    ${EndIf}

    ${If} $R3 = 0
      ${If} ${FileExists} "$R0\lynterminal.db-wal"
        ClearErrors
        CopyFiles /SILENT "$R0\lynterminal.db-wal" "$R2.db-wal"
        ${If} ${Errors}
          StrCpy $R3 1
        ${EndIf}
      ${EndIf}
    ${EndIf}

    ${If} $R3 = 0
      ${If} ${FileExists} "$R0\lynterminal.db-shm"
        ClearErrors
        CopyFiles /SILENT "$R0\lynterminal.db-shm" "$R2.db-shm"
        ${If} ${Errors}
          StrCpy $R3 1
        ${EndIf}
      ${EndIf}
    ${EndIf}

    ${If} $R3 <> 0
      Delete "$R2.db"
      Delete "$R2.db-wal"
      Delete "$R2.db-shm"
      DetailPrint "Warning: could not snapshot complete lynterminal database before upgrade"
    ${Else}
      ; Remove legacy fixed-name snapshot so no stale WAL/main pair remains
      Delete "$R0\backups\lynterminal_preinstall_latest.db"
      Delete "$R0\backups\lynterminal_preinstall_latest.db-wal"
      Delete "$R0\backups\lynterminal_preinstall_latest.db-shm"
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Notify Windows Shell to refresh shortcut and Explorer icon caches after install or upgrade
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Remove app data only when the user explicitly opts in (checkbox or /DELETEAPPDATA).
  ; Plain silent uninstall (/S) preserves shop databases and backups safely.
  ${If} $UpdateMode <> 1
    ${If} ${Silent}
      StrCpy $DeleteAppDataCheckboxState 0
      ${GetParameters} $R1
      ClearErrors
      ${GetOptions} $R1 "/DELETEAPPDATA" $R2
      ${IfNot} ${Errors}
        StrCpy $DeleteAppDataCheckboxState 1
      ${EndIf}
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
