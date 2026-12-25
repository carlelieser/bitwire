//! Each start line goes three ways (A-123, A-140). The log's copy, its
//! `Display`, writes the home folder as `~`; the terminal's
//! (`OwnLine::terminal`) writes each own path in full; and a stderr that
//! is no terminal, and the refusal a client reads, name each by its
//! folder's role, with no path. None quotes `config.toml`, whose content
//! is the person's.

use std::io;
use std::path::Path;
use std::sync::Arc;

use bw_core::exit::Refusal;
use bw_core::location::{Surroundings, locate};
use bw_core::own_path::{Home, OwnLine};
use bw_core::paths::{self, Endpoint};
use bw_engine::{Engine, EngineConfig, Listening, NoPolicy, OldConfig, StartError};

const SENTINEL: &str = "S3NT1NEL";

fn config_in(home: &Path) -> EngineConfig {
    let surroundings = Surroundings {
        config_dir: Some(home.join("config")),
        ..Surroundings::default()
    };
    let location = locate(&surroundings, Some(&home.join("data"))).expect("a location");
    EngineConfig::for_home(location, Home::new(Some(home.to_path_buf()))).with_policy(Arc::new(NoPolicy))
}

/// The log's copy names no home folder; the terminal's names `full`; a
/// stderr that is no terminal names neither.
fn assert_two_forms(line: &dyn LineOf, home: &Path, full: &Path) {
    let (logged, shown, unnamed) = (line.logged(), line.shown(), line.unnamed());
    let home = home.display().to_string();
    assert!(!logged.contains(&home), "the log names the home folder: {logged}");
    assert!(shown.contains(&full.display().to_string()), "{shown}");
    assert!(!unnamed.contains(&home), "no terminal, yet a path: {unnamed}");
    assert!(!unnamed.contains('~'), "no terminal, yet a path: {unnamed}");
}

trait LineOf {
    fn logged(&self) -> String;
    fn shown(&self) -> String;
    fn unnamed(&self) -> String;
}

impl<T: OwnLine + std::fmt::Display> LineOf for T {
    fn logged(&self) -> String {
        self.to_string()
    }

    fn shown(&self) -> String {
        self.terminal().to_string()
    }

    fn unnamed(&self) -> String {
        self.on_stderr(false).to_string()
    }
}

#[test]
fn a_held_folder_is_logged_from_the_home_folder_and_shown_in_full() {
    let home = tempfile::tempdir().expect("home");
    let config = config_in(home.path());
    let error = StartError::AlreadyRunning(config.roots().data());

    assert_two_forms(&error, home.path(), config.data_dir());
    let refused = error.refused();
    assert_eq!(
        refused.reason, "another engine is already running with the data folder",
        "the marked line names the folder by its role (A-140)"
    );
    assert_eq!(refused.kind, Some(Refusal::AlreadyRunning));
}

#[test]
fn where_the_engine_listens_is_logged_from_the_home_folder_and_shown_in_full() {
    let home = tempfile::tempdir().expect("home");
    let config = config_in(home.path());
    let socket = config.roots().endpoint().full().to_path_buf();
    let listening = Listening::of(&config);

    assert_two_forms(&listening, home.path(), &socket);
    let logged = listening.to_string();
    let name = socket.file_name().expect("a name").to_string_lossy();
    assert!(
        !logged.contains(name.as_ref()),
        "the log names the endpoint: {logged}"
    );
    assert!(logged.contains(paths::ENDPOINT_RECORD), "{logged}");
}

/// A pipe's name and a runtime socket's are a hash of the data folder's
/// path (A-141): a start that cannot listen names the endpoint's record in
/// the log, and the endpoint in full on stderr.
#[test]
fn a_start_that_cannot_listen_is_logged_by_the_endpoints_record() {
    const HASH: &str = "0123456789abcdef";
    let home = tempfile::tempdir().expect("home");
    let pipe = Endpoint::Pipe(format!(r"\\.\pipe\bitwire-{HASH}"));
    let run = home.path().join("run").join("bitwire");
    let socket = Endpoint::Socket(run.join(format!("rpc-{HASH}.sock")));

    for endpoint in [pipe, socket] {
        let surroundings = Surroundings {
            listening: Some(endpoint),
            ..Surroundings::default()
        };
        let location = locate(&surroundings, Some(&home.path().join("data"))).expect("a location");
        let mut config = EngineConfig::for_home(location, Home::new(Some(home.path().to_path_buf())));
        config.settings_flags = vec![("storage.default_dir".to_owned(), format!("/{HASH}/Videos"))];
        let error = StartError::Io {
            action: "listen on",
            path: config.roots().endpoint(),
            source: io::Error::from(io::ErrorKind::PermissionDenied),
        };

        for logged in [error.to_string(), format!("{error:?}"), format!("{config:?}")] {
            assert!(!logged.contains(HASH), "a log form holds the hash: {logged}");
        }
        assert!(error.to_string().contains(paths::ENDPOINT_RECORD), "{error}");
        assert!(
            format!("{config:?}").contains("storage.default_dir"),
            "{config:?}"
        );
        let shown = error.terminal().to_string();
        assert!(shown.contains(HASH), "stderr names the endpoint in full: {shown}");
    }
}

