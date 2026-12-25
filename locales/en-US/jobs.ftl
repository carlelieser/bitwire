## A job action whose connection closed before the engine answered (P-122).
## One message per action. $count (number) How many downloads it was for.
## $name (file name) The download's name, when it was for one.

jobs-unknown-paused = { $count ->
    [one] Bitwire lost its connection to the engine before hearing back, so { $name } may or may not have been paused. Check it once Bitwire reconnects.
   *[other] Bitwire lost its connection to the engine before hearing back, so { $count } downloads may or may not have been paused. Check it once Bitwire reconnects.
}
jobs-unknown-resumed = { $count ->
    [one] Bitwire lost its connection to the engine before hearing back, so { $name } may or may not have been resumed. Check it once Bitwire reconnects.
   *[other] Bitwire lost its connection to the engine before hearing back, so { $count } downloads may or may not have been resumed. Check it once Bitwire reconnects.
}
jobs-unknown-removed = { $count ->
    [one] Bitwire lost its connection to the engine before hearing back, so { $name } may or may not have been removed. Check it once Bitwire reconnects.
   *[other] Bitwire lost its connection to the engine before hearing back, so { $count } downloads may or may not have been removed. Check it once Bitwire reconnects.
}
jobs-unknown-moved = { $count ->
    [one] Bitwire lost its connection to the engine before hearing back, so { $name } may or may not have been moved. Check it once Bitwire reconnects.
   *[other] Bitwire lost its connection to the engine before hearing back, so { $count } downloads may or may not have been moved. Check it once Bitwire reconnects.
}
jobs-unknown-retried = { $count ->
    [one] Bitwire lost its connection to the engine before hearing back, so { $name } may or may not have been retried. Check it once Bitwire reconnects.
   *[other] Bitwire lost its connection to the engine before hearing back, so { $count } downloads may or may not have been retried. Check it once Bitwire reconnects.
}
