## The Checksum field and published checksums (FEATURES §5 "Add dialog", "Checksum").

checksum-label = Checksum

# The placeholder for the checksum input.
checksum-placeholder = Optional: algorithm:hex, or a bare hex digest

# A typed checksum that is not recognized.
checksum-malformed = Not a recognized checksum (MD5, SHA-1, SHA-256, SHA-512, BLAKE3).

# A bare digest as long as SHA-256's, which only its prefix tells apart from BLAKE3.
checksum-bare-sha256 = SHA-256 (for BLAKE3, write blake3: before it)

# $name (checksum name) The algorithm, or "Checksum" when the algorithm is unknown.
# $file (file name) The published checksum's file.
checksum-published = { $name } from { $file }
