## Settings, and the welcome flow's rows of them.

settings-folder-not-full = Enter a full folder path.
settings-folder-unusable = Choose a folder that exists and that Bitwire can save to.
# The folder picker gave a folder whose name, or a name above it, is not valid text: under the download folder and a category's folder (P-146).
settings-folder-not-unicode = This folder's name, or the name of a folder above it, has characters Bitwire can't read. Choose another folder, or rename it.
# No download folder is set, and the system's own has a name that is not valid text (P-146).
settings-system-folder-not-unicode = Your system's download folder has characters in its name that Bitwire can't read. Choose a folder for this download, or set one in Settings → General.
# $reason (the engine's reason) Without its closing period: the message ends the sentence.
settings-folder-refused = Bitwire couldn't use that folder: { $reason }.

settings-run-setup-again = Run setup again
# $reason (the shell's reason) Without its closing period: the message ends the sentence.
settings-run-setup-failed = Bitwire couldn't open setup: { $reason }.
settings-run-setup-restart-first = Restart the engine first, then run setup again.

## Settings → General, while the engine reads a settings file others may read and couldn't make private (P-139).

# $path (path) The settings file, in full. $reason (the engine's reason) Without its closing period: the message ends the sentence.
settings-config-not-private = Other people on this computer can read Bitwire's settings file, { $path }, and Bitwire couldn't make it private: { $reason }. Have its permissions set so only your account can read it.
# $path (path) The settings file, in full. The engine gave no reason.
settings-config-not-private-no-reason = Other people on this computer can read Bitwire's settings file, { $path }, and Bitwire couldn't make it private. Have its permissions set so only your account can read it.

## A change whose connection closed before the engine answered (P-122).

# $setting (label) The row's label.
settings-unknown-outcome = Bitwire lost its connection to the engine before hearing back, so { $setting } may or may not have been saved. Check it once Bitwire reconnects.

# A change of a setting was replaced by a newer one made elsewhere (P-161). $value (value) What is in force now.
settings-superseded = This setting was changed elsewhere to { $value } while you were editing. Press Enter to save yours instead.

# The same for a text area, where Enter adds a line (P-161). $key (key) What saves the typed text: ⌘Enter on macOS, Ctrl+Enter elsewhere.
settings-superseded-area = This setting was changed elsewhere while you were editing. Press { $key } to save yours instead.

## Settings → Proxies (FEATURES F-2.5, F-5.1).

settings-proxies = Proxies
settings-proxy-mode = Mode
settings-proxy-mode-system = System
settings-proxy-mode-manual = Manual
settings-proxy-mode-none = None
settings-proxy-type = Type
settings-proxy-host = Host
settings-proxy-port = Port
settings-proxy-remote-dns = Resolve DNS through proxy
settings-proxy-bypass = Bypass

settings-proxy-kind-http = HTTP
settings-proxy-kind-https = HTTPS
settings-proxy-kind-socks5 = SOCKS5

settings-proxy-changes-apply = Changes apply to new connections at once, including those of downloads already running.
settings-proxy-system-unread = Bitwire doesn't use this computer's proxy settings yet, so downloads connect directly.
settings-proxy-manual-pending = Enter the proxy's host and port to use it.
settings-proxy-manual-unset = Downloads can't connect until both a host and a port are set. Bitwire won't connect directly instead.
settings-proxy-updates = Update checks use this computer's proxy settings, not these, for now.

settings-proxy-host-invalid = Enter a host name or address, such as proxy.example.com.
settings-proxy-port-invalid = Enter a port from 1 to 65535.
settings-proxy-port-blocked = That port can't be used for a proxy. Enter another port.

settings-proxy-bypass-help = Downloads from these go directly, not through the proxy.
# $line (a number) The place of the first line that is none of the four forms, counted from 1.
settings-proxy-bypass-invalid = Line { $line } isn't a host, a *.domain, an address, or an address range.
settings-proxy-bypass-too-many = There can be at most 256 bypass entries.

# $setting (the row's label) What was being saved.
# $reason (the engine's reason, without its key) Without its closing period: the message ends the sentence.
settings-save-refused = Bitwire couldn't save { $setting }: { $reason }.

