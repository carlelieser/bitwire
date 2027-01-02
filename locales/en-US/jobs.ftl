## The job list (FEATURES §5 "Job list").

# What follows "Failed · " in the State column: manual proxy mode with no host or port (P-130).
jobs-failed-proxy-not-set = proxy not set
# The same, for a site's certificate that the authority that issued it withdrew.
jobs-failed-certificate-withdrawn = certificate withdrawn
# The same, for a site's certificate whose withdrawal the system couldn't check.
jobs-failed-certificate-status-unknown = certificate status unknown

## A job action whose connection closed before the engine answered (P-122).
## One message per action: -named for the one download it was for, by name;
## the other for $count (number) downloads. $name (file name) The download's name.

jobs-unknown-paused-named = Bitwire lost its connection to the engine before hearing back, so { $name } may or may not have been paused. Check it once Bitwire reconnects.
jobs-unknown-paused = { $count ->
    [one] Bitwire lost its connection to the engine before hearing back, so { $count } download may or may not have been paused. Check it once Bitwire reconnects.
   *[other] Bitwire lost its connection to the engine before hearing back, so { $count } downloads may or may not have been paused. Check it once Bitwire reconnects.
}
jobs-unknown-resumed-named = Bitwire lost its connection to the engine before hearing back, so { $name } may or may not have been resumed. Check it once Bitwire reconnects.
jobs-unknown-resumed = { $count ->
    [one] Bitwire lost its connection to the engine before hearing back, so { $count } download may or may not have been resumed. Check it once Bitwire reconnects.
   *[other] Bitwire lost its connection to the engine before hearing back, so { $count } downloads may or may not have been resumed. Check it once Bitwire reconnects.
}
jobs-unknown-removed-named = Bitwire lost its connection to the engine before hearing back, so { $name } may or may not have been removed. Check it once Bitwire reconnects.
jobs-unknown-removed = { $count ->
    [one] Bitwire lost its connection to the engine before hearing back, so { $count } download may or may not have been removed. Check it once Bitwire reconnects.
   *[other] Bitwire lost its connection to the engine before hearing back, so { $count } downloads may or may not have been removed. Check it once Bitwire reconnects.
}
jobs-unknown-moved-named = Bitwire lost its connection to the engine before hearing back, so { $name } may or may not have been moved. Check it once Bitwire reconnects.
jobs-unknown-moved = { $count ->
    [one] Bitwire lost its connection to the engine before hearing back, so { $count } download may or may not have been moved. Check it once Bitwire reconnects.
   *[other] Bitwire lost its connection to the engine before hearing back, so { $count } downloads may or may not have been moved. Check it once Bitwire reconnects.
}
jobs-unknown-retried-named = Bitwire lost its connection to the engine before hearing back, so { $name } may or may not have been retried. Check it once Bitwire reconnects.
jobs-unknown-retried = { $count ->
    [one] Bitwire lost its connection to the engine before hearing back, so { $count } download may or may not have been retried. Check it once Bitwire reconnects.
   *[other] Bitwire lost its connection to the engine before hearing back, so { $count } downloads may or may not have been retried. Check it once Bitwire reconnects.
}
jobs-unknown-redownloaded-named = Bitwire lost its connection to the engine before hearing back, so { $name } may or may not have been re-downloaded. Check it once Bitwire reconnects.
jobs-unknown-redownloaded = { $count ->
    [one] Bitwire lost its connection to the engine before hearing back, so { $count } download may or may not have been re-downloaded. Check it once Bitwire reconnects.
   *[other] Bitwire lost its connection to the engine before hearing back, so { $count } downloads may or may not have been re-downloaded. Check it once Bitwire reconnects.
}

## The downloads of a long action that were never sent, after the one run
## whose outcome is unknown (P-122, P4). $count (number) How many.

jobs-unsent-paused = { $count ->
    [one] { $count } more wasn't paused.
   *[other] { $count } more weren't paused.
}
jobs-unsent-resumed = { $count ->
    [one] { $count } more wasn't resumed.
   *[other] { $count } more weren't resumed.
}
jobs-unsent-removed = { $count ->
    [one] { $count } more wasn't removed.
   *[other] { $count } more weren't removed.
}
jobs-unsent-moved = { $count ->
    [one] { $count } more wasn't moved.
   *[other] { $count } more weren't moved.
}
jobs-unsent-retried = { $count ->
    [one] { $count } more wasn't retried.
   *[other] { $count } more weren't retried.
}
jobs-unsent-redownloaded = { $count ->
    [one] { $count } more wasn't re-downloaded.
   *[other] { $count } more weren't re-downloaded.
}

