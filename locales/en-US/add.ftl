## The Add dialog (FEATURES §5 "Add dialog", "Messages").

# The line beside the disabled Download button, by why there is nothing to add.
add-nothing-to-add-skipped = Nothing to add: these links are already in downloads.
add-nothing-to-add-unchecked = Select a link to download.
add-nothing-to-add-empty = Paste or type a link to download.
add-nothing-to-add-unavailable = None of these links can be downloaded yet.

## The add dialog's Folder field (FEATURES §5 "Add dialog", P-36).

# $torrent (name) The torrent job whose folder holds the chosen one.
add-folder-inside-torrent = This folder is inside the folder of { $torrent }, which holds that download's files. Choose another folder.
# The same refusal when the torrent's job can't be read.
add-folder-inside-another = This folder is inside the folder of another download, which holds that download's files. Choose another folder.
# A folder whose name, or a name above it, is not valid text (P-146).
add-folder-not-unicode = This folder's name, or the name of a folder above it, has characters Bitwire can't read. Choose another folder, or rename it.
# An add with no folder while the system's download folder's name is not valid text (P-146).
add-system-folder-not-unicode = Your system's download folder has characters in its name that Bitwire can't read. Choose a folder for this download, or set one in Settings → General.

## An add whose connection closed before the engine answered (P-122).

# $name (file name) The one download's name.
add-unknown-outcome-named = Bitwire lost its connection to the engine before hearing back, so { $name } may or may not have been added. Check the list once it reconnects, before adding them again.
# $count (number) How many downloads were being added.
add-unknown-outcome = { $count ->
    [one] Bitwire lost its connection to the engine before hearing back, so { $count } download may or may not have been added. Check the list once it reconnects, before adding them again.
   *[other] Bitwire lost its connection to the engine before hearing back, so { $count } downloads may or may not have been added. Check the list once it reconnects, before adding them again.
}

## The second line of a row whose probe was told to sign in (FEATURES §5 "Add dialog", "Messages").

# The server's answer to the probe.
add-probe-sign-in-answer = 401 Unauthorized

## The second line of a row whose probe met a certificate that was withdrawn, or whose status the system couldn't check (FEATURES §5 "Add dialog", "Messages").

add-probe-certificate-withdrawn = Certificate withdrawn
add-probe-certificate-status-unknown = Certificate status unknown

## Files a start of the app was given that aren't on one of this computer's own drives: on a network share, or a drive Windows can't tell (FEATURES F-1.3, P-116, P-132).

# An info toast, one for each such file.
# $name (file name) The file's own name, never its server, share or folder.
add-file-not-on-this-computer = { $name } isn't on one of this computer's own drives, so Bitwire didn't open it. Copy it to one, then open it.

# Takes the place of the file's name above when it doesn't decode cleanly (P-159).
add-file-passed-to-bitwire = A file passed to Bitwire

## The second line of a row whose link is a file that isn't on one of this computer's own drives (FEATURES §5 "Add dialog", "Messages", P-132).

add-probe-not-on-own-drives = Bitwire only opens files on this computer's own drives. Copy it to one, then add it.

## Files a start, a second start or a drop on the Dock icon gave Bitwire whose path isn't valid text, which it didn't open (P-151).

# An info toast, one for each start or drop, naming no file.
# $count (number) How many of its files Bitwire didn't open.
add-files-not-unicode = { $count ->
    [one] A file passed to Bitwire has characters Bitwire can't read in its name, or in a folder above it, so Bitwire didn't open it. Rename it, then open it again.
   *[other] { $count } files passed to Bitwire have characters Bitwire can't read in their names, or in folders above them, so Bitwire didn't open them. Rename them, then open them again.
}

## A list of links given to Bitwire that has no link in it, by a start or a drop on the Dock icon: no add dialog opens (FEATURES F-1.3, P-116).

# An info toast, one for each such file.
# $name (file name) The file's own name, never its folder.
add-list-has-no-links = { $name } has no links to add.

## A list of links given to Bitwire whose every link names a file that isn't on one of this computer's own drives: no add dialog opens (FEATURES F-1.3, P-149).

# An info toast, one for each such file.
# $name (file name) The file's own name, never its folder.
add-list-all-elsewhere = None of the links in { $name } can be added: they name files that aren't on one of this computer's own drives.

## The add dialog's alert when the disk under Bitwire's own data is full: the dialog stays open, its input kept, with Retry.