# A change the disk under Bitwire's data had no room for.
# $setting (the row's label) What was being saved.
# $reason (why: "{volume}, where Bitwire keeps its data, is full") Without its closing period.
settings-save-full = Bitwire couldn't save { $setting }: { $reason }. Free some space, then try again.

## Two settings that have to fit together: a write refused because of the other one, and what a start left out.

# $other (label) The other setting.
# $value (the engine's text) Its value.
# $source (stored, default, file, policy or started) Where that value comes from.
settings-pair-at-most = This can't be more than { $other }, which { $source ->
        [stored] is { $value } in your settings.
        [default] is { $value } by default.
        [file] config.toml sets to { $value }.
        [policy] your organization's settings set to { $value }.
       *[started] Bitwire was started with set to { $value }.
    }
# $other (label) The other setting.
# $value (the engine's text) Its value.
# $source (stored, default, file, policy or started) Where that value comes from.
settings-pair-at-least = This can't be less than { $other }, which { $source ->
        [stored] is { $value } in your settings.
        [default] is { $value } by default.
        [file] config.toml sets to { $value }.
        [policy] your organization's settings set to { $value }.
       *[started] Bitwire was started with set to { $value }.
    }
# An inline alert at the top of the section that holds the pair.
# $first (label) $second (label) The two saved settings.
settings-pair-warning = Your saved { $first } and { $second } don't fit together, so Bitwire isn't using them. Change one of them so they fit.
# $setting (label) The one saved setting, when the other value is not a saved one.
settings-pair-warning-alone = Your saved { $setting } doesn't fit with another setting, so Bitwire isn't using it. Change it so they fit.
# An inline alert at the top of Settings → Categories.
# $name (a category's name) The person's category.
settings-category-clash = One of your categories is named { $name }, like a built-in category, so Bitwire isn't using the built-in { $name }. Rename yours to use both.
# $names (the names, separated by commas) The person's categories.
settings-category-clashes = Some of your categories have the names of built-in categories ({ $names }), so Bitwire isn't using those built-ins. Rename yours to use both.

# $reason (the engine's reason, without its key) For a setting that Settings has no row for.
settings-save-refused-unlabelled = Bitwire couldn't save a setting: { $reason }.

# Stands for a setting that Settings has no row for, where a reason names it.
settings-another-setting = another setting

## A confirmation that waits on the engine: the pressed button's verb while it waits (FEATURES §5 "Confirmations").

settings-removing = Removing…
settings-restoring = Restoring…
settings-resetting = Resetting…
settings-overwriting = Overwriting…
settings-clearing = Clearing…
settings-skipping = Skipping…

## "Skip certificate checks for {host}?": the confirmation's body (FEATURES §5 "Settings", Advanced).

# $host (the host being added) Where the system still refuses a certificate its issuer withdrew: macOS and Windows.
settings-skip-checks-body = Bitwire won't check whether { $host }'s certificate is trusted, but still refuses one its issuer withdrew. Downloads from it aren't protected against tampering.
# $host (the host being added) On Linux, which checks for no withdrawn certificate.
settings-skip-checks-body-linux = Bitwire won't check { $host }'s certificate. Downloads from it aren't protected against tampering.

# $section (the section's label) The section whose Restore defaults was pressed (P-142).
settings-restore-unknown = Bitwire lost its connection to the engine before hearing back, so the defaults for { $section } may or may not have been restored. Check them once Bitwire reconnects.

## The category sheet's Name field (FEATURES §5 "Settings", Categories).

# $name (category name) The existing category's name, as the sidebar shows it (P-127).
settings-category-name-taken = A category named { $name } already exists.

## A fault in the window's own code: a second client settings store for one
## shell, which a JSX prop that makes the store would build at every read.
settings-made-twice = Client settings were made twice for one shell: make the store once, then pass it on.

