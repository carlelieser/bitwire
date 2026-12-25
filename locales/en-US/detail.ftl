## A failed download's problem in the detail pane (FEATURES §5 "Detail pane").

# $name (file name) The download's name, the first of the numbered names.
# $kind (torrent or other) A torrent's leaves out renaming, which is not built for it yet.
detail-names-exhausted = { $kind ->
    [torrent] Every numbered name up to { $name } (9999) is taken in this folder. Move or remove some of those files, then retry.
   *[other] Every numbered name up to { $name } (9999) is taken in this folder. Move or remove some of those files, or rename this download with Edit…, then retry.
}
# A file, or a link, at the name of a torrent's own folder.
detail-file-in-the-way = A file in the download's folder has this torrent's folder name, and a download never replaces a file it didn't place. Move or rename that file, then retry.
