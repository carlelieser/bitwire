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
