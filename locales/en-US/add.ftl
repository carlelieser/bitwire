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

## An add whose connection closed before the engine answered (P-122).

# $name (file name) The one download's name.
add-unknown-outcome-named = Bitwire lost its connection to the engine before hearing back, so { $name } may or may not have been added. Check the list once it reconnects, before adding them again.
# $count (number) How many downloads were being added.
add-unknown-outcome = { $count ->
    [one] Bitwire lost its connection to the engine before hearing back, so { $count } download may or may not have been added. Check the list once it reconnects, before adding them again.
   *[other] Bitwire lost its connection to the engine before hearing back, so { $count } downloads may or may not have been added. Check the list once it reconnects, before adding them again.
}
