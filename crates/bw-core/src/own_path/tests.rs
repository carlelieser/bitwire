use std::path::{MAIN_SEPARATOR, PathBuf};

use super::{Form, Home, Roots, Style, in_full, in_home};
use crate::location::{Surroundings, locate};
use crate::paths::{self, Endpoint};

/// The comparison is a pure function of the style, so every style is
/// tested on every platform (A-123 R5).
mod comparison {
    use super::*;

    #[test]
    fn a_folder_in_home_is_written_from_a_tilde() {
        assert_eq!(
            in_home("/home/al/x", "/home/al", Style::Linux).as_deref(),
            Some("~/x")
        );
    }

    #[test]
    fn the_home_folder_itself_is_a_tilde() {
        assert_eq!(
            in_home("/home/al", "/home/al/", Style::Linux).as_deref(),
            Some("~")
        );
    }

    #[test]
    fn a_folder_outside_home_is_not_rewritten() {
        assert_eq!(in_home("/srv/bitwire", "/home/al", Style::Linux), None);
    }

    #[test]
    fn a_home_that_is_a_prefix_only_by_letters_is_not_rewritten() {
        assert_eq!(in_home("/home/alice/x", "/home/al", Style::Linux), None);
        assert_eq!(in_home(r"C:\Users\alice\x", r"C:\Users\al", Style::Windows), None);
    }

    #[test]
    fn a_relative_path_is_not_in_an_absolute_home() {
        assert_eq!(in_home("home/al/x", "/home/al", Style::Linux), None);
        assert_eq!(in_home(r"Users\al\x", r"C:\Users\al", Style::Windows), None);
    }

    #[test]
    fn a_root_is_no_home() {
        assert_eq!(in_home("/x", "/", Style::Linux), None);
        assert_eq!(in_home(r"\x", "\\", Style::Windows), None);
    }

    #[test]
    fn linux_tells_cases_apart() {
        assert_eq!(in_home("/home/Al/x", "/home/al", Style::Linux), None);
    }

    #[test]
    fn macos_matches_any_case() {
        assert_eq!(
            in_home("/Users/AL/x", "/Users/al", Style::MacOs).as_deref(),
            Some("~/x")
        );
    }

    #[test]
    fn a_windows_profile_is_written_as_its_variable() {
        let shown = in_home(r"C:\Users\al\Bitwire\data", r"C:\Users\al", Style::Windows);
        assert_eq!(shown.as_deref(), Some(r"%USERPROFILE%\Bitwire\data"));
    }

    #[test]
    fn windows_matches_any_case_and_either_separator() {
        let shown = in_home("c:/users/AL/x", r"C:\Users\al", Style::Windows);
        assert_eq!(shown.as_deref(), Some(r"%USERPROFILE%\x"));
    }

    #[test]
    fn a_unc_profile_matches_only_a_unc_path() {
        let home = r"\\server\share\Users\al";
        let shown = in_home(r"\\server\share\Users\al\x", home, Style::Windows);
        assert_eq!(shown.as_deref(), Some(r"%USERPROFILE%\x"));
        assert_eq!(in_home(r"\server\share\Users\al\x", home, Style::Windows), None);
    }

    #[test]
    fn another_drive_is_not_the_profile() {
        assert_eq!(in_home(r"D:\Users\al\x", r"C:\Users\al", Style::Windows), None);
    }
}

/// An absolute home on this platform, and roots in it.
fn in_temp_home() -> (PathBuf, Roots) {
    let home = std::env::temp_dir().join("h0me-of-al");
    let data = home.join("x");
    let location = locate(&Surroundings::default(), Some(&data)).expect("a location");
    (home.clone(), Roots::new(&location, Home::new(Some(home))))
}

fn mark() -> &'static str {
    Style::HOST.mark()
}

#[test]
fn an_own_path_is_logged_from_the_home_mark_and_shown_in_full() {
    let (home, roots) = in_temp_home();
    let database = roots.data().join(paths::DATABASE);

    let logged = format!("{mark}{MAIN_SEPARATOR}x{MAIN_SEPARATOR}bitwire.db", mark = mark());
    assert_eq!(database.to_string(), logged);
    assert_eq!(database.shown(Form::Logged).to_string(), logged);
    assert_eq!(database.full(), home.join("x").join("bitwire.db"));
    let full = home.join("x").join("bitwire.db").display().to_string();
    assert_eq!(database.shown(Form::Full).to_string(), full);
    let record = format!(
        "{mark}{MAIN_SEPARATOR}x{MAIN_SEPARATOR}rpc.endpoint",
        mark = mark()
    );
    assert_eq!(
        roots.endpoint().to_string(),
        format!("the endpoint {record} records")
    );
}

