//! Bitwire's place in the operating system, outside its own folders: the
//! login item (ARCHITECTURE §10.1). Each system's item is built over a small
//! port of files, registry values, or a system service, so the rules are
//! tested on every system with a fake and the system calls stay thin.

pub mod login_item;
