use std::path::{Path, PathBuf};

use super::{Home, OwnPath};
use crate::location::Location;
use crate::paths::{self, Endpoint};

fn data_at(path: &str) -> Location {
    Location {
        data: PathBuf::from(path),
        config: PathBuf::from(path),
        endpoint: Endpoint::Socket(Path::new(path).join("engine.sock")),
    }
}

fn shown(home: &str, data: &str) -> String {
    let home = Home::new(Some(PathBuf::from(home)));
    OwnPath::data(&data_at(data), &home).to_string()
}

#[cfg(unix)]
#[test]
fn a_folder_in_home_is_written_from_a_tilde() {
    assert_eq!(shown("/home/al", "/home/al/x"), "~/x");
}

#[cfg(unix)]
#[test]
fn the_home_folder_itself_is_a_tilde() {
    assert_eq!(shown("/home/al", "/home/al"), "~");
}

#[cfg(unix)]
#[test]
fn a_folder_outside_home_is_written_as_it_is() {
    assert_eq!(shown("/home/al", "/srv/bitwire"), "/srv/bitwire");
}

#[cfg(unix)]
#[test]
fn a_home_that_is_a_prefix_only_by_letters_is_not_rewritten() {
    assert_eq!(shown("/home/al", "/home/alice/x"), "/home/alice/x");
}

#[cfg(windows)]
#[test]
fn a_folder_in_home_is_written_from_the_profile_variable() {
    assert_eq!(shown(r"C:\Users\al", r"C:\Users\al\x"), r"%USERPROFILE%\x");
}

#[cfg(windows)]
#[test]
fn a_profile_that_is_a_prefix_only_by_letters_is_not_rewritten() {
    assert_eq!(shown(r"C:\Users\al", r"C:\Users\alice\x"), r"C:\Users\alice\x");
}

#[cfg(unix)]
#[test]
fn a_derived_path_and_the_endpoint_keep_the_rewrite_and_full_keeps_the_path() {
    let home = Home::new(Some(PathBuf::from("/home/al")));
    let location = data_at("/home/al/x");
    let database = OwnPath::data(&location, &home).derived(paths::database);

    assert_eq!(database.to_string(), "~/x/bitwire.db");
    assert_eq!(database.full(), Path::new("/home/al/x/bitwire.db"));
    assert_eq!(OwnPath::endpoint(&location, &home).to_string(), "~/x/engine.sock");
}

#[test]
fn without_a_home_every_path_is_written_as_it_is() {
    let location = data_at("relative/x");
    let home = Home::new(Some(PathBuf::from("relative")));

    assert_eq!(
        OwnPath::data(&location, &home).to_string(),
        Path::new("relative/x").display().to_string()
    );
}