settings-cleared = Cleared { $downloads }.
# $count (number) How many downloads. $kind (word) What follows the count.
settings-download-count = { $count } { $kind }{ $count ->
    [one] download
   *[other] downloads
}
settings-download-count-plain = { $count } { $count ->
    [one] download
   *[other] downloads
}
settings-choose-one-of = Choose one of { $values }.
settings-enter-more-than-stalled = Enter more than the stalled time, { $limit }.
settings-enter-less-than-silent = Enter less than the silent server timeout, { $limit }.
settings-duration = { $count } { $unit }
settings-host-enter-name = Enter a host name, such as nas.local.
settings-host-full-name = Enter each host by its full name. Wildcards aren't allowed.
settings-host-enter-name-ip = Enter a host name or IP address, such as nas.local or 192.168.1.20.
settings-host-already-listed = { $host } is already on the list.
settings-set-in-file = Set in { $origin }.
settings-left-over = Bitwire no longer reads { $found }. It reads { $readFrom }: move your settings file there to use it.
settings-removal-second-sentence = once Bitwire has confirmed this computer's clock
settings-removal-later = { $lead }{ $more } will be removed { $sentence }, after about { $minutes } of running.
settings-removal-now-one = 1 download will be removed from history. The file stays.
settings-removal-now-many = { $count } downloads will be removed from history. The files stay.
settings-removal-none-now = No downloads are removed now. { $later } The files stay.
settings-removal-both = { $now } { $later }
settings-removal-title-days-one = Remove downloads older than 1 day from history?
settings-removal-title-days-many = Remove downloads older than { $count } days from history?
settings-removal-title-items-one = Remove all but the last download from history?
settings-removal-title-items-many = Remove all but the last { $count } downloads from history?
settings-theme-system = System
settings-theme-light = Light
settings-theme-dark = Dark
settings-density-comfortable = Comfortable
settings-density-compact = Compact
settings-update-channel-stable = Stable
settings-update-channel-beta = Beta
settings-clipboard-extensions-label = Clipboard extensions
settings-clipboard-extensions-placeholder = Add an extension
settings-sections-label = Settings sections
settings-overwrite-note = Overwrite moves an existing file with the same name to the Trash when a download completes.
settings-overwrite-title = Overwrite existing files?
settings-overwrite-body = { $note } This applies to every download you add, including suggested names, quick add, and clipboard adds.
settings-keep-current-setting = Keep current setting
settings-use-overwrite = Use Overwrite
settings-search-placeholder = Search settings
settings-search-label = Search settings
settings-no-settings-for = No settings for "{ $query }"
settings-restart-engine = Restart engine
settings-restarting = Restarting…
settings-dismiss = Dismiss
settings-restore-defaults = Restore defaults
settings-restore-confirm = Restore
settings-restore-title = Restore defaults for { $label }?
settings-restore-body = Your changes in this section will be lost.
settings-remove-host = Remove { $host }
settings-remove-preset = Remove { $label }
settings-host-placeholder = Host name or IP address
settings-host-to-add = Host to add
settings-preset-placeholder = 5 or 500k
settings-preset-to-add = Preset to add
settings-reveal = Reveal
settings-clear-completed-title = Clear { $downloads }?
settings-clear-body = The files stay on disk.
settings-clear-confirm = Clear
settings-no-completed = There are no completed downloads.
settings-unit-label = { $label }, unit
settings-system-label = System
settings-clear-completed = Clear completed
settings-reset-all = Reset all settings
settings-remove-from-history = Remove from history
settings-no-hosts = No hosts.
settings-no-presets = No presets.
settings-remove = Remove
settings-add = Add
settings-no-tray-icons = Your desktop doesn't show tray icons. Closing the window minimizes Bitwire.
settings-unavailable-disconnected = Settings are unavailable while the engine is disconnected.
settings-restarting-engine = Restarting engine…
settings-load-failed = Bitwire couldn't load your settings: { $reason }
settings-check-now = Check now
settings-restart-to-update = Restart to update
settings-label-of-missing = labelOf: settings section { $section } has no setting { $setting }
settings-add-dots = Add…
settings-reset-title = Reset all settings?
settings-reset-body = Queues, categories, and downloads are not affected.
settings-reset-confirm = Reset
settings-skip-checks-title = Skip certificate checks for { $host }?
settings-skip-checks-confirm = Skip checks
settings-section-general = General
settings-section-appearance = Appearance
settings-section-notifications = Notifications
settings-section-downloads = Downloads
settings-section-connections = Connections
settings-section-limits = Limits
settings-section-categories = Categories
settings-section-plugins = Plugins
settings-section-advanced = Advanced
settings-setting-download-folder = Download folder
settings-setting-sort-by-category = Sort into category folders
settings-setting-skip-add-dialog = Skip the add dialog
settings-setting-clipboard = Clipboard monitor
settings-setting-update-check = Check for updates automatically
settings-setting-update-channel = Update channel
settings-setting-updates = Updates
settings-setting-show-speed = Show speed in menu bar
settings-setting-always-in-dock = Always show in Dock
settings-setting-theme = Theme
settings-setting-density = Density
settings-setting-notification-finished = Download finished
settings-setting-notification-failed = Download failed
settings-setting-notification-added = Added while the window is hidden
settings-setting-notification-clipboard = Clipboard link detected
settings-setting-notification-system = Open system notification settings
settings-setting-conflict = When a file already exists
settings-setting-published-checksums = Look for published checksums
settings-setting-history = Keep history
settings-setting-clear-completed = Clear completed
settings-setting-per-job = Per download
settings-setting-per-host = Per server
settings-setting-total = Total
settings-setting-min-segment = Smallest segment
settings-setting-read-timeout = Silent server timeout
settings-setting-stall-after = Show stalled after
settings-setting-max-attempts = Retries per source
settings-setting-max-after = Longest requested wait
settings-setting-download-limit = Limit download speed
settings-setting-presets = Presets
settings-setting-builtin-categories = Built-in categories
settings-setting-user-categories = Your categories
settings-setting-installed-plugins = Installed plugins
settings-setting-preallocate = Reserve disk space up front
settings-setting-on-remote-change = If the server's file changes
settings-setting-insecure-hosts = Skip certificate checks for
settings-setting-idle-exit = Stop engine when idle
settings-setting-restart = Restart engine
settings-setting-data-folder = Data folder
settings-setting-reset-all = Reset all settings
settings-setting-diagnostics = Export diagnostics
settings-setting-experimental = Experimental features: Torrent DHT
settings-export-diagnostics-note = Experimental flag: find torrent peers through DHT instead of only trackers. This does not change downloads yet.
settings-diagnostics-saved = Diagnostics saved
settings-categories-restore-builtin = Restore built-in categories
settings-categories-max-categories = There can be at most { $max }.
settings-categories-removed-elsewhere = This category was removed elsewhere.
settings-categories-not-removed = { $name } was not removed. { $about }
settings-categories-no-extensions = No extensions
settings-categories-extensions-more = { $shown } and { $more } more
settings-categories-folder-named = A folder named { $name } in the download folder
settings-categories-leaf-name = The engine didn't accept this name. Use 1 to { $max } characters that can name a folder, and no name another category has.
settings-categories-leaf-extensions = The engine didn't accept these extensions. Use letters and digits, up to 16 each, and at most { $max }.
settings-categories-leaf-about-name = The name of { $name } isn't one the engine accepts.
settings-categories-leaf-about-extensions = The extensions of { $name } aren't ones the engine accepts.
settings-categories-leaf-about-folder = The folder of { $name } doesn't exist, or Bitwire can't write to it.
settings-categories-list-builtin = The engine didn't accept the built-in categories.
settings-categories-list-user = The engine didn't accept your categories. There can be at most { $max }.
settings-categories-restore-unavailable-one = Restore unavailable until you rename { $list } in Your categories: it has the name of a built-in category this would restore.
settings-categories-restore-unavailable-many = Restore unavailable until you rename { $list } in Your categories: they have the name of a built-in category this would restore.
settings-categories-restore-fixed-one = Restore unavailable: { $list } in Your categories has the name of a built-in category this would restore, and that list can't be changed here. { $fixedBy }
settings-categories-restore-fixed-many = Restore unavailable: { $list } in Your categories have the name of a built-in category this would restore, and that list can't be changed here. { $fixedBy }
settings-categories-reset-refusal = Nothing was restored. { $name } in Your categories has the name of a built-in category. Rename it first.
settings-categories-extension-invalid = "{ $word }" isn't a file extension. Use letters and digits, up to { $max }.
settings-categories-too-many-extensions = Keep at most { $max } extensions.
settings-categories-name-length = Use 1 to { $max } characters.
settings-categories-name-not-folder = This can't be a folder's name. Leave out / and \, control characters, trailing dots or spaces, and names such as CON or REPORT~1.
settings-categories-nothing-saved = Nothing was saved. { $about } Close this sheet and fix it in its row.
settings-categories-none = None yet.
settings-categories-view = View { $name }
settings-categories-edit = Edit { $name }
settings-categories-view-dots = View…
settings-categories-edit-dots = Edit…
settings-categories-remove = Remove { $name }
settings-categories-counting = Counting…
settings-categories-remove-button = Remove
settings-categories-add = Add category
settings-categories-fixed-note = { $text } Its categories can be read here, not changed.
settings-categories-forgotten-many = A category you chose by hand for them is forgotten. Files already saved stay where they are; those not yet started that sorting put in its folder go to the folder of the category they get.
settings-categories-forgotten-one = A category you chose by hand for it is forgotten. A file already saved stays where it is; if it hasn't started and sorting put it in this folder, it goes to the folder of the category it gets.
settings-categories-no-downloads = No downloads are in it.
settings-categories-more-than = More than { $downloads }
settings-categories-removal-body-one = { $many } in it will go to the category its name gives it. { $forgotten }
settings-categories-removal-body-many = { $many } in it will go to the category their names give them. { $forgotten }
settings-categories-remove-title = Remove { $name }?
settings-categories-remove-confirm = Remove
settings-categories-restore-title = Restore the built-in categories?
settings-categories-restore-body = Their names, extensions, and folders go back to Bitwire's. Your own categories stay.
settings-categories-restore-confirm = Restore
settings-categories-extensions-hint = Without the dot, such as pdf. Press Enter or a comma to add.
settings-categories-also-listed = Also listed by { $listed }. The first category that matches a name takes it, yours before the built-in ones.
settings-categories-name-label = Name
settings-categories-extensions-label = Extensions
settings-categories-extensions-placeholder = pdf, docx
settings-categories-folder-hint = Blank puts downloads in a folder inside { $folder }.
settings-categories-folder-hint-named = Blank puts downloads in a folder named { $name } inside { $folder }.
settings-categories-download-folder = the download folder
settings-categories-folder-label = Folder
settings-categories-folder-placeholder = Folder named after the category
settings-keep = Keep
settings-categories-add-category-dots = Add category…
settings-whole-number-range-allowed = Enter a whole number from { $min } to { $max }.
settings-size-range = Enter a size from { $min } to { $max }.
settings-time-range = Enter a time from { $min } to { $max }.
settings-host-risk = Downloads from these hosts aren't protected against tampering.
settings-host-alone = Enter the host name alone, without https://, a port, or a path.
settings-range-days = Enter a number of days from { $min } to { $max }.
settings-range-downloads = Enter a number of downloads from { $min } to { $max }.
settings-minute-one = 1 minute
settings-minute-many = { $count } minutes
settings-retention-forever = Forever
settings-retention-days = Days…
settings-retention-items = Items…
settings-retention-days-label = Days to keep
settings-retention-items-label = Downloads to keep
settings-retention-one-item = 1 item
settings-retention-many-items = { $text } items
settings-retention-enter-number = Enter a number of days or downloads, or choose Forever.
settings-enter-whole-number = Enter a whole number.
settings-whole-number-range = Enter a whole number from { $min } to { $max }.
settings-preallocate-auto = Automatic
settings-preallocate-full = Always
settings-preallocate-none = Never
settings-conflict-rename = Rename
settings-conflict-overwrite = Overwrite
settings-conflict-skip = Skip
settings-conflict-fail = Fail
settings-remote-change-restart = Restart
settings-remote-change-fail = Fail
settings-remote-change-trust = Keep going
settings-idle-5m = 5 min
settings-idle-10m = 10 min
settings-idle-30m = 30 min
settings-idle-never = Never
