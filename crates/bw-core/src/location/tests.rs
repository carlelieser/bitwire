use super::*;

fn per_user() -> Surroundings {
    Surroundings {
        data_base: Some("/data".into()),
        config_base: Some("/config".into()),
        ..Surroundings::default()
    }
}

fn folders(location: Option<Location>) -> (PathBuf, PathBuf) {
    let location = location.expect("a location");
    (location.data, location.config)
}

#[test]
fn the_platform_folders_hold_data_and_config_apart() {
    let (data, config) = folders(locate(&per_user(), None));

    assert_eq!(data, paths::data_dir(Path::new("/data")));
    assert_eq!(config, paths::config_dir(Path::new("/config")));
}

#[test]
fn the_variable_moves_both_folders_into_it() {
    let moved = Surroundings {
        moved: Some("/moved".into()),
        ..per_user()
    };

    assert_eq!(folders(locate(&moved, None)), ("/moved".into(), "/moved".into()));
}

#[test]
fn a_data_dir_flag_wins_over_the_variable() {
    let everything = Surroundings {
        moved: Some("/moved".into()),
        ..per_user()
    };

    let located = folders(locate(&everything, Some(Path::new("/flag"))));

    assert_eq!(located, ("/flag".into(), "/flag".into()));
}

#[test]
fn a_config_dir_flag_moves_only_the_config_folder() {
    let flagged = Surroundings {
        config_dir: Some("/settings".into()),
        ..per_user()
    };

    let located = folders(locate(&flagged, Some(Path::new("/flag"))));

    assert_eq!(located, ("/flag".into(), "/settings".into()));
}

#[test]
fn an_endpoint_the_caller_names_wins_over_the_data_folders() {
    let elsewhere = Endpoint::Socket("/elsewhere/rpc.sock".into());
    let listening = Surroundings {
        listening: Some(elsewhere.clone()),
        ..per_user()
    };

    let location = locate(&listening, Some(Path::new("/flag"))).expect("a location");

    assert_eq!(location.endpoint, elsewhere);
    assert_eq!(location.data, Path::new("/flag"));
}

#[test]
fn without_a_platform_folder_there_is_no_location() {
    let no_config = Surroundings {
        config_base: None,
        ..per_user()
    };

    assert_eq!(locate(&no_config, None), None);
    assert!(locate(&Surroundings::default(), Some(Path::new("/flag"))).is_some());
}

#[test]
fn the_endpoint_follows_the_runtime_folder_where_one_is_used() {
    let with_runtime = Surroundings {
        runtime_dir: Some("/run/user/1000".into()),
        ..per_user()
    };
    let data = Path::new("/flag");

    let endpoint = locate(&with_runtime, Some(data)).expect("a location").endpoint;

    assert_eq!(endpoint, paths::endpoint(data, Some(Path::new("/run/user/1000"))));
    let without = locate(&per_user(), Some(data)).expect("a location").endpoint;
    assert_eq!(without, paths::endpoint(data, None));
}

#[test]
fn an_endpoint_record_reads_back_as_the_endpoint() {
    let socket = Endpoint::Socket("/run/user/1000/bitwire/rpc-1.sock".into());
    let pipe = Endpoint::Pipe(r"\\.\pipe\bitwire-0123".to_owned());

    for endpoint in [socket, pipe] {
        let record = endpoint.record().expect("a record");
        assert_eq!(Endpoint::from_record(&format!("{record}\n")), Some(endpoint));
    }
    assert_eq!(Endpoint::from_record("socket "), None);
    assert_eq!(Endpoint::from_record("rpc.sock"), None);
}

#[test]
fn a_debug_of_a_location_names_no_folder() {
    let socket = Endpoint::Socket("/run/user/1000/bitwire/rpc-0123456789abcdef.sock".into());
    let surroundings = Surroundings {
        config_dir: Some("/home/S3NT1NEL/settings".into()),
        listening: Some(socket),
        ..per_user()
    };

    let location = locate(&surroundings, Some(Path::new("/home/S3NT1NEL/data")));
    let debugged = format!("{location:?}");

    assert!(!debugged.contains("S3NT1NEL"), "{debugged}");
    assert!(!debugged.contains("0123456789abcdef"), "{debugged}");
}

#[test]
fn a_debug_of_the_surroundings_names_no_folder() {
    let surroundings = Surroundings {
        moved: Some("/home/S3NT1NEL/moved".into()),
        data_base: Some("/home/S3NT1NEL/.local/share".into()),
        config_base: Some("/home/S3NT1NEL/.config".into()),
        runtime_dir: Some("/run/user/S3NT1NEL".into()),
        config_dir: Some("/home/S3NT1NEL/settings".into()),
        listening: Some(Endpoint::Pipe(r"\\.\pipe\bitwire-S3NT1NEL".to_owned())),
    };

    let debugged = format!("{surroundings:?}");

    assert!(!debugged.contains("S3NT1NEL"), "{debugged}");
    assert!(debugged.contains("config_dir: true"), "{debugged}");
}
