## Speed limits (FEATURES F-2.4, §5 "Tray and menu bar").

limits-unit = Unit
limits-unlimited = Unlimited
limits-unit-kb = KB/s
limits-unit-mb = MB/s

# The amount field of a speed limit.
limits-not-a-number = Enter a number, such as 5 or 1.5.

# The custom speed limit window.
limits-cancel = Cancel
limits-set-limit = Set limit
limits-custom-speed-limit = Custom speed limit
limits-speed-limit = Speed limit
limits-custom = Custom

# $label (label) The field's name, as shown to the person.
limits-amount-label = { $label }, amount
limits-unit-label = { $label }, unit

# A limit the person set, as the status bar shows it.
# $rate (speed) The limit, as formatted.
limits-speed-limit-status = Speed limit: { $rate }

# A refused speed limit, by why.
# $min (speed) The smallest limit the engine takes. $max (speed) The largest.
limits-out-of-range = Enter a speed from { $min } to { $max }.
limits-preset-out-of-range = Each preset must be from { $min } to { $max }.
# $max (number) How many presets there can be.
limits-too-many-presets = Keep at most { $max } presets.
limits-not-a-rate = Enter a speed such as 5 or 500k.
limits-preset-not-a-rate = Enter a preset such as 5 or 500k.

# A request to set a speed limit that the engine refused.
# $reason (the engine's reason) Without its closing period: the message ends the sentence.
limits-set-failed = Bitwire couldn't set the speed limit: { $reason }.
