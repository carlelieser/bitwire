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
# A site's certificate that the authority that issued it withdrew. Retry stays in the pane's header.
# $host (host name) The link's host.
detail-certificate-withdrawn = The certificate of { $host } was withdrawn by the authority that issued it, so Bitwire won't connect to it. Try again later, or ask the site's owner.
# A site's certificate whose withdrawal the system couldn't check.
# $host (host name) The link's host.
detail-certificate-status-unknown = Bitwire couldn't check whether the certificate of { $host } is still valid, so it didn't connect. Check your connection, then try again.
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

## More detail pane strings.

detail-connections-empty = No open connections. Connections open while the download is active.
detail-connections-host = Host
detail-connections-still-to-fetch = Still to fetch
detail-connections-speed = Speed
detail-connections-status = Status
detail-connections-retries = Retries
detail-pane-label = Details
detail-tab-overview = Overview
detail-tab-connections = Connections
detail-tab-integrity = Integrity
detail-tab-log = Log
detail-tab-request = Request
detail-load-failed = Bitwire couldn't load the details: { $reason }
detail-resize-label = Resize details
detail-more-actions-label = More actions

detail-integrity-empty = No checksum to verify against. Add one to confirm the file is intact.
detail-integrity-algorithm = Algorithm
detail-integrity-expected = Expected
detail-integrity-origin = Origin
detail-integrity-status = Status
detail-integrity-add = Add checksum…
detail-integrity-weak = Weak
detail-integrity-weak-title = No longer resists deliberate tampering
detail-integrity-copy = Copy
# $algorithm (checksum algorithm) The algorithm whose checksum is copied.
detail-integrity-copy-label = Copy { $algorithm } checksum
detail-integrity-computed = Computed

detail-last-response = Last response
detail-last-response-status = Status
detail-last-response-answered-by = Answered by
detail-log-entries-label = Log entries
detail-jump-to-latest = Jump to latest
detail-levels-label = Levels shown
detail-copy-log = Copy log
detail-progress-label = Progress
# $name (job name) The job whose progress is shown.
detail-progress-label-for = { $name } progress
detail-update-link = Update link
detail-update-link-title = Update link
detail-new-link-label = New link
detail-update-link-keep = Bitwire keeps what it has downloaded if the file is the same.
detail-amount-of = { $completed } of { $total }
detail-speed-left = { $speed } · { $eta } left
detail-took = Took { $time } · { $average } average
detail-elapsed = Elapsed { $time }
detail-many-selected = { $count } selected
detail-many-label = Combined progress
detail-segment-status-done = Complete
detail-segment-status-active = In progress
detail-segment-status-missing = Not downloaded yet
detail-segment-status-failed = Failed verification
detail-segment-shown-when-size-known = Shown once the file size is known.
detail-request-retry = Retry
detail-request-load-failed = Bitwire couldn't read this download's saved options: { $reason }
detail-request-copy = Copy request
detail-request-edit = Edit…
detail-request-loading = Loading the request.
detail-request-link = Link
detail-request-method = Method
detail-request-user-agent = User agent
detail-request-referrer = Referrer
detail-request-headers = Headers
detail-request-cookies = Cookies
detail-request-connections = Connections
detail-request-speed-limit = Speed limit
detail-request-none = None
detail-request-default = Default
detail-request-own = Bitwire's own
detail-request-referrer-note = Only its site is shown.
detail-request-cut = (cut)
detail-request-repeats = { $count } times
# $count (number) How many headers were withheld.
detail-request-withheld-one = 1 header holds a value that is not shown
detail-request-withheld-many = { $count } headers hold values that are not shown
# $count (number) How many headers were omitted.
detail-request-omitted-one = 1 more header is not listed.
detail-request-omitted-many = { $count } more headers are not listed.

detail-log-loading = Loading the log.
detail-log-load-failed = Bitwire couldn't load the log: { $reason }
detail-log-no-events = No events yet.
detail-log-no-entries-at-levels = No entries at the levels shown.

detail-copy-failed = Couldn't copy the { $what }: { $reason }
detail-copied = Copied { $what }

detail-segment-summary = { $done } of { $total } blocks complete
detail-segment-summary-active = { $count } in progress
detail-segment-summary-failed = { $count } failed

