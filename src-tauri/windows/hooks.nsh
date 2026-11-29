; The app was called Cortex up to 0.10, and this installer knows an earlier
; install by the product's name: under the new name it would install a second
; app beside the old one, with no shortcut, while the old one stayed in the
; Start menu (tauri-apps/tauri#14175, #85).
;
; So an install under the old name is removed first, by its own uninstaller.
; That one keeps what the app saved in its folder (preferences, rules, the
; relay Claude Code calls), and takes the shortcuts and the "open at login"
; entry with it: both are put back for the new install.

!define OLD_NAME "Cortex"
!define OLD_UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${OLD_NAME}"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"

Var OldInstallDir
Var OldOnDesktop
Var OldAtLogin

!macro NSIS_HOOK_PREINSTALL
  StrCpy $OldInstallDir ""
  ReadRegStr $OldInstallDir SHCTX "${OLD_UNINSTKEY}" "InstallLocation"
  ; The location is stored between quotes.
  StrCpy $0 $OldInstallDir 1
  ${If} $0 == '"'
    StrCpy $OldInstallDir $OldInstallDir -1 1
  ${EndIf}
  ${If} $OldInstallDir != ""
    StrCpy $OldOnDesktop 0
    ${If} ${FileExists} "$DESKTOP\${OLD_NAME}.lnk"
      StrCpy $OldOnDesktop 1
    ${EndIf}
    ReadRegStr $OldAtLogin HKCU "${RUN_KEY}" "${OLD_NAME}"
    ${If} ${FileExists} "$OldInstallDir\uninstall.exe"
      ; `_?=` makes it run in place, so that this waits for it; it then cannot
      ; delete itself.
      ExecWait '"$OldInstallDir\uninstall.exe" /S _?=$OldInstallDir' $0
      ; One that did not finish keeps its uninstaller: the old app stays in
      ; the installed apps, removable, and the next update tries again.
      ${If} $0 = 0
        Delete "$OldInstallDir\uninstall.exe"
        ; Only if nothing was saved there: the app's own files live in this folder.
        RMDir "$OldInstallDir"
        DeleteRegKey SHCTX "${MANUKEY}\${OLD_NAME}"
      ${EndIf}
    ${Else}
      ; Nothing can remove it any more: its line in the installed apps would
      ; only mislead, and in this same folder it would uninstall the new app.
      DeleteRegKey SHCTX "${OLD_UNINSTKEY}"
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; An update creates no shortcut, and this one is the new name's first install.
  ${If} $OldInstallDir != ""
    CreateShortcut "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
    !insertmacro SetLnkAppUserModelId "$SMPROGRAMS\${PRODUCTNAME}.lnk"
    ${If} $OldOnDesktop = 1
      CreateShortcut "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
      !insertmacro SetLnkAppUserModelId "$DESKTOP\${PRODUCTNAME}.lnk"
    ${EndIf}
    ; The app keeps its entry under the old name and never brings back one that was removed.
    ${If} $OldAtLogin != ""
      WriteRegStr HKCU "${RUN_KEY}" "${OLD_NAME}" '"$INSTDIR\${MAINBINARYNAME}.exe" --autostart'
    ${EndIf}
  ${EndIf}
!macroend

; The uninstaller removes the "open at login" entry named after the product,
; and the app's is still under the old name.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "${RUN_KEY}" "${OLD_NAME}"
  ${EndIf}
!macroend
