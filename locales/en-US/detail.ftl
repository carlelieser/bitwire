## A failed download's problem in the detail pane (FEATURES §5 "Detail pane").

# $name (file name) The download's name, the first of the numbered names.
# $kind (torrent or other) A torrent's leaves out renaming, which is not built for it yet.
detail-names-exhausted = { $kind ->
    [torrent] Every numbered name up to { $name } (9999) is taken in this folder. Move or remove some of those files, then retry.
   *[other] Every numbered name up to { $name } (9999) is taken in this folder. Move or remove some of those files, or rename this download with Edit…, then retry.
}
