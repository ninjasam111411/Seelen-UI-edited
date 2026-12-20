; set when this install moved New UI out of the old "Seelen UI" folder
Var NewUiMigrated

!macro NSIS_HOOK_PREINSTALL
  StrCpy $1 "taskkill.exe /F /T /IM slu-service.exe"
  DetailPrint 'Exec: $1'
  nsExec::Exec $1
  Pop $0

  StrCpy $1 "taskkill.exe /F /T /IM newui-service.exe"
  DetailPrint 'Exec: $1'
  nsExec::Exec $1
  Pop $0

  ; helper programs had other names before
  Delete "$INSTDIR\slu-service.exe"
  Delete "$INSTDIR\slu.exe"
  Delete "$INSTDIR\seelen-ui.exe"

  StrCpy $1 "taskkill.exe /F /T /IM seelen-ui.exe"
  DetailPrint 'Exec: $1'
  nsExec::Exec $1
  Pop $0

  StrCpy $1 "taskkill.exe /F /T /IM new-ui.exe"
  DetailPrint 'Exec: $1'
  nsExec::Exec $1
  Pop $0

  ; Moving from the old "Seelen UI" install: clean it up by hand (its uninstaller would also
  ; remove the NewUI Updater task, which may be the one running this installer right now).
  ; Settings live in the user's AppData and are kept.
  StrCpy $R9 ""
  ReadRegStr $R9 HKLM "Software\Seelen\Seelen UI" ""
  ${StrLoc} $0 "$R9" "Seelen UI" ">"
  ${If} $R9 != ""
  ${AndIf} $0 != ""
  ${AndIf} $R9 != $INSTDIR
    DetailPrint 'Moving from the old Seelen UI install in $R9'
    Delete "$SMPROGRAMS\Seelen\Seelen UI.lnk"
    RMDir "$SMPROGRAMS\Seelen"
    Delete "$DESKTOP\Seelen UI.lnk"
    SetShellVarContext current
    Delete "$SMPROGRAMS\Seelen\Seelen UI.lnk"
    RMDir "$SMPROGRAMS\Seelen"
    Delete "$DESKTOP\Seelen UI.lnk"
    SetShellVarContext all
    DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Seelen UI"
    DeleteRegKey HKLM "Software\Seelen\Seelen UI"
    DeleteRegKey /ifempty HKLM "Software\Seelen"
    ; files still in use (like a running copy of this installer) are left behind and are harmless
    RMDir /r /REBOOTOK "$R9"
    RMDir "$PROGRAMFILES64\Seelen"
    StrCpy $NewUiMigrated "1"
  ${EndIf}

  ; Clean static folder to remove assets from previous versions
  DetailPrint 'Cleaning static folder from previous installation...'
  RMDir /r "$INSTDIR\static"

  DetailPrint 'Cleaning webview2 runtime from previous installation...'
  RMDir /r "$INSTDIR\runtime"

  File /a "${__FILEDIR__}\..\..\sluhk.dll"
  File /a "${__FILEDIR__}\..\..\SHA256SUMS"
  File /a "${__FILEDIR__}\..\..\SHA256SUMS.sig"

  ; Include PDB file only for nightly builds
  ${StrLoc} $0 "${VERSION}" "nightly" ">"
  ${If} $0 != ""
    File /a "${__FILEDIR__}\..\..\seelen_ui.pdb"
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Install the service
  DetailPrint 'Exec: newui-service.exe install'
  nsExec::Exec '"$INSTDIR\newui-service.exe" install'
  Pop $0
  ; Lets New UI install later updates without the Windows permission prompt
  DetailPrint 'Registering the NewUI Updater task'
  nsExec::Exec 'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$INSTDIR\static\updater\register-task.ps1"'
  Pop $0
  ; After moving from the old install nothing else would open the app again, so start it
  ; (the service opens New UI for the signed-in user, not as administrator)
  ${If} $NewUiMigrated == "1"
    Exec '"$INSTDIR\newui-service.exe"'
  ${EndIf}
  ; Refresh file associations icons
  !insertmacro UPDATEFILEASSOC
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  nsExec::Exec 'schtasks.exe /Delete /F /TN "NewUI Updater"'
  Pop $0
  ; Gracefully stop the service
  DetailPrint 'Exec: newui-service.exe stop'
  nsExec::Exec '"$INSTDIR\newui-service.exe" stop'
  Pop $0
  ; Remove the service
  DetailPrint 'Exec: newui-service.exe uninstall'
  nsExec::Exec '"$INSTDIR\newui-service.exe" uninstall'
  Pop $0
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  Delete "$INSTDIR\sluhk.dll"
  Delete "$INSTDIR\SHA256SUMS"
  Delete "$INSTDIR\SHA256SUMS.sig"
  Delete "$INSTDIR\seelen_ui.pdb"
  Delete "$INSTDIR\new_ui.pdb"
  RMDir /r "$INSTDIR\update"

  ; Refresh file associations icons
  !insertmacro UPDATEFILEASSOC
!macroend