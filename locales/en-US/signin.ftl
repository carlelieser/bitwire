## The sign-in sheet (FEATURES §5 "Sign-in").

signin-title = Sign in
signin-close = Close
signin-cancel = Cancel
signin-retry = Retry
signin-submit = Sign in

# The sign-in request changed while the sheet was open.
signin-request-changed = The site's request for a sign-in changed, so Bitwire cleared the password and token. Check who receives it, then type them again.

# $reason (the engine's reason)
signin-not-restarted = The sign-in is saved, but the download wasn't restarted: { $reason } Retry tries it again.

# The site the sign-in goes to.
# $receiver (host name) The site's host.
signin-will-send-to = Bitwire will send this to { $receiver }.
# $asker (host name) The site that asked for the sign-in.
signin-upgraded = { $asker } asked for it: the same site over https.
# $realm (name) What the site calls itself.
signin-realm = The site calls this:

# $label (label) The name of the unencrypted option.
signin-gate = Sign in stays off until “{ $label }” is on.

## A sign-in whose credentials could not be kept.

signin-keychain-unavailable = Bitwire couldn't reach the system keychain to keep the sign-in. Unlock it, then try again.
signin-keychain-unreadable = Bitwire can't keep the sign-in: the system keychain holds its key in a form it can't read.
