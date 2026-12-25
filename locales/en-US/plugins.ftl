## Settings → Plugins' Install from file… and a plugin's folder field: the picker gave a path whose name, or a name above it, is not valid text (P-146, P-151).

# An info toast, one for each pick, naming no file.
# $count (number) How many files of the pick weren't added.
plugins-package-not-unicode = { $count ->
    [one] A file you chose has characters Bitwire can't read in its name, or in a folder above it, so it wasn't added. Rename it, then add it again.
   *[other] { $count } files you chose have characters Bitwire can't read in their names, or in folders above them, so they weren't added. Rename them, then add them again.
}
# Under a plugin's folder field.
plugins-folder-not-unicode = This folder's name, or the name of a folder above it, has characters Bitwire can't read. Choose another folder, or rename it.

## The plugin page in Settings.

# The Uninstall confirmation's button while the engine is asked.
plugins-uninstalling = Uninstalling…