#[test]
fn an_unread_config_file_is_logged_from_the_home_folder_and_shown_in_full() {
    let home = tempfile::tempdir().expect("home");
    let config = config_in(home.path());
    std::fs::create_dir_all(config.data_dir()).expect("data folder");
    let old = paths::config_file(config.data_dir());
    std::fs::write(&old, "").expect("old config.toml");

    let notice = OldConfig::of(&config).expect("a notice");

    assert_two_forms(&notice, home.path(), &old);
    assert_two_forms(&notice, home.path(), &paths::config_file(config.config_dir()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_config_file_that_is_not_toml_is_named_by_line_and_column_never_quoted() {
    let home = tempfile::tempdir().expect("home");
    let config = config_in(home.path());
    let file = paths::config_file(config.config_dir());
    std::fs::create_dir_all(config.config_dir()).expect("config folder");
    std::fs::write(&file, format!("[connections]\nper_job = {SENTINEL} {SENTINEL}\n")).expect("config.toml");

    let error = Engine::start(config).await.err().expect("the file is refused");
    let refused = error.refused();

    assert_two_forms(&error, home.path(), &file);
    for line in [error.to_string(), error.terminal().to_string()] {
        assert!(!line.contains(SENTINEL), "the file is quoted: {line}");
        assert!(line.contains("config.toml: line 2, column "), "{line}");
    }
    let marked = refused.line();
    assert!(!marked.contains(SENTINEL), "the file is quoted: {marked}");
    assert!(
        marked.contains(&format!("{BY_FOLDER}: line 2, column ")),
        "{marked}"
    );
    assert_eq!(refused.kind, Some(Refusal::InvalidConfigFile));
}

/// `config.toml` in the marked line's reason, which names no path: the
/// client names the folder it asked for in its place (A-140).
const BY_FOLDER: &str = "config.toml in the config folder";

/// Older toml lines quoted a key in their messages: a secret typed where a
/// key goes is quoted by none of the refusal's forms.
#[tokio::test(flavor = "multi_thread")]
async fn a_secret_where_a_key_goes_in_the_config_file_is_never_quoted() {
    for (text, line) in [
        (format!("[connections]\n{SENTINEL}\n"), 2),
        (format!("[connections]\n{SENTINEL} = 1\n{SENTINEL} = 2\n"), 3),
        (format!("[connections]\npass {SENTINEL} = 1\n"), 2),
    ] {
        let home = tempfile::tempdir().expect("home");
        let config = config_in(home.path());
        std::fs::create_dir_all(config.config_dir()).expect("config folder");
        std::fs::write(paths::config_file(config.config_dir()), &text).expect("config.toml");

        let error = Engine::start(config).await.err().expect("the file is refused");

        let at = format!("config.toml: line {line}, column ");
        for shown in [
            error.to_string(),
            format!("{error:?}"),
            error.terminal().to_string(),
        ] {
            assert!(!shown.contains(SENTINEL), "the key is quoted: {shown}");
            assert!(shown.contains(&at), "{shown}");
        }
        assert!(!error.refused().line().contains(SENTINEL), "{text}");
    }
}

/// A value `config.toml` holds is the person's: its refusal names the key,
/// its line and column, and the rule, never the value (A-123 R2).
#[tokio::test(flavor = "multi_thread")]
async fn a_refused_value_in_the_config_file_is_named_by_key_line_and_column_never_quoted() {
    let home = tempfile::tempdir().expect("home");
    let config = config_in(home.path());
    let file = paths::config_file(config.config_dir());
    std::fs::create_dir_all(config.config_dir()).expect("config folder");
    let text = format!("[tls]\ninsecure_hosts = [\"{SENTINEL}.example\", \"*.{SENTINEL}.example\"]\n");
    std::fs::write(&file, text).expect("config.toml");

    let error = Engine::start(config).await.err().expect("the value is refused");
    let refused = error.refused();

    assert_two_forms(&error, home.path(), &file);
    let named = "line 2, column 1: tls.insecure_hosts entry 2 is a wildcard";
    for line in [error.to_string(), error.terminal().to_string()] {
        assert!(!line.contains(SENTINEL), "the value is quoted: {line}");
        assert!(line.contains(&format!("config.toml: {named}")), "{line}");
    }
    let marked = refused.line();
    assert!(!marked.contains(SENTINEL), "the value is quoted: {marked}");
    assert!(marked.contains(&format!("{BY_FOLDER}: {named}")), "{marked}");
    assert_eq!(refused.kind, Some(Refusal::InvalidConfigFile));
}
