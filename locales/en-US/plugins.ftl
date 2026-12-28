## Settings → Plugins' Install from file… and a plugin's folder field: the picker gave a path whose name, or a name above it, is not valid text (P-146, P-151).

# An info toast, one for each pick, naming no file (P-159).
plugins-package-not-unicode = The file you chose has characters Bitwire can't read in its name, or in a folder above it, so it wasn't installed. Rename it, then install it again.
# Under a plugin's folder field.
plugins-folder-not-unicode = This folder's name, or the name of a folder above it, has characters Bitwire can't read. Choose another folder, or rename it.

## The plugin page in Settings.

# The Uninstall confirmation's button while the engine is asked.
plugins-uninstalling = Uninstalling…

## Sentences of the app that place text a plugin supplies. $plugin is a plugin's name, and $reason a reason, as the host cleaned them: each is a value, shown in its own direction run. A $reason has no closing period: the message ends the sentence.

# The app's own line at the head of a plugin's sheet or question. $plugin (a plugin's name)
plugins-from = From { $plugin }

# Toasts for what a plugin's effect asked and the app did not do.
plugins-refused-open-url = Bitwire didn't open a link from { $plugin }: only web links open.
plugins-refused-sign-in = Bitwire didn't open the sign-in from { $plugin }: only web links open.
plugins-refused-form = { $plugin } sent a form Bitwire can't show.
plugins-refused-copy = { $plugin } sent more text than Bitwire copies.
# A toast. $action (the label of the action that was run)
plugins-action-failed = { $plugin } couldn't run { $action }: { $reason }.
plugins-question-not-shown = { $plugin } asked a question Bitwire can't show.
plugins-turn-on-failed = Couldn't turn on { $plugin }: { $reason }.
plugins-turn-off-failed = Couldn't turn off { $plugin }: { $reason }.
plugins-retry-failed = Signed in to { $plugin }, but Bitwire couldn't retry its downloads: { $reason }.

# Toasts for a sign-in that ended without finishing.
plugins-sign-in-failed = Signing in to { $plugin } didn't finish.
plugins-sign-in-expired = Signing in to { $plugin } stopped after 10 minutes.
plugins-sign-in-disabled = Signing in to { $plugin } stopped: it was turned off.
plugins-sign-in-uninstalled = Signing in to { $plugin } stopped: it was uninstalled.

# The sign-in's sheet, and the question before a link of a plugin opens. $place (the host the link opens)
plugins-sign-in-title = Sign in to { $plugin }
plugins-sign-in-waiting = Finish signing in to { $plugin } in your browser.
plugins-link-title = Open a link from { $plugin }?
plugins-sign-in-question-title = Sign in to { $plugin }?
plugins-link-body = { $plugin } wants to open { $place } in your browser.

# A download's alert when a plugin holds it.
plugins-pause-answer = { $plugin } needs more information.
plugins-pause-turn-on = Paused because { $plugin } is turned off.
plugins-pause-sign-in = { $plugin } needs you to sign in.
plugins-pause-turn-on-action = Turn on { $plugin }
plugins-pause-sign-in-action = Sign in to { $plugin }

# The alerts of a plugin's form.
plugins-form-failed = { $plugin } couldn't do this: { $reason }.
plugins-form-not-allowed = { $plugin } isn't allowed to do this: { $reason }.
plugins-form-went-wrong = This didn't go through: { $reason }.
plugins-form-removed = { $plugin } was removed, so this form can't be sent.
plugins-form-disabled = { $plugin } was turned off, so this form can't be sent.
plugins-form-refused = { $plugin } sent settings Bitwire can't show.

# A plugin the registry removed. $reason (the registry's reason)
plugins-removed-by-bitwire = Removed by Bitwire: { $reason }

