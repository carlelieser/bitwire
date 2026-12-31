; Notification registration (ARCHITECTURE §13). The keys must match
; src/notify/registration.rs, which tests/notify/registration.rs checks.
!macro NSIS_HOOK_POSTINSTALL
  ; File associations (FEATURES F-1.3, #430). Per-user only: the .ext
  ; default value is left alone, so Bitwire appears in Open with
  ; without becoming the default for any of these types.
  WriteRegStr HKCU "Software\Classes\.torrent\Bitwire.torrent" ""
  WriteRegStr HKCU "Software\Classes\Bitwire.torrent" "Bitwire torrent file"
  WriteRegStr HKCU "Software\Classes\Bitwire.torrent\shell\open\command" "$\"$INSTDIR\bitwire-desktop.exe$\" $\"%1$\""
  WriteRegStr HKCU "Software\Classes\.txt\Bitwire.txt" ""
  WriteRegStr HKCU "Software\Classes\Bitwire.txt" "Bitwire link list"
  WriteRegStr HKCU "Software\Classes\Bitwire.txt\shell\open\command" "$\"$INSTDIR\bitwire-desktop.exe$\" $\"%1$\""
  WriteRegStr HKCU "Software\Classes\magnet" "URL:Magnet Protocol"
  WriteRegStr HKCU "Software\Classes\magnet" "URL Protocol" ""
  WriteRegStr HKCU "Software\Classes\magnet\shell\open\command" "$\"$INSTDIR\bitwire-desktop.exe$\" $\"%1$\""
!macroend
!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\io.github.carlelieser.bitwire.notifications"
  DeleteRegKey HKCU "Software\Classes\CLSID\{8675D4F4-422C-4FB9-A72A-A421E8C084B0}"
  DeleteRegKey HKCU "Software\Classes\.torrent\Bitwire.torrent"
  DeleteRegKey HKCU "Software\Classes\Bitwire.torrent"
  DeleteRegKey HKCU "Software\Classes\.txt\Bitwire.txt"
  DeleteRegKey HKCU "Software\Classes\Bitwire.txt"
  DeleteRegKey HKCU "Software\Classes\magnet"
  Delete "$LOCALAPPDATA\io.github.carlelieser.bitwire\notification.png"
  ; Login item (ARCHITECTURE §10.1); an update keeps it. Must match
  ; bw-integrate's RUN_KEY, which tests/it/login_item.rs checks.
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Bitwire"
  ${EndIf}
!macroend
