use xtask::feed::{Package, channels, feed};

fn package(name: &str) -> Package {
    Package {
        name: name.to_owned(),
        signature: format!("signature of {name}\n"),
    }
}

#[test]
fn names_every_platform_the_release_workflow_builds() {
    let names = [
        ("Bitwire_0.1.0_aarch64.app.tar.gz", "darwin-aarch64-app"),
        ("Bitwire_0.1.0_x64.app.tar.gz", "darwin-x86_64-app"),
        ("Bitwire_0.1.0_x64-setup.exe", "windows-x86_64-nsis"),
        ("Bitwire_0.1.0_arm64-setup.exe", "windows-aarch64-nsis"),
        ("Bitwire_0.1.0_x64_en-US.msi", "windows-x86_64-msi"),
        ("Bitwire_0.1.0_amd64.AppImage", "linux-x86_64-appimage"),
        ("Bitwire_0.1.0_aarch64.AppImage", "linux-aarch64-appimage"),
        ("Bitwire_0.1.0_amd64.deb", "linux-x86_64-deb"),
        ("Bitwire_0.1.0_arm64.deb", "linux-aarch64-deb"),
        ("Bitwire-0.1.0-1.x86_64.rpm", "linux-x86_64-rpm"),
        ("Bitwire-0.1.0-1.aarch64.rpm", "linux-aarch64-rpm"),
    ];
    let packages: Vec<_> = names.iter().map(|(name, _)| package(name)).collect();

    let feed = feed("0.1.0", "https://example.org/v0.1.0", &packages, None).expect("feed");

    assert_eq!(feed["version"], "0.1.0");
    let platforms = feed["platforms"].as_object().expect("platforms");
    assert_eq!(platforms.len(), names.len());
    for (name, platform) in names {
        let entry = &platforms[platform];
        assert_eq!(entry["url"], format!("https://example.org/v0.1.0/{name}"));
        assert_eq!(entry["signature"], format!("signature of {name}"));
    }
}

#[test]
fn refuses_packages_it_cannot_place() {
    let url = "https://example.org";

    assert!(feed("0.1.0", url, &[package("Bitwire.app.tar.gz")], None).is_err());
    assert!(feed("0.1.0", url, &[package("Bitwire_x64.dmg")], None).is_err());
    assert!(feed("0.1.0", url, &[package("a_x64.msi"), package("b_x64.msi")], None).is_err());
    assert!(feed("0.1.0", url, &[], None).is_err());
}

#[test]
fn a_stable_release_reaches_beta_but_not_the_other_way() {
    assert_eq!(channels("0.1.0"), ["stable", "beta"]);
    assert_eq!(channels("0.1.0+build-7"), ["stable", "beta"]);
    assert_eq!(channels("0.1.0-1"), ["beta"]);
}

#[test]
fn includes_notes_when_given_and_omits_them_when_absent() {
    let packages = [package("Bitwire_0.1.0_aarch64.app.tar.gz")];
    let with_notes = feed("0.1.0", "https://example.org/v0.1.0", &packages, Some("  Faster.\n")).expect("feed with notes");
    assert_eq!(with_notes["notes"], "Faster.");
    let without = feed("0.1.0", "https://example.org/v0.1.0", &packages, None).expect("feed without notes");
    assert!(without.get("notes").is_none());
    let blank = feed("0.1.0", "https://example.org/v0.1.0", &packages, Some("  \n")).expect("feed with blank notes");
    assert!(blank.get("notes").is_none());
}
