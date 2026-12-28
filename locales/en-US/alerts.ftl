## Toasts for a copied link and for shell failures (FEATURES F-1.2).

# A toast for one copied link.
# $filename (file name) The copied file's name. $host (host name) Where it came from.
alerts-copied-link = Copied link: { $filename } · { $host }
# A toast for more than one copied link.
# $count (number) How many links were copied.
alerts-copied-links = { $count ->
    [one] Copied { $count } link
   *[other] Copied { $count } links
}

# The clipboard was offered a link, and the person chose Download.
alerts-download = Download

# $cause (the shell's reason) Without its closing period: the message ends the sentence.
alerts-clipboard-unreadable = Bitwire can't read the clipboard: { $cause }
# $cause (the shell's reason) Without its closing period: the message ends the sentence.
alerts-notification-failed = Bitwire couldn't show a notification: { $cause }