# $reason (the volume's, as the engine says it) Without its closing period.
add-data-folder-full = Bitwire couldn't add the downloads: { $reason }. Free some space, then try again.

## More Add dialog strings.

add-title = Add downloads
add-cancel = Cancel
add-retry = Retry
add-change-folder = Change folder
add-show-lines = Show lines
add-show-next = Show next
add-download = Download
add-download-paused = Add paused
add-links-label = Links
add-links-placeholder = One link per line
add-queue-label = Queue
add-duplicate-check-refused = Bitwire couldn't check these links against your downloads, so one you already have may be added again.
add-advanced = Advanced
add-drop-hint = Drop links to add them

# A line the person dropped that is not a valid URL.
add-line-invalid-one = 1 line isn't a valid URL and was skipped.
add-line-invalid-many = { $count ->
    [one] { $count } line isn't a valid URL and was skipped.
   *[other] { $count } lines aren't valid URLs and were skipped.
}

# A row that needs a change before Download.
add-row-needs-change-one = 1 row needs a change before Download.
add-row-needs-change-many = { $count ->
    [one] { $count } row needs a change before Download.
   *[other] { $count } rows need a change before Download.
}

# $reason (the shell's reason) Without its closing period: the message ends the sentence.
add-folder-picker-failed = Bitwire couldn't open the folder picker: { $reason }
add-dialog-open-failed = Bitwire couldn't open the add dialog: { $reason }
add-undo-failed = Bitwire couldn't undo adding { $name }: { $reason }
add-added = Added { $name }
add-undo = Undo

# A link that is too long.
add-link-too-long = Links may be at most 64 KiB.

# A path that is too long.
add-path-too-long = Path too long
add-path-too-long-reason = The folder and name together are too long. Choose a shorter folder or name.

# Torrents in a build without them.
add-not-available = Not available
add-torrents-unavailable = Torrents aren't available in this build yet.
add-folder-not-full = Enter a full folder path.
add-folder-label = Folder
add-choose = Choose…
add-list-label = Downloads to add

## Add notices.

# A download that was added but not read.
add-unread-one = Added 1 download.
add-unread-many = { $count ->
    [one] Added { $count } download.
   *[other] Added { $count } downloads.
}

# A row that was not added.
add-not-added-one = { $names } was not added.
add-not-added-many = { $names } were not added.
add-not-added-file-exists = Skipped { $names }: a file has this name.

# $listed (names, separated by commas) The names, with any remainder as a count.
add-options-not-applied = Options not applied to { $listed }: already in downloads.
# $count (number) How many names were left out of the list.
add-more = and { $count } more

# A file dropped that is not a list of links.
add-unreadable-one = Bitwire can't add { $name }. Drop links, or a text file of links.
add-unreadable-many = Bitwire can't add { $count } files. Drop links, or a text file of links.

# A download that is busy.
add-busy-connections-in-use = Connections in use
add-busy-host = Other downloads use Bitwire's connections to this server; details come when it starts
add-busy-global = Other downloads use all of Bitwire's connections; details come when it starts
add-busy-wait = Server asked to wait
# $until (time) When the server will take the download.
add-busy-wait-until = Until { $until }; the download starts then

## Folder source wording.

# $queue (queue name) The queue the folder came from.
add-folder-from-queue = From queue { $queue }
add-folder-default = Default folder
# $category (category name) The category the folder came from.
add-folder-from-category = From the { $category } category
add-folder-from-each-category = From each file's category
add-folder-each-category = Each file's category folder

## Name clash wording.

# $name (file name) The name the row would save as.
add-clash-save-as = Will save as { $name }
# $name (file name) The name the row would replace.
add-clash-replace = Will replace { $name }; the old file goes to the Trash
add-clash-left-out = Won't be added: a file has this name
add-clash-will-fail = Will stop at once: a file has this name
add-clash-folder-in-the-way = Can't replace: a folder has this name

## Plugin wording.

# $plugin (plugin name) The plugin whose options are shown.
# $name (file name) The entry's name.
add-plugin-options-for = { $plugin } options for { $name }
# $plugin (plugin name) The plugin whose options are shown.
# $count (number) How many rows the options apply to.
add-plugin-options-for-shared = { $plugin } options for { $count ->
    [one] { $count } row
   *[other] { $count } rows
}
add-split-note = These rows are more than one add takes, so they are added in several batches, and this step runs once for each, with these options.
# $count (number) How many rows the options apply to.
add-applies-to = Applies to { $count ->
    [one] { $count } row
   *[other] { $count } rows
}
add-applies-to-replace = Applies to { $count ->
    [one] { $count } row
   *[other] { $count } rows
} that replace a download
add-applies-to-add = Applies to { $count ->
    [one] { $count } row
   *[other] { $count } rows
} added again