## A confirmation that waits on the engine: the pressed button's verb while it waits (FEATURES §5.1 "Confirmation dialogs").

jobs-removing = Removing…
jobs-cancelling = Canceling…
jobs-redownloading = Re-downloading…
jobs-deleting-queue = Deleting…

## The list toolbar's buttons. The Filter button's number of filters in force
## follows its word, in a run of its own.

jobs-add = Add
jobs-filter = Filter
jobs-columns = Columns
jobs-download-actions = Download actions
jobs-filter-downloads = Filter downloads
jobs-filter-clear = Clear
jobs-filter-count = Filter · { $count }
jobs-empty-add-download = Add download
jobs-empty-resume-all = Resume all
jobs-view-label-downloading = Downloading
jobs-view-label-queued = Queued
jobs-view-label-waiting = Waiting
jobs-view-label-paused = Paused
jobs-view-label-completed = Completed
jobs-view-label-failed = Failed
jobs-view-label-verifying = Verifying
jobs-view-label-processing = Processing
jobs-action-pause = Pause
jobs-action-resume = Resume
jobs-action-retry = Retry
jobs-action-redownload = Re-download
jobs-action-open = Open
jobs-action-reveal = Reveal
jobs-action-copy = Copy URL
jobs-action-edit = Edit…
jobs-action-add-checksum = Add checksum…
jobs-action-move-top = Move to top
jobs-action-move-bottom = Move to bottom
jobs-action-move-to-queue = Move to queue
jobs-action-cancel = Cancel…
jobs-action-remove = Remove…
jobs-over-cap = Select at most 1,000 downloads for this.
jobs-over-cap-note = Select at most 1,000 downloads for these.
jobs-all-gone-copy = The selected downloads were removed, so there's nothing to copy.
jobs-all-gone-download-again = The selected downloads were removed, so there's nothing to download again.
jobs-all-gone-edit = The selected downloads were removed, so there's nothing to edit.
jobs-all-gone-open = The selected downloads were removed, so there's nothing to open.
jobs-all-gone-reveal = The selected downloads were removed, so there's nothing to reveal.
jobs-read-failed-copy-the-url-of = Bitwire couldn't copy the URL of { $count ->
    [one] the download
   *[other] { $count } downloads
}: { $reason }
jobs-read-failed-download-again = Bitwire couldn't download again { $count ->
    [one] the download
   *[other] { $count } downloads
}: { $reason }
jobs-read-failed-edit = Bitwire couldn't edit { $count ->
    [one] the download
   *[other] { $count } downloads
}: { $reason }
jobs-read-failed-read = Bitwire couldn't read { $count ->
    [one] the download
   *[other] { $count } downloads
}: { $reason }
jobs-read-failed-show = Bitwire couldn't show { $count ->
    [one] the download
   *[other] { $count } downloads
}: { $reason }
jobs-read-failed-open = Bitwire couldn't open { $count ->
    [one] the download
   *[other] { $count } downloads
}: { $reason }
jobs-read-failed-reveal = Bitwire couldn't reveal { $count ->
    [one] the download
   *[other] { $count } downloads
}: { $reason }
jobs-checksum-mismatch = Mismatch
jobs-checksum-unverified = Unverified
jobs-checksum-verified = Verified
jobs-search-placeholder = Search
jobs-search-label = Search downloads
jobs-search-clear-field = Clear search field
jobs-search-clear = Clear search
jobs-search-clear-filters = Clear filters
jobs-loading-request = Loading the request.
jobs-unreadable = Bitwire can't add { $name }. Drop links, or a text file of links.
jobs-unreadable-many = Bitwire can't add { $count } files. Drop links, or a text file of links.
jobs-not-brought-back-one = Bitwire couldn't bring back 1 file from the Trash.
jobs-not-brought-back-many = Bitwire couldn't bring back { $count } files from the Trash.
jobs-undo-failed = Bitwire couldn't undo: { $reason }
jobs-undo-failed-no-reason = Bitwire couldn't undo: some downloads didn't come back
jobs-column-name = Name
jobs-column-size = Size
jobs-column-state = State
jobs-column-speed = Speed
jobs-column-eta = ETA
jobs-column-progress = Progress
jobs-column-queue = Queue
jobs-column-category = Category
jobs-column-added = Added
jobs-column-error = Error
jobs-column-actions = Actions
jobs-column-connections = Connections
jobs-column-checksum = Checksum
jobs-reset-columns = Reset columns
jobs-format-just-now = Just now
jobs-format-min-ago = { $minutes } min ago
jobs-format-hour-ago = { $hours } h ago
jobs-format-less-than-min = <1 min
jobs-format-minutes = { $minutes } min
jobs-format-hours-minutes = { $hours } h { $minutes } min
jobs-format-days-hours = { $days } d { $hours } h
jobs-format-seconds = { $seconds } s
jobs-format-retry-in = { $label } · retry in { $time }
jobs-format-verifying = Verifying
jobs-format-verifying-percent = Verifying { $percent }%
jobs-redownload-title = Download { $what } again?
jobs-redownload-many = { $count } downloads
jobs-redownload-body = The { $size } already downloaded will be discarded.
jobs-redownload-keep = Keep
jobs-redownload-confirm = Download again
jobs-pause-detail-queue = queue paused
jobs-pause-detail-disk-full = disk full
jobs-pause-detail-adapter = downloader turned off
jobs-pause-detail-input = needs input
jobs-why-gone = it is no longer in the list
jobs-why-not-allowed = it can't do that in its state
jobs-why-state-changed = it changed since you chose it
jobs-why-failed-disk = the disk refused
jobs-why-failed-engine = the engine is stopping
jobs-why-failed-store = the engine couldn't store the change
jobs-skip-failed-one = Bitwire couldn't { $verb } the download: { $why }.
jobs-skip-failed-many = Couldn't { $verb } { $what }.
jobs-skip-failed-many-count = { $count } of { $total } downloads
jobs-detail-added = Added
jobs-detail-completed = Completed
jobs-detail-type = Type
jobs-detail-resumable = Resumable
jobs-detail-folder = Folder
jobs-detail-url = URL
jobs-detail-queue = Queue
jobs-detail-category = Category
jobs-detail-file-in-the-way = A file in the download's folder has this torrent's folder name, and a download never replaces a file it didn't place. Move or rename that file, then retry.
jobs-detail-proxy-not-set = The manual proxy has no host or port, so Bitwire won't connect. Set both in Settings → Proxies.
jobs-detail-proxy-not-set-by-policy = Your organization's settings turned on a manual proxy with no host or port, so Bitwire won't connect. Set both in Settings → Proxies, or ask whoever manages this computer.
jobs-detail-certificate-withdrawn = The certificate of { $host } was withdrawn by the authority that issued it, so Bitwire won't connect to it. Try again later, or ask the site's owner.
jobs-detail-certificate-status-unknown = Bitwire couldn't check whether the certificate of { $host } is still valid, so it didn't connect. Check your connection, then try again.
jobs-detail-proxy-may-refuse = Your proxy may be the one refusing.
jobs-detail-open-proxy-settings = Open proxy settings
jobs-detail-data-folder-full = { $volume }, where Bitwire keeps its data, is full. Free some space on it.
jobs-detail-data-folder-full-unknown = The disk where Bitwire keeps its data is full. Free some space on it.
jobs-detail-reveal = Reveal
jobs-detail-reveal-off = Available once the download has finished.
jobs-detail-copy = Copy
jobs-detail-actions = Actions
jobs-detail-more = More
jobs-detail-more-actions = More actions
jobs-list-label = Downloads
jobs-filter-any-queue = Any queue
jobs-filter-any-category = Any category
jobs-filter-date-added = Date added
jobs-filter-from = From
jobs-filter-to = To
jobs-filter-size = Size
jobs-filter-at-least = At least
jobs-filter-at-most = At most
jobs-filter-size-unit = Size unit
jobs-filter-date-problem = Enter dates as year, month, and day.
jobs-filter-date-order-problem = The first date is after the last.
jobs-filter-not-a-size = Enter a number, such as 5 or 1.5.
jobs-filter-size-order-problem = The smallest size is larger than the largest.
jobs-filter-date-year-problem = Enter a year with four digits, from 1000 to 9999.
jobs-view-empty-downloading = Nothing downloading
jobs-view-empty-queued = Queue is empty
jobs-view-empty-waiting = No downloads waiting to retry
jobs-view-empty-paused = No paused downloads
jobs-view-empty-completed = No completed downloads
jobs-view-empty-completed-retention-days = Completed downloads are removed automatically after { $count ->
    [one] { $count } day
   *[other] { $count } days
}.
jobs-view-empty-completed-retention-items = Completed downloads are removed automatically once the number of completed downloads kept exceeds { $count }.
jobs-view-empty-failed = No failed downloads
jobs-view-empty-none = No downloads
jobs-view-empty-none-yet = No downloads yet
jobs-view-empty-queue = No downloads in this queue
jobs-view-empty-category = No downloads in this category
jobs-paste-hint = Or paste a URL anywhere with { $key }.
jobs-empty-add-key = ⌘N
jobs-empty-add-key-alt = Ctrl+N
jobs-search-too-long = That search is too long. A search holds at most { $max } bytes of text.
jobs-search-too-many-words = That search has too many words. A search uses at most { $max } words.
jobs-search-no-results-filtered = No results with these filters
jobs-search-no-results = No results for "{ $query }"
jobs-search-no-results-filtered-query = No results for "{ $query }" with these filters
jobs-search-failed = Bitwire couldn't search your downloads: { $reason }
jobs-search-failed-showing = { $failed } The list shows the results from before.
jobs-file-one = the file
jobs-skip-failed-one-what = the download
jobs-search-failed-text = Nothing is listed because the search did not finish. It is tried again on its own.
jobs-search-pending = Searching…
jobs-search-still-reading = { $text }, still reading
jobs-search-no-results-simple = No results
jobs-search-one-result = 1 result
jobs-search-many-results = { $count } results
jobs-search-key = ⌘F
jobs-search-key-alt = Ctrl+F
jobs-search-count = { $matches } of { $total }
jobs-unknown-event = An event this version doesn't know
jobs-command-failed = Bitwire couldn't { $command } { $ids ->
    [one] the download
   *[other] { $ids } downloads
}: { $reason }
jobs-resume-failed = Bitwire couldn't resume the downloads: { $reason }
jobs-removal-cancel-check = Delete downloaded data
jobs-removal-move-file = Move the file to the Trash
jobs-removal-move-files = Move { $files } of { $total } files to the Trash
jobs-removal-replaced-one =  Another download replaced this file, so it is left alone.
jobs-removal-replaced-many =  Other downloads replaced these files, so they are left alone.
jobs-removal-replaced-some = { $count } of them were replaced by other downloads and are left alone.
jobs-removal-cancel-title = Cancel { $what }?
jobs-removal-cancel-body = { $size } downloaded so far.
jobs-removal-keep-downloading = Keep downloading
jobs-removal-cancel-confirm = Cancel download
jobs-removal-title = Remove { $what } from the list?
jobs-removal-title-count = Remove { $count } downloads?
jobs-removal-body = The file stays on disk unless you choose otherwise. { $replacedNote }
jobs-removal-body-no-note = The file stays on disk unless you choose otherwise.
jobs-removal-body-mixed = { $count } are still downloading and will be cancelled.
jobs-removal-keep = Keep
jobs-removal-confirm = Remove
jobs-removed-one = Removed 1 download.
jobs-removed-many = Removed { $count } downloads.
jobs-moved-one = Moved 1 file to the Trash.
jobs-moved-many = Moved { $count } files to the Trash.
jobs-canceled-one = Canceled 1 download.
jobs-canceled-many = Canceled { $count } downloads.
jobs-stayed-one = The partial data of 1 download stayed in its folder.
jobs-stayed-many = The partial data of { $count } downloads stayed in their folders.
jobs-kept-one = 1 file stayed in its folder.
jobs-kept-many = { $count } files stayed in their folders.
jobs-file-count = { $failures } of { $total } files
jobs-file-action-failed = Bitwire couldn't { $action } { $what }: { $reason }
jobs-removal-failed = Bitwire couldn't { $verb } { $count ->
    [one] the download
   *[other] { $count } downloads
}: { $reason }
jobs-move-failed = Bitwire couldn't move { $count ->
    [one] the download
   *[other] { $count } downloads
}: { $reason }
jobs-read-by-id-too-many = Reading { $count } downloads by id: at most { $max } at once
jobs-undo-no-reason = some downloads didn't come back
