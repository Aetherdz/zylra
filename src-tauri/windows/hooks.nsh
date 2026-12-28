; NSIS installer hooks for Zylra.
; Configured via bundle.windows.nsis.installerHooks in tauri.conf.json.
; PATH is edited by `zylra-cli.exe __path add|remove` (Rust/Registry) rather
; than NSIS string commands, which can truncate long PATH values.
; `nsExec::ExecToLog` is a built-in NSIS plugin (no header to include), and
; `${If}`/`${FileExists}` come from LogicLib, pulled in by MUI2.nsh which
; installer.nsi includes before this file.

!macro NSIS_HOOK_POSTINSTALL
  ${If} ${FileExists} "$INSTDIR\zylra-cli.exe"
    ; Short name alongside the CLI binary. CopyFiles only copies into a
    ; directory (a missing destination is created as a directory), so stage
    ; a copy in a scratch folder and rename it to zy.exe, replacing any copy
    ; from an earlier install (Rename fails if the destination exists).
    CreateDirectory "$INSTDIR\.zy-copy"
    Delete "$INSTDIR\.zy-copy\zylra-cli.exe"
    CopyFiles /SILENT "$INSTDIR\zylra-cli.exe" "$INSTDIR\.zy-copy"
    Delete "$INSTDIR\zy.exe"
    Rename "$INSTDIR\.zy-copy\zylra-cli.exe" "$INSTDIR\zy.exe"
    Delete "$INSTDIR\.zy-copy\zylra-cli.exe"
    Rmdir "$INSTDIR\.zy-copy"
    ; Add $INSTDIR to HKCU\Environment\Path (preserves REG_EXPAND_SZ).
    nsExec::ExecToLog '"$INSTDIR\zylra-cli.exe" __path add'
    Pop $0
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${If} ${FileExists} "$INSTDIR\zylra-cli.exe"
    nsExec::ExecToLog '"$INSTDIR\zylra-cli.exe" __path remove'
    Pop $0
  ${EndIf}
  Delete "$INSTDIR\zy.exe"
!macroend
