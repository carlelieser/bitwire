## A failed download's problem in the detail pane (FEATURES §5 "Detail pane").

# $name (file name) The download's name, the first of the numbered names.
# $kind (torrent or other) A torrent's leaves out renaming, which is not built for it yet.
detail-names-exhausted = { $kind ->
    [torrent] Every numbered name up to { $name } (9999) is taken in this folder. Move or remove some of those files, then retry.
   *[other] Every numbered name up to { $name } (9999) is taken in this folder. Move or remove some of those files, or rename this download with Edit…, then retry.
}
# A file, or a link, at the name of a torrent's own folder.
detail-file-in-the-way = A file in the download's folder has this torrent's folder name, and a download never replaces a file it didn't place. Move or rename that file, then retry.
# Manual proxy mode with no host or port, so nothing that would use the proxy connects (P-130).
detail-proxy-not-set = The manual proxy has no host or port, so Bitwire won't connect. Set both in Settings → Proxies.
# The same, when the managed policy turned manual mode on.
detail-proxy-not-set-by-policy = Your organization's settings turned on a manual proxy with no host or port, so Bitwire won't connect. Set both in Settings → Proxies, or ask whoever manages this computer.
# Added after a 403 on an http link while the proxy mode is manual (P-107, #418).
detail-proxy-may-refuse = Your proxy may be the one refusing.
# The alert's action: opens Settings at Proxies.
detail-open-proxy-settings = Open proxy settings
# A download paused because the disk under Bitwire's own data is full; its action is Resume.
# $volume (volume label) The data folder's volume.
detail-data-folder-full = { $volume }, where Bitwire keeps its data, is full. Free some space on it.
# The same, when the engine couldn't read the volume.
detail-data-folder-full-unknown = The disk where Bitwire keeps its data is full. Free some space on it.

## The detail pane's action bar and the Overview's details list (FEATURES §5 "Detail pane").

# The action bar's accessible name.
detail-actions = Actions
# The button that holds the actions that do not fit the bar, and its menu's name.
detail-more = More
detail-more-actions = More actions
detail-url = URL
detail-queue = Queue
detail-category = Category
detail-added = Added
detail-completed = Completed
detail-type = Type
detail-resumable = Resumable
detail-folder = Folder
# The Folder row's button: shows the file in the file manager.
detail-reveal = Reveal
# Describes the Folder row's Reveal while it is off: the file isn't finished, or the job has no folder yet (P-113, P-137).
detail-reveal-off = Available once the download has finished.
# The URL row's button: copies the link.
detail-copy = Copy
