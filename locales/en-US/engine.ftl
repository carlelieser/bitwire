## The engine connection (FEATURES §5 "Engine connection").

# The cause shown when the shell gave none.
engine-no-cause = Bitwire couldn't start the engine.

## The Start failed screen.

engine-start-failed-title = Bitwire couldn't start the engine.
engine-restart = Restart engine
engine-start-with-default-settings = Start with default settings
engine-check-for-updates = Check for updates
engine-restore-backup = Restore backup
engine-restart-to-update = Restart to update
# $file (file name) What the refused config.toml was renamed to.
engine-started-with-default-settings = Started with default settings. Your previous settings were saved as { $file }.
engine-reveal = Reveal
engine-started-from-another-window = Bitwire's engine was started from another window, so your settings were kept.

## The Start failed screen when the engine keeps stopping: three failures in a row, the last a session that ended soon after it connected (P-152).

engine-keeps-stopping = Bitwire's engine stopped soon after it started, three times in a row, so Bitwire has stopped restarting it.
# A crash report was saved for the engine's last run.
engine-keeps-stopping-crash-report = Bitwire's engine stopped soon after it started, three times in a row, so Bitwire has stopped restarting it. A crash report was saved on this computer.
# $code (number) The engine's exit code, as the system gives it.
engine-last-stop-exit = Last stop: exit code { $code }
# $signal (name) The signal that ended the engine, as the system names it, such as SIGSEGV.
engine-last-stop-signal = Last stop: signal { $signal }

## The status bar's words for the connection.

engine-status-connecting = Connecting…
engine-status-not-connected = Not connected
# $engine (version) The engine's version. $api (version) The engine's API version.
engine-status-connected = Connected · engine { $engine }, API { $api }

## A call the engine may have carried out: its connection closed before the answer came (P-122).

engine-unknown-outcome = Bitwire lost its connection to the engine before hearing back, so it can't tell whether that worked. Check once it reconnects.

## A restart whose stop failed: the engine still runs, and its session with it (P1).

# $reason (the shell's reason) Without its closing period.
engine-restart-not-stopped = Bitwire couldn't restart the engine: { $reason }. It's still running.

## A link failure's text, as a LinkError carries it.

engine-link-not-connected = Bitwire isn't connected to the engine.
# $cause (the shell's reason) Without its closing period: the message ends the sentence.
engine-link-closed = The engine connection closed: { $cause }.
# $cause (the shell's reason) Without its closing period: the message ends the sentence.
engine-link-bad-reply = The engine's reply made no sense: { $cause }.
# $cause (the method name) Without its closing period: the message ends the sentence.
engine-link-timeout = The engine took too long to answer the call to { $cause }.
# $bytes (size) How much was to be sent. $limit (size) How much the engine takes at once.
engine-link-too-large = This is too much to send to the engine at once: { $bytes }, more than the { $limit } it takes.

engine-no-reason = The engine gave no reason.

## The connection banner.

engine-banner-restart = Restart engine
engine-banner-starting = Starting engine…
engine-banner-starting-label = Starting engine
engine-banner-slow = The engine is taking longer than usual.
engine-banner-restarting = Restarting engine…
engine-banner-restarting-label = Restarting engine
engine-banner-stopped = Engine stopped. Reconnecting…

## A load that failed.

engine-load-failed-downloads = Bitwire couldn't load your downloads: { $reason }
engine-load-failed-queues = Bitwire couldn't load your queues: { $reason }
engine-load-failed-categories = Bitwire couldn't load your categories: { $reason }
engine-load-failed-history = Bitwire couldn't load your download history: { $reason }
engine-load-failed-counts = Bitwire couldn't load your download counts: { $reason }

## A setting locked by a layer other than the person's.

# $variable (environment variable name) The variable that sets it.
engine-locked-environment = Set by the { $variable } variable.
engine-locked-flag = Set by the --set flag the engine started with.
engine-locked-policy = Set by your organization's policy.

## Why the engine refused a change: the disk under Bitwire's own data is full. It is the {reason} of the refused change's sentence.

# $volume (volume label) The data folder's volume. No closing period: the sentence it goes in ends it.
engine-data-folder-full = { $volume }, where Bitwire keeps its data, is full
# Any other refused change's sentence, as its surface says it, when the disk is full.
# $reason (why the disk is full, as above) Without its closing period.
engine-full-refused = { $reason }. Free some space, then try again.
