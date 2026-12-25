use bw_core::api::RefusedRule;
use bw_core::locator::{LocatorErrorKind, LocatorRule, check_local};
use bw_core::ports::DriveKind;
use bw_testkit::fakes::FakeDrives;
use url::Url;

/// `Z:` is mapped from another machine, `Q:` is a letter the system
/// cannot place, and every other drive is on this one.
fn drives() -> FakeDrives {
    FakeDrives::default()
        .with('Z', DriveKind::Remote)
        .with('Q', DriveKind::Unknown)
}

/// The inputs of `inputs` that `check_local` refuses as a network path.
fn refused<'a>(inputs: &[&'a str]) -> Vec<&'a str> {
    let drives = drives();
    inputs
        .iter()
        .copied()
        .filter(|input| {
            check_local(input, &drives).is_err_and(|error| error.kind == LocatorErrorKind::NetworkPath)
        })
        .collect()
}

#[test]
fn a_unc_path_in_either_slash_is_a_network_path() {
    let inputs = [
        r"\\server\share\a.torrent",
        "//server/share/a.torrent",
        r"\/server\share\a.torrent",
        r"/\server/share/a.torrent",
        r"  \\SERVER\Share\a.torrent ",
        r"\\192.168.1.5\c$\a.torrent",
    ];

    assert_eq!(refused(&inputs), inputs);
}

#[test]
fn a_device_path_to_unc_or_any_other_namespace_is_a_network_path() {
    let inputs = [
        r"\\?\UNC\server\share\a.torrent",
        r"\\?\unc\server\share\a.torrent",
        r"\\?\Unc\server\share\a.torrent",
        "//?/UNC/server/share/a.torrent",
        r"\\.\UNC\server\share\a.torrent",
        r"\\?\GLOBALROOT\Device\Mup\server\share\a.torrent",
    ];

    assert_eq!(refused(&inputs), inputs);
}

#[test]
fn a_file_url_with_another_host_or_a_unc_path_is_a_network_path() {
    let inputs = [
        "file://server/share/a.torrent",
        "FILE://Server/share/a.torrent",
        "file:///%5C%5Cserver%5Cshare%5Ca.torrent",
    ];

    assert_eq!(refused(&inputs), inputs);
}

#[test]
fn a_path_on_a_remote_or_unplaced_drive_is_a_network_path() {
    let inputs = [
        r"Z:\a.torrent",
        "z:/a.torrent",
        r"\\?\Z:\a.torrent",
        r"\\.\z:\a.torrent",
        "file:///Z:/a.torrent",
        "file:///z|/a.torrent",
        "file://localhost/Z:/a.torrent",
        r"Q:\a.torrent",
    ];

    assert_eq!(refused(&inputs), inputs);
}

#[test]
fn a_local_path_or_file_url_is_not_a_network_path() {
    let inputs = [
        "/home/ann/a.torrent",
        r"C:\Users\ann\a.torrent",
        "c:/Users/ann/a.torrent",
        r"\\?\C:\Users\ann\a.torrent",
        "file:///home/ann/a.torrent",
        "file://localhost/home/ann/a.torrent",
        "file://LOCALHOST/home/ann/a.torrent",
        "file:///C:/Users/ann/a.torrent",
        "https://example.com/a.torrent",
        "magnet:?xt=urn:btih:c9e15763f722f23e98a29decdfae341b98d53056",
    ];

    assert_eq!(refused(&inputs), [] as [&str; 0]);
}

#[test]
fn a_device_path_that_is_not_verbatim_on_a_drive_is_a_network_path() {
    let inputs = [
        r"\\.\C:\..\UNC\evil\share\a.torrent",
        r"\\.\c:\..\unc\evil\share\a.torrent",
        "//./C:/../UNC/evil/share/a.torrent",
        "//./c:/../Unc/evil/share/a.torrent",
        "//?/C:/../UNC/evil/share/a.torrent",
        "//?/c:/../unc/evil/share/a.torrent",
        r"\\.\C:\..\Z:\a.torrent",
        r"\\.\c:\..\z:\a.torrent",
        r"\\.\C:\Users\ann\a.torrent",
        "//?/C:/Users/ann/a.torrent",
        r"\\?/C:\Users\ann\a.torrent",
        r"\/?\C:\Users\ann\a.torrent",
        r"\\?\C:",
        r"\\?\C:a.torrent",
        r"\\?\C:/Users/ann/a.torrent",
    ];

    assert_eq!(refused(&inputs), inputs);
}

#[test]
fn a_verbatim_path_with_a_dot_segment_is_a_network_path() {
    let inputs = [
        r"\\?\C:\..\UNC\evil\share\a.torrent",
        r"\\?\c:\..\unc\evil\share\a.torrent",
        r"\\?\C:\..\Z:\a.torrent",
        r"\\?\C:\Users\..\..\a.torrent",
        r"\\?\C:\.\a.torrent",
        r"\\?\C:\Users\ann\.",
    ];

    assert_eq!(refused(&inputs), inputs);
}

#[test]
fn an_nt_object_path_is_a_network_path() {
    let inputs = [
        r"\??\UNC\server\share\a.torrent",
        r"\??\unc\server\share\a.torrent",
        r"\??\C:\Users\ann\a.torrent",
        "/??/UNC/server/share/a.torrent",
    ];

    assert_eq!(refused(&inputs), inputs);
}

#[test]
fn a_file_url_naming_a_host_in_any_spelling_is_a_network_path() {
    let inputs = [
        r"file:/\server\share\a.torrent",
        r"file:\\server\share\a.torrent",
        "file://192.168.1.5/share/a.torrent",
        "file://[::1]/share/a.torrent",
        "file://%73erver/share/a.torrent",
        "file://localhost./share/a.torrent",
        "file:///%2F%2Fserver/share/a.torrent",
    ];

    assert_eq!(refused(&inputs), inputs);
}

#[test]
fn a_file_url_with_a_port_or_userinfo_is_a_network_path() {
    let inputs = [
        "file://server:445/share/a.torrent",
        "file://localhost:445/home/ann/a.torrent",
        "file://ann@server/share/a.torrent",
        "file://ann@localhost/home/ann/a.torrent",
        "FILE://ann@server/share/a.torrent",
    ];

    assert_eq!(refused(&inputs), inputs);
}

/// url 2.5.9 drops a file path's leading empty segments, so a third
/// slash after `file:` ends an empty host and the share's name is a
/// folder at the root of this machine.
#[test]
fn a_file_url_with_more_than_two_slashes_names_a_folder_at_the_root() {
    let inputs = [
        "file:////server/share/a.torrent",
        r"file:/\\server\share\a.torrent",
    ];
    let parsed = inputs.map(|input| {
        let url = Url::parse(input).expect("a file URL");
        (url.host_str().map(str::to_owned), url.path().to_owned())
    });

    let root_folder = (None, "/server/share/a.torrent".to_owned());
    assert_eq!(parsed, [root_folder.clone(), root_folder]);
    assert_eq!(refused(&inputs), [] as [&str; 0]);
}

#[test]
fn a_drive_relative_path_is_placed_by_its_drive() {
    let inputs = ["Z:share\\a.torrent", "Q:a.torrent", "C:share\\a.torrent"];

    assert_eq!(refused(&inputs), ["Z:share\\a.torrent", "Q:a.torrent"]);
}

#[test]
fn the_network_path_rule_has_its_wire_name() {
    let wire =
        serde_json::to_value(RefusedRule::from(LocatorRule::NetworkPath)).expect("the rule serializes");

    assert_eq!(wire, serde_json::json!({ "name": "networkPath" }));
}
