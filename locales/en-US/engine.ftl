## The engine connection (FEATURES §5 "Engine connection").

# The cause shown when the shell gave none.
engine-no-cause = Bitwire couldn't start the engine.

## The Start failed screen.

engine-start-failed-title = Bitwire couldn't start the engine.
engine-restart = Restart engine
engine-start-with-default-settings = Start with default settings
engine-check-for-updates = Check for updates
engine-restart-to-update = Restart to update
# $file (file name) What the refused config.toml was renamed to.
engine-started-with-default-settings = Started with default settings. Your previous settings were saved as { $file }.
engine-reveal = Reveal
engine-started-from-another-window = Bitwire's engine was started from another window, so your settings were kept.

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
