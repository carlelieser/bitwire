; Removes what the shell registers for its notifications at each start
; (ARCHITECTURE §13): the current user's AppUserModelID and activator class,
; and the icon beside the app's data. The keys must match
; src/notify/registration.rs, which tests/notify/registration.rs checks.
!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\io.github.carlelieser.bitwire.notifications"
  DeleteRegKey HKCU "Software\Classes\CLSID\{8675D4F4-422C-4FB9-A72A-A421E8C084B0}"
  Delete "$LOCALAPPDATA\io.github.carlelieser.bitwire\notification.png"
!macroend