detail-log-pause-all = Paused with all downloads
detail-log-pause-queue = Paused with its queue
detail-log-pause-disk-full = Paused because the disk is full
detail-log-pause-adapter = Paused because a plugin is off
detail-log-pause-input = Paused until you answer
detail-log-paused = Paused
detail-log-new-entries = { $count } new entries. Latest, { $text }
detail-log-storage-no-space = the disk is full
detail-log-storage-permission = Bitwire can't write to this folder
detail-log-storage-not-found = the folder is gone
detail-log-storage-exists = a file of that name is in the way
detail-log-unknown-event = An event this version doesn't know
detail-log-earlier-removed = Earlier entries were removed.
detail-log-skipped-entries = { $count ->
    [one] 1 entry here wasn't kept, because the log holds only its newest entries.
   *[other] { $count } entries here weren't kept, because the log holds only its newest entries.
}
detail-log-failed-detail = Failed: { $detail }
detail-log-failed-internal = Failed: a problem in Bitwire
detail-log-failed-internal-detail = Failed: a problem in Bitwire ({ $message })
detail-log-failed = Failed
detail-log-failed-reason = Failed: { $reason }
detail-log-failed-write = Failed: couldn't write { $file }
detail-log-failed-file-fallback = the file
detail-log-failed-write-reason = { $written }: { $reason }
detail-log-connection-failed-one = A connection failed: { $message }. Retrying it.
detail-log-connection-failed-many = Connections failed { $count } times from { $from } to { $to }: { $message }. Retrying.
detail-log-size-unknown = size unknown
detail-log-added = Added
detail-log-started = Started
detail-log-offline = Waiting for the network.
detail-log-resumed = Resumed
detail-log-verifying = Verifying
detail-log-completed = Completed
detail-log-stopped = Bitwire quit. Queued again at the next start.
detail-log-interrupted = Bitwire stopped while this was running. Queued again.
detail-log-retried = Retried
detail-log-link-updated = Link updated
detail-log-redirected = Redirected to { $to }
detail-log-downloading = Downloading { $size }, not resumable
detail-log-downloading-resumable = Downloading { $size }, resumable
detail-log-retrying = { $message }. Retrying at { $at }.
detail-log-host-busy = The server asked to wait until { $at }.
detail-log-verified = Matches its { $algorithms } checksum
detail-log-checksum-mismatch = Doesn't match its { $algorithm } checksum. Downloading again.
detail-log-level-info = Info
detail-log-level-warning = Warning
detail-log-level-error = Error

detail-checksum-unsupported = Unsupported algorithm
detail-checksum-mismatch = Mismatch
detail-checksum-ignored = Ignored
detail-checksum-verified = Verified
detail-checksum-verified-just-now = Verified just now
detail-checksum-verified-at = Verified { $when }
detail-checksum-not-yet-verified = Not yet verified
detail-checksum-verifying = Verifying
detail-checksum-verifying-percent = Verifying { $percent }%
detail-checksum-bytes = Bytes { $start }–{ $end }
detail-checksum-ignored-reason = The server's digest of these bytes failed the same bytes twice, so it is no longer checked.
detail-checksum-overreaching-reason = The server sent this digest for more bytes than were asked for, so it is no longer checked.
detail-checksum-origin-user = You
detail-checksum-origin-header = Server header
detail-checksum-origin-metalink = Metalink
detail-checksum-origin-sidecar = Sidecar file
detail-checksum-origin-plugin = Plugin
detail-checksum-server-note = A checksum from the server, or from a file it publishes next to the download, shows the file arrived as that server sent it. It does not show who made the file; only a checksum from the publisher, entered as yours, does.

detail-problem-paused-adapter = Paused because its downloader is turned off.
detail-problem-paused-input = The download needs more information.
detail-problem-sign-in-saved = The sign-in is saved, but the download wasn't restarted.
detail-problem-not-sent = Another site asked for a sign-in. This download's credentials only go to its own site.
detail-problem-link-expired = The link no longer works.
detail-problem-checksum-mismatch = The file doesn't match its checksum.
detail-problem-remote-changed = The file changed on the server.
detail-problem-internal = This download failed because of a problem in Bitwire, not in its source. Retry it; if it fails again, remove it and add it again. Please report the problem, with the file from Settings → Advanced → Export diagnostics.
detail-problem-file-exists = A file in the folder already has this name, so the download stopped. Move that file or rename this download with Edit…, then retry.
detail-problem-conflict-skip = A file in the folder already has this name, so the download was skipped. Move that file or rename this download with Edit…, then retry.
detail-problem-folder-in-the-way = A folder in the download's folder has this name, and a download never replaces a folder. Move the folder or rename this download with Edit…, then retry.
detail-problem-credentials-unavailable = Bitwire couldn't reach the system keychain. Unlock it, then retry.
detail-problem-credentials-unreadable = This download's saved cookies and headers can't be read.
detail-problem-proxy-sign-in = The proxy needs a sign-in.
detail-problem-sign-in-rejected = The server refused the sign-in.
detail-problem-sign-in-needed = The server needs a sign-in.
detail-problem-sign-in-unanswerable = The server asked for a sign-in that Bitwire can't answer.
detail-problem-connection-failed = The connection to the server failed.
detail-problem-server-error = The server answered with an error.
detail-problem-tls = Bitwire couldn't make a secure connection to the server.
detail-problem-storage = Bitwire couldn't write the file.
detail-problem-failed = The download failed.
detail-problem-disk-full = The disk ran out of space.
detail-problem-volume-full = { $volume } ran out of space.
detail-problem-volume-needs = { $volume } is full. Needs { $needed } more.
detail-problem-retry = Retry
detail-problem-update-link = Update link…
detail-problem-sign-in = Sign in…
detail-problem-redownload = Re-download
detail-problem-resume = Resume
detail-problem-file-replaced = Another download replaced this file. Open and Reveal are off for this one, and removing it with its file leaves the new file alone.
detail-problem-replaces = Replaces an existing file with the same name.
detail-connection-status-connecting = Connecting
detail-connection-status-downloading = Downloading
detail-connection-status-stalled = Stalled
detail-connection-status-retrying = Retrying
detail-connection-racing = Racing a slow connection
detail-resumable-yes = Yes
detail-resumable-no = No
detail-connection-noun-one = connection
detail-connection-noun-many = connections
# $counted (count) The connection count, as worded. $limit (number) How many connections this host allows.
detail-connection-limit = { $counted } · this host allows { $limit }
