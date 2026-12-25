use bw_integrate::login_item::Names;

#[test]
fn a_debug_build_goes_by_its_own_names() {
    let release = Names::of("Bitwire", false);
    let debug = Names::of("Bitwire", true);

    assert_eq!(
        (release.shown.as_str(), release.file.as_str()),
        ("Bitwire", "bitwire.desktop")
    );
    assert_eq!(
        (debug.shown.as_str(), debug.file.as_str()),
        ("Bitwire (dev)", "bitwire-dev.desktop")
    );
}
