//! Disk images for tests that need a volume of their own, on macOS.

use std::process::Command;

/// A disk image attached for the life of the value.
pub struct Volume {
    mountpoint: tempfile::TempDir,
    _image: tempfile::TempDir,
}

impl Volume {
    /// A 16 MiB volume formatted as `format`, such as `ExFAT` or `APFS`.
    pub fn attach(format: &str) -> Self {
        let image = tempfile::tempdir().expect("temp dir");
        let mountpoint = tempfile::tempdir().expect("temp dir");
        let file = image.path().join("volume.dmg");
        let mut create = Command::new("hdiutil");
        create.args([
            "create", "-quiet", "-size", "16m", "-fs", format, "-volname", "BWTEST",
        ]);
        succeed(create.arg(&file));
        let mut attach = Command::new("hdiutil");
        attach.args(["attach", "-quiet", "-nobrowse", "-mountpoint"]);
        succeed(attach.arg(mountpoint.path()).arg(&file));
        Self {
            mountpoint,
            _image: image,
        }
    }

    pub fn path(&self) -> &std::path::Path {
        self.mountpoint.path()
    }
}

impl Drop for Volume {
    fn drop(&mut self) {
        let mut detach = Command::new("hdiutil");
        detach
            .args(["detach", "-quiet", "-force"])
            .arg(self.mountpoint.path());
        // A failed detach only leaves the image attached until reboot.
        let _ = detach.status();
    }
}

fn succeed(command: &mut Command) {
    let status = command.status().expect("run hdiutil");
    assert!(status.success(), "{command:?} failed");
}
