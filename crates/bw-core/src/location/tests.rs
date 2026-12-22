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
fn a_data_dir_flag_wins_over_the_variable_and_portable_mode() {
    let everything = Surroundings {
        moved: Some("/moved".into()),
        portable: Some("/stick".into()),
        ..per_user()
    };

    let located = folders(locate(&everything, Some(Path::new("/flag"))));

    assert_eq!(located, ("/flag".into(), "/flag".into()));
}

#[test]
fn portable_mode_keeps_everything_beside_the_program_on_windows_and_linux() {
    let portable = Surroundings {
        moved: Some("/moved".into()),
        portable: Some("/stick".into()),
        ..per_user()
    };

    let located = folders(locate(&portable, None));

    if cfg!(any(windows, target_os = "linux")) {
        let beside = Path::new("/stick").join("data");
        assert_eq!(located, (beside.clone(), beside));
    } else {
        assert_eq!(located, ("/moved".into(), "/moved".into()));
    }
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