# A plugin's page and its list in Settings.
plugins-install-failed = Couldn't install { $file }: { $reason }.
plugins-install-title = Install { $plugin }?
plugins-uninstall-failed = Couldn't uninstall { $plugin }: { $reason }.
plugins-uninstall-title = Uninstall { $plugin }?
plugins-uninstall-body = { $plugin } and the data it keeps are removed from this device.
plugins-settings-off = Turn on { $plugin } to change its settings.
plugins-no-settings = { $plugin } has no settings.
plugins-update-title = Update { $plugin } to { $version }?
plugins-update-needs-approval = { $plugin } { $offered } asks for new permissions. Until you approve them, { $plugin } { $running } keeps running.
plugins-update-unknown-permissions = Bitwire can't tell which permissions { $plugin } { $version } asks for, so it can't update it.
plugins-update-failed = Couldn't update { $plugin }: { $reason }.

# Permissions. $capability (what a permission lets the plugin do, in the app's words and the plugin's scope), $places (the hosts the plugin asks to reach)
plugins-allow-title = Allow { $plugin } to { $capability }?
plugins-allow-high-risk = High risk: { $plugin } can then { $capability }.
plugins-consent-high-risk = High risk: { $plugin } can { $capability }.
plugins-allow-places-title = Allow { $plugin } to connect to { $places }?
plugins-allow-places-body = { $plugin } can then reach { $places }. You can revoke this in Permissions.
plugins-allow-failed = Couldn't allow this for { $plugin }: { $reason }.
plugins-revoke-failed = Couldn't revoke this for { $plugin }: { $reason }.
plugins-no-permissions = { $plugin } asks for no permissions.
plugins-permissions-fixed = This Bitwire engine can't change permissions. Update Bitwire, or remove { $plugin } to take them all away.
plugins-activity-failed = Couldn't read the activity: { $reason }.
# $license (the license a plugin names)
plugins-license = License: { $license }
# $task (a scheduled task's label)
plugins-task-failed = Couldn't run { $task }: { $reason }.

# What a package asks for and adds, in the install review. $keys, $purpose, $programs and $name are what the plugin declared.
plugins-cap-credentials = Store secrets ({ $keys })
plugins-cap-credentials-purpose = Store secrets ({ $keys }): { $purpose }
plugins-cap-exec = Run programs on this computer: { $programs }
plugins-cap-network = Connect to { $hosts }
plugins-cap-network-any = Connect to any website
plugins-cap-from-fields = servers you enter in its settings
plugins-cap-network-from-fields = Connect to servers you enter in its settings
plugins-cap-network-local = Connect to devices on your network: { $hosts }
plugins-cap-sockets = Open direct connections to { $places }, bypassing your proxy
# $capabilities (what the plugin can do, as a list)
plugins-understand = I understand this plugin can { $capabilities }
# A tab list's name, spoken. $plugin (a plugin's name)
plugins-tabs-label = { $plugin } tabs
# A switch's name, spoken.
plugins-turn-on-label = Turn on { $plugin }
plugins-ext-resolver = Link resolver: { $name }
plugins-ext-protocol = Downloads over { $name }
plugins-ext-post-processor = Processes finished downloads: { $name }
plugins-ext-verifier = Verifies downloads: { $name }
plugins-ext-signer = Signs requests: { $name }
plugins-ext-events = Event handler: { $name }
plugins-ext-notifier = Sends alerts about your downloads: { $name }
# $every (how often, as "every 5 minutes")
plugins-ext-scheduled = Background task { $name }
plugins-ext-scheduled-every = Background task { $name }, { $every }

# Under a select or multiple choice field whose choices failed to load. $reason (why)
plugins-choices-failed = Couldn't load the choices: { $reason }

# Under a row of the add dialog that names a plugin whose options are not shown.
plugins-options-off = { $plugin } is turned off, so its options aren't used.
plugins-options-undescribed = { $plugin }'s options can't be shown, so its defaults are used.
plugins-options-stalled = { $plugin }'s options haven't loaded, so its defaults will be used.
plugins-see = See { $plugin }

