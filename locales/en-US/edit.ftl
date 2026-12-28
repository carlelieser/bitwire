## The edit sheet's Folder field (FEATURES §5 "Job editor").

# The folder picker gave a folder whose name, or a name above it, is not valid text (P-146).
edit-folder-not-unicode = This folder's name, or the name of a folder above it, has characters Bitwire can't read. Choose another folder, or rename it.

## The edit sheet's alert at its top when the disk under Bitwire's own data is full.

# $reason (the volume's, as the engine says it) Without its closing period.
edit-data-folder-full = Couldn't save the changes: { $reason }. Free some space, then try again.

edit-title-one = Edit download
# $count (number) How many downloads are being edited.
edit-title-many = Edit { $count ->
    [one] { $count } download
   *[other] { $count } downloads
}
edit-finished = This download finished; only its category can change.
edit-removed-one = This download was removed, so there is nothing to save.
# $removed (number) How many downloads were removed.
edit-removed-many = { $removed } of these downloads were removed. Close this sheet and edit the rest again.
edit-cancel = Cancel
edit-save = Save
edit-saving = Saving…
edit-moving = Moving…
edit-name-label = Name
edit-folder-label = Folder
edit-queue-label = Queue
edit-mixed = Mixed
edit-advanced = Advanced
edit-choose = Choose…
# $reason (the shell's reason) Without its closing period: the message ends the sentence.
edit-folder-picker-failed = Bitwire couldn't open the folder picker: { $reason }
edit-advanced-load-failed = Bitwire couldn't read this download's saved options: { $reason }
edit-running-options = A running download keeps the options it started with; pause and resume it to use the new ones.
edit-no-limit = no limit
edit-name-required = Enter a name.
edit-folder-not-full = Enter a full folder path.
edit-clause-file-exists = a file named { $name } already exists in this folder
edit-clause-permission = Bitwire can't write to this folder
edit-save-failed = Couldn't save the changes: { $reason }
edit-move-failed = Couldn't move the file: { $reason }
# $volume (volume label) The volume that is short. $free (size) How much is free. $needed (size) How much was asked for.
edit-space-warning-one = { $volume } has { $free } free; this download needs { $needed }.
edit-space-warning-many = { $volume } has { $free } free; these downloads need { $needed }.
