## Settings → Plugins' Install from file… and a plugin's folder field: the picker gave a path whose name, or a name above it, is not valid text (P-146, P-151).

# An info toast, one for each pick, naming no file (P-159).
plugins-package-not-unicode = The file you chose has characters Bitwire can't read in its name, or in a folder above it, so it wasn't installed. Rename it, then install it again.
# Under a plugin's folder field.
plugins-folder-not-unicode = This folder's name, or the name of a folder above it, has characters Bitwire can't read. Choose another folder, or rename it.

## The plugin page in Settings.

# The Uninstall confirmation's button while the engine is asked.
plugins-uninstalling = Uninstalling…

## Sentences of the app that place text a plugin supplies (PLUGINS §7.5, #632). $plugin is a plugin's name, and $reason a reason, as the host cleaned them: each is a value, shown in its own direction run. A $reason has no closing period: the message ends the sentence.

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
