//! Reading the kernel's mount table and udev's label links, as text and
//! paths passed in so tests can feed any machine's.

use std::path::{Path, PathBuf};

/// A mounted filesystem from `/proc/self/mounts`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Mount {
    pub device: PathBuf,
    pub point: PathBuf,
}

/// The deepest mount in `table` that holds `folder`.
pub(super) fn holding(table: &str, folder: &Path) -> Option<Mount> {
    table
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            Some(Mount {
                device: PathBuf::from(unescape_mount(fields.next()?)),
                point: PathBuf::from(unescape_mount(fields.next()?)),
            })
        })
        .filter(|mount| folder.starts_with(&mount.point))
        .max_by_key(|mount| mount.point.components().count())
}

/// The kernel writes a space, tab, newline, or backslash in a mount table
/// field as a backslash and three octal digits.
fn unescape_mount(field: &str) -> String {
    let mut out = String::with_capacity(field.len());
    let mut rest = field;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        let digits = rest
            .get(at + 1..at + 4)
            .and_then(|code| u8::from_str_radix(code, 8).ok());
        match digits {
            Some(byte) => {
                out.push(char::from(byte));
                rest = &rest[at + 4..];
            }
            None => {
                out.push('\\');
                rest = &rest[at + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// udev writes a label's unsafe characters in its link name as `\xNN`.
pub(super) fn unescape_label(name: &str) -> String {
    let mut bytes = Vec::with_capacity(name.len());
    let mut rest = name.as_bytes();
    while let Some((&first, tail)) = rest.split_first() {
        let escaped = (first == b'\\' && tail.first() == Some(&b'x'))
            .then(|| tail.get(1..3).and_then(hex_byte))
            .flatten();
        match escaped {
            Some(byte) => {
                bytes.push(byte);
                rest = &tail[3..];
            }
            None => {
                bytes.push(first);
                rest = tail;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn hex_byte(digits: &[u8]) -> Option<u8> {
    u8::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()
}

/// The label of `device`, from udev's `/dev/disk/by-label` links as
/// `(link name, device the link points at)`.
pub(super) fn label_of(device: &Path, links: &[(String, PathBuf)]) -> Option<String> {
    links
        .iter()
        .find(|(_, target)| target == device)
        .map(|(name, _)| unescape_label(name))
        .filter(|label| !label.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "\
/dev/sda2 / ext4 rw 0 0
proc /proc proc rw 0 0
/dev/sdb1 /mnt/data ext4 rw 0 0
/dev/sdc1 /mnt/data2 vfat rw 0 0
/dev/sdd1 /media/me/My\\040Disk exfat rw 0 0
/dev/mapper/vg-home /home ext4 rw 0 0
";

    fn point_of(folder: &str) -> PathBuf {
        holding(TABLE, Path::new(folder)).expect("a mount holds it").point
    }

    #[test]
    fn the_deepest_mount_holds_a_folder() {
        assert_eq!(point_of("/mnt/data/movies/new"), Path::new("/mnt/data"));
        assert_eq!(point_of("/home/me/Downloads"), Path::new("/home"));
        assert_eq!(point_of("/tmp"), Path::new("/"));
    }

    #[test]
    fn a_mount_point_is_matched_by_whole_components() {
        assert_eq!(point_of("/mnt/data2/x"), Path::new("/mnt/data2"));
        assert_eq!(point_of("/mnt/database"), Path::new("/"));
    }

    #[test]
    fn escaped_spaces_in_a_mount_point_are_read_back() {
        let mount = holding(TABLE, Path::new("/media/me/My Disk/files")).expect("mounted");

        assert_eq!(mount.point, Path::new("/media/me/My Disk"));
        assert_eq!(mount.device, Path::new("/dev/sdd1"));
    }

    #[test]
    fn a_table_with_no_mount_above_a_folder_holds_nothing() {
        assert_eq!(holding("", Path::new("/x")), None);
        assert_eq!(
            holding("/dev/sdb1 /mnt/data ext4 rw 0 0", Path::new("/other")),
            None
        );
    }

    #[test]
    fn unescaping_handles_backslashes_and_leaves_other_text_alone() {
        assert_eq!(unescape_mount("a\\134b\\011c"), "a\\b\tc");
        assert_eq!(unescape_mount("plain\\zz"), "plain\\zz");
        assert_eq!(unescape_mount("end\\04"), "end\\04");
    }

    #[test]
    fn a_label_is_found_by_the_device_its_link_points_at() {
        let links = vec![
            ("Backups".to_owned(), PathBuf::from("/dev/sdb1")),
            ("My\\x20Disk".to_owned(), PathBuf::from("/dev/sdd1")),
        ];

        assert_eq!(
            label_of(Path::new("/dev/sdd1"), &links).as_deref(),
            Some("My Disk")
        );
        assert_eq!(
            label_of(Path::new("/dev/sdb1"), &links).as_deref(),
            Some("Backups")
        );
        assert_eq!(label_of(Path::new("/dev/sda2"), &links), None);
    }

    #[test]
    fn udev_escapes_decode_to_utf8() {
        assert_eq!(unescape_label("Caf\\xc3\\xa9"), "Café");
        assert_eq!(unescape_label("odd\\x"), "odd\\x");
        assert_eq!(unescape_label("odd\\xZZ"), "odd\\xZZ");
    }
}
