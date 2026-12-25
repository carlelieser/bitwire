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