# A plugin's action in the command palette. $action (the action's label)
plugins-palette-action = { $plugin }: { $action }
plugins-open = Open
plugins-close = Close
plugins-saved = Saved
# $label (label) The field's label.
plugins-choose-folder-for = Choose a folder for { $label }
plugins-open-permissions = Open Permissions
plugins-filter = Filter
# $label (label) The field's label.
plugins-filter-label = Filter { $label }
plugins-add-to = Add to { $label }
plugins-remove = Remove { $label } { $index }
plugins-remove-item = Remove { $value }
plugins-detail-label = Detail
plugins-list-label = List
plugins-context-label = Context
plugins-unknown-choice = unknown choice
plugins-document-too-deep = The document nests too deep.
plugins-document-too-large = The document is larger than 64 KiB.
plugins-tray-menu-failed = The tray's Plugins menu couldn't be updated.
plugins-tray-item-gone = That Plugins menu item is no longer available.
plugins-open-link-failed = Bitwire couldn't open the link: { $reason }
plugins-open-sign-in-failed = Bitwire couldn't open the sign-in: { $reason }
plugins-copy-text-failed = Couldn't copy the text: { $reason }
plugins-open-url-failed = Bitwire couldn't open the link: { $reason }
plugins-window-cant-open-links = This window can't open links
# $method (method name) The method that is not served.
plugins-method-not-served = { $method } is not served by this engine, so no plugin call can be made
# $method (method name) The method that is not served.
plugins-engine-not-serve = The engine does not serve { $method }; the plugin parts that need it are hidden.
plugins-required-select = Choose an option.
plugins-required-value = Enter a value.
plugins-required-folder = Choose a folder.
plugins-wrong-kind = This isn't the kind of value the plugin expects.
plugins-wrong-form = This isn't in the form the plugin expects.
plugins-too-short = Use at least { $min } characters.
plugins-too-long = Use at most { $max } characters.
plugins-not-a-number = Enter a number.
plugins-too-small = Enter { $min } or more.
plugins-too-large = Enter { $max } or less.
plugins-step = Enter a value in steps of { $step }.
plugins-not-an-option = Choose one of the options.
plugins-too-many-entries = Use at most { $max } entries.
plugins-entry-form = Entry { $index } isn't in the form the plugin expects.
plugins-key-empty = Key { $index } is empty or isn't in the form the plugin expects.
plugins-key-duplicate = Key { $index } is used twice.
plugins-entry-too-long = Entry { $index } is longer than { $max } characters.
plugins-key-too-long = Key { $index } is longer than { $max } characters.
plugins-value-too-long = The value of key { $index } is longer than { $max } characters.
plugins-pattern-too-many-steps = Checking these entries against the plugin's pattern takes more than { $steps } steps, the most Bitwire spends on one field. Use fewer or shorter entries.
plugins-wrong-scheme = Use an address that starts with { $schemes }.
plugins-user-info = Take the user name and password out of the address. Enter them in the plugin's password or token field instead.
plugins-port-missing = Add the port to the address, such as example.com:7000.
plugins-user-info-removed = Bitwire took the user name and password out of this address. Enter them in the plugin's password or token field.
plugins-text = text
plugins-bytes = bytes
plugins-number = number
plugins-datetime = datetime
plugins-duration = duration
plugins-url = url
plugins-align-start = start
plugins-align-end = end
plugins-placement-palette = palette
plugins-placement-tray = tray
plugins-secret = secret
plugins-path = path
plugins-button = button
plugins-engine-not-found = not found
plugins-engine-bad-request = bad request
plugins-engine-internal = internal error
plugins-engine-permission = permission denied
plugins-install-from-file = Install from file…
plugins-loading-plugins = Loading plugins…
plugins-no-plugins-installed = No plugins installed.
plugins-homepage = Homepage
plugins-uninstall = Uninstall
plugins-back = Back
plugins-no-reason-given = no reason given
plugins-scope-keys = Keys: { $keys }
plugins-uninstall-dots = Uninstall…
plugins-unverified = Unverified plugin. Bitwire can't confirm who made it.
plugins-what-it-adds-label = What it adds
plugins-permissions-asks-for = Permissions it asks for
plugins-install-button = Install
plugins-read-failed = Couldn't read the plugins: { $reason }
plugins-installed-label = Installed plugins
plugins-verified = Verified
plugins-unverified-badge = Unverified
plugins-sign-in = Sign in
plugins-keep-plugin = Keep plugin
plugins-keep-saved-credentials = Keep saved credentials
plugins-tab-settings = Settings
plugins-tab-permissions = Permissions
plugins-tab-activity = Activity
plugins-tab-about = About
plugins-saved-dot = Saved.
plugins-keep-current-version = Keep current version
plugins-approve-and-update = Approve and update
plugins-new-permissions = New permissions
plugins-update-to-version = Update to { $version }
plugins-update-to-version-dots = Update to { $version }…
plugins-update-needs-approval-note = Update needs approval
plugins-faulted = Turned off after repeated errors
plugins-title-network = Connect to the internet
plugins-title-sockets = Open network connections
plugins-title-credentials = Use saved credentials
plugins-title-storage = Keep its own data
plugins-title-files-read = Read downloaded files
plugins-title-files-write = Change downloaded files
plugins-title-files-fs = Use folders you choose
plugins-title-exec = Run programs
plugins-title-engine-jobs = See and manage downloads
plugins-title-notify = Show notifications
plugins-access-read = Read only
plugins-access-write = Can add downloads
plugins-access-control = Can add and control downloads
plugins-scope-any-server = Any server
plugins-scope-ports = Ports { $ports }
plugins-scope-this-device = This device only
plugins-scope-up-to = Up to { $size }
plugins-scope-no-folder = No folder chosen yet
plugins-jobs-read = See your downloads
plugins-jobs-write = See, add, and label downloads
plugins-jobs-control = Control and remove your downloads and speed limits
plugins-cap-storage = Store its own data
plugins-cap-storage-quota = Store up to { $size } of its own data
plugins-cap-files-read = Read the files of downloads it processes
plugins-cap-files-write = Change the files of downloads it processes
plugins-cap-files-fs = Access folders you choose
plugins-cap-notify = Show notifications
plugins-ext-ui = Actions and settings in Bitwire
plugins-risk-low = Low risk
plugins-risk-medium = Medium risk
plugins-risk-high = High risk
plugins-not-available-device = Not available on this device
plugins-optional = Optional
plugins-no-permissions-list = No permissions.
plugins-regrant-body = You turned this permission off before.
plugins-allow = Allow
plugins-allow-button = Allow
plugins-allow-named = Allow { $title }
plugins-revoke = Revoke { $title }
plugins-revoke-button = Revoke
plugins-permissions-label = Permissions
plugins-calls = Calls
plugins-errors-last-10 = Errors in the last 10 minutes
plugins-peak-memory = Peak memory
plugins-dropped-events = Dropped events
plugins-scheduled-tasks-label = Scheduled tasks
plugins-task-last-run = Last run { $last } · Next { $next }
plugins-never = never
plugins-not-scheduled = not scheduled
plugins-run-task-now = Run { $label } now
plugins-run-now = Run now
plugins-log-label = Log
plugins-nothing-logged = Nothing logged yet.
plugins-not-a-url = Enter a full address, such as https://example.com.
plugins-port-zero = Use a port from 1 to 65,535.
# $path (path) The path in the document.
plugins-json-invalid = `{ $path }` is not valid
plugins-loading-choices = Loading choices…
plugins-choose = Choose…
plugins-answer = Answer…
plugins-panel-from = { $label }, from { $plugin }
plugins-add = Add
plugins-field-index = { $label } { $index }
plugins-field-index-key = { $label } { $index } key
plugins-field-index-value = { $label } { $index } value
plugins-remove-index = Remove { $label } { $index }
