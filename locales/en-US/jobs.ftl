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