## The space check.

# $volume (volume label) The volume that is short. $total (size) How much was asked for. $free (size) How much is free.
add-shortage = Not enough space on { $volume }. Needs { $total }, { $free } free.
add-shortage-unknown-sizes = Some sizes are unknown.

## The file type label.

add-row-choice-skip = Skip
add-row-choice-add-again = Add again
add-row-choice-replace = Replace
add-row-add = Add { $name }
add-row-checksum-not-recognized = Checksum not recognized
# $state (state name) The state the download is in, lowercased.
add-row-already-in-downloads = Already in downloads ({ $state })
add-row-what-to-do = What to do with { $name }
add-row-overwrite-on = Overwrite is on: an existing { $name } is replaced.
add-row-options-not-applied-skipped = Its options won't be applied while it is skipped.
add-row-retry = Retry
add-row-too-large = Too large
add-row-category-refused = Category refused
add-row-see-category = See Category
add-row-checking = Checking…
add-row-options-refused = Options refused
add-row-see-advanced = See Advanced
add-row-options-not-valid = Options not valid
add-row-size-unknown = Size unknown
add-row-sign-in-required = Sign-in required
add-row-failed = Failed
add-row-sign-in = Sign in

add-type-pdf = PDF document
add-type-zip = ZIP archive
add-type-disk-image = Disk image
add-type-file = File
add-type-video = video
add-type-audio = audio
add-type-image = image
add-type-text = text
add-name-label = Name
add-overwrite-label = Overwrite
add-overwrite-type-name = Type the name of the file to replace.
# $name (file name) The typed name. $folder (path) The folder it is saved to.
add-overwrite-exists = If { $name } exists in { $folder }, it goes to the Trash when the download is complete.
add-folder-fallback = the folder it is saved to
add-use-published-checksum = Use published checksum
# $name (file name) The entry's name.
add-detail-label = Name, category, and checksum of { $name }
# $name (file name) The entry's name.
add-detail-label-plugins = Name, category, checksum, and plugin options of { $name }

## Probe failure phrases.

add-probe-unresolved-host = Couldn't resolve host
add-probe-untrusted-certificate = Certificate not trusted

add-probe-status-400 = Bad Request
add-probe-status-401 = Unauthorized
add-probe-status-402 = Payment Required
add-probe-status-403 = Forbidden
add-probe-status-404 = Not Found
add-probe-status-405 = Method Not Allowed
add-probe-status-406 = Not Acceptable
add-probe-status-407 = Proxy Authentication Required
add-probe-status-408 = Request Timeout
add-probe-status-409 = Conflict
add-probe-status-410 = Gone
add-probe-status-411 = Length Required
add-probe-status-412 = Precondition Failed
add-probe-status-413 = Content Too Large
add-probe-status-414 = URI Too Long
add-probe-status-415 = Unsupported Media Type
add-probe-status-416 = Range Not Satisfiable
add-probe-status-417 = Expectation Failed
add-probe-status-421 = Misdirected Request
add-probe-status-422 = Unprocessable Content
add-probe-status-426 = Upgrade Required
add-probe-status-428 = Precondition Required
add-probe-status-429 = Too Many Requests
add-probe-status-431 = Request Header Fields Too Large
add-probe-status-451 = Unavailable For Legal Reasons
add-probe-status-500 = Internal Server Error
add-probe-status-501 = Not Implemented
add-probe-status-502 = Bad Gateway
add-probe-status-503 = Service Unavailable
add-probe-status-504 = Gateway Timeout
add-probe-status-505 = HTTP Version Not Supported
add-probe-status-511 = Network Authentication Required

## Add failure wording.

add-overwrite-needs-name = Overwrite needs the name of the file to replace. Type it in the row's Name field, or turn Overwrite off.
add-credentials-unavailable = Bitwire couldn't reach the system keychain to keep the cookies and headers. Unlock it, then try again.
add-credentials-unreadable = Bitwire can't keep new cookies and headers: the system keychain holds their key in a form it can't read.