/// A pipe's name and a runtime socket's are a hash of the data folder's
/// path, so of the account name (A-141): the log names the record.
#[test]
fn the_endpoint_is_logged_by_its_record_never_its_hashed_name() {
    const HASH: &str = "0123456789abcdef";
    let home = std::env::temp_dir().join("h0me-of-al");
    let pipe = Endpoint::Pipe(format!(r"\\.\pipe\bitwire-{HASH}"));
    let socket = Endpoint::Socket(home.join("run").join("bitwire").join(format!("rpc-{HASH}.sock")));

    for endpoint in [pipe, socket] {
        let surroundings = Surroundings {
            listening: Some(endpoint),
            ..Surroundings::default()
        };
        let location = locate(&surroundings, Some(&home.join("x"))).expect("a location");
        let roots = Roots::new(&location, Home::new(Some(home.clone())));

        for logged in [
            roots.endpoint().to_string(),
            roots.endpoint().shown(Form::Logged).to_string(),
            format!("{:?}", roots.endpoint()),
            format!("{roots:?}"),
        ] {
            assert!(!logged.contains(HASH), "the log names the endpoint: {logged}");
            assert!(logged.contains(paths::ENDPOINT_RECORD), "{logged}");
        }
        let full = roots.endpoint().shown(Form::Full).to_string();
        assert!(full.contains(HASH), "stderr names the endpoint in full: {full}");
    }
}

/// A path under the endpoint would carry its hashed name into the log.
#[test]
#[should_panic(expected = "nothing is joined on the endpoint")]
fn nothing_is_joined_on_the_endpoint() {
    let (_home, roots) = in_temp_home();

    let _ = roots.endpoint().join(paths::DATABASE);
}

#[test]
fn debug_names_no_home_either() {
    let (home, roots) = in_temp_home();
    let home_text = home.display().to_string();

    for debugged in [
        format!("{:?}", roots.data()),
        format!("{roots:?}"),
        format!("{:?}", Home::new(Some(home))),
    ] {
        assert!(!debugged.contains(&home_text), "{debugged}");
    }
}

#[test]
fn without_a_home_every_path_is_written_as_it_is() {
    let data = PathBuf::from("relative").join("x");
    let location = locate(&Surroundings::default(), Some(&data)).expect("a location");
    let roots = Roots::new(&location, Home::new(Some(PathBuf::from("relative"))));

    assert_eq!(roots.data().to_string(), data.display().to_string());
}

/// The engine names its data folder by its resolved path (ARCHITECTURE
/// §9.1): a home given through a link is told by its resolved path too.
#[test]
fn a_folder_in_the_resolved_home_is_logged_from_the_home_mark() {
    let given = std::env::temp_dir().join("h0me-of-al");
    let resolved = std::env::temp_dir().join("real").join("h0me-of-al");
    let location = locate(&Surroundings::default(), Some(&resolved.join("x"))).expect("a location");
    let home = || Home::new(Some(given.clone()));

    let unresolved = Roots::new(&location, home());
    let told = Roots::new(&location, home().resolved_by(|_| Some(resolved.clone())));

    assert_eq!(
        unresolved.data().to_string(),
        resolved.join("x").display().to_string()
    );
    assert_eq!(told.data().to_string(), format!("{}{MAIN_SEPARATOR}x", mark()));
    let given_too = Roots::new(
        &locate(&Surroundings::default(), Some(&given.join("x"))).expect("a location"),
        home().resolved_by(|_| Some(resolved.clone())),
    );
    assert_eq!(
        given_too.data().to_string(),
        format!("{}{MAIN_SEPARATOR}x", mark())
    );
}

/// Off a terminal stderr names no path at all (A-140): each own path by
/// its folder's role, which the client that started the engine writes in
/// full again with the folders it asked for.
#[test]
fn a_line_with_no_path_names_each_folder_by_its_role_and_a_client_fills_it_in() {
    let home = std::env::temp_dir().join("h0me-of-al");
    let (data, config) = (home.join("x"), home.join("settings"));
    let surroundings = Surroundings {
        config_dir: Some(config.clone()),
        ..Surroundings::default()
    };
    let roots = Roots::new(
        &locate(&surroundings, Some(&data)).expect("a location"),
        Home::new(Some(home.clone())),
    );
    let unnamed = |path: &super::OwnPath| path.shown(Form::Unnamed).to_string();

    let lines = [
        unnamed(&roots.data()),
        unnamed(&roots.data().join(paths::DATABASE)),
        unnamed(&roots.config().join(paths::CONFIG_FILE)),
        unnamed(&roots.endpoint()),
    ];

    assert_eq!(
        lines,
        [
            "the data folder",
            "bitwire.db in the data folder",
            "config.toml in the config folder",
            "the endpoint rpc.endpoint in the data folder records",
        ]
    );
    let full = |line: &str| in_full(line, &data, &config);
    assert_eq!(full(&lines[0]), data.display().to_string());
    assert_eq!(full(&lines[1]), data.join("bitwire.db").display().to_string());
    assert_eq!(
        full(&format!("invalid settings: {}: line 2", lines[2])),
        format!(
            "invalid settings: {}: line 2",
            config.join("config.toml").display()
        )
    );
    assert_eq!(
        full(&lines[3]),
        format!("the endpoint {} records", data.join("rpc.endpoint").display())
    );
}

#[test]
fn a_config_folder_that_is_the_data_folder_is_named_as_the_data_folder() {
    let (_home, roots) = in_temp_home();

    let unnamed = roots
        .config()
        .join(paths::CONFIG_FILE)
        .shown(Form::Unnamed)
        .to_string();

    assert_eq!(unnamed, "config.toml in the data folder");
}
