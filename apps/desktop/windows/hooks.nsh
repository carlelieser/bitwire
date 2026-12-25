; Notification registration (ARCHITECTURE §13). The keys must match
; src/notify/registration.rs, which tests/notify/registration.rs checks.
!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\io.github.carlelieser.bitwire.notifications"
  DeleteRegKey HKCU "Software\Classes\CLSID\{8675D4F4-422C-4FB9-A72A-A421E8C084B0}"
  Delete "$LOCALAPPDATA\io.github.carlelieser.bitwire\notification.png"
  ; Login item (ARCHITECTURE §10.1); an update keeps it. Must match
  ; bw-integrate's RUN_KEY, which tests/it/login_item.rs checks.
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Bitwire"
  ${EndIf}
!macroend
