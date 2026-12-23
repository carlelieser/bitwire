use std::path::Path;

use bw_core::api::{
    ErrorKind, FrameError, HelloParams, Id, MAX_FRAME_LEN, Request, Response, RpcError, Scope, frame_header,
    frame_len, select_version,
};
use bw_core::job::JobErrorKind;
use bw_core::paths::{self, Endpoint};
use serde_json::json;

#[test]
fn frame_headers_round_trip_big_endian() {
    let header = frame_header(0x00ab_cdef).expect("fits");

    assert_eq!(header, [0x00, 0xab, 0xcd, 0xef]);
    assert_eq!(frame_len(header), Ok(0x00ab_cdef));
}

#[test]
fn frames_over_16_mib_are_refused_both_ways() {
    let too_long = MAX_FRAME_LEN + 1;

    assert_eq!(frame_header(too_long), Err(FrameError { len: too_long }));
    assert!(frame_len(u32::try_from(too_long).unwrap().to_be_bytes()).is_err());
    assert!(frame_header(MAX_FRAME_LEN).is_ok());
}

#[test]
fn error_kinds_have_stable_codes_and_names() {
    assert_eq!(
        (ErrorKind::Unauthorized.code(), ErrorKind::Unauthorized.name()),
        (1001, "unauthorized")
    );
    assert_eq!(ErrorKind::from_code(-32601), Some(ErrorKind::MethodNotFound));
    let codes: std::collections::HashSet<i64> = ErrorKind::ALL.iter().map(|kind| kind.code()).collect();
    assert_eq!(codes.len(), ErrorKind::ALL.len(), "codes must be unique");
}

#[test]
fn error_kinds_serialize_as_their_names() {
    for kind in ErrorKind::ALL {
        assert_eq!(serde_json::to_value(kind).unwrap(), kind.name());
    }
}

#[test]
fn job_error_kinds_serialize_as_their_names() {
    for kind in JobErrorKind::ALL {
        assert_eq!(serde_json::to_value(kind).unwrap(), kind.name());
    }
}

#[test]
fn errors_carry_their_kind_in_data() {
    let error = RpcError::new(ErrorKind::VersionUnsupported, "no common version");

    let response = serde_json::to_value(Response::failure(Some(Id::Number(1)), error)).unwrap();

    assert_eq!(response["error"]["code"], 1003);
    assert_eq!(response["error"]["data"]["kind"], "version_unsupported");
    assert!(response.get("result").is_none());
}

#[test]
fn hello_requests_serialize_as_json_rpc() {
    let params = json!({ "token": "t", "client": { "name": "cli", "version": "0.1.0" }, "versions": [1] });

    let request: Request = serde_json::from_value(
        json!({ "jsonrpc": "2.0", "id": "a", "method": "api.hello", "params": params }),
    )
    .unwrap();
    let hello: HelloParams = serde_json::from_value(request.params.clone()).unwrap();

    assert_eq!(request.id, Some(Id::Text("a".into())));
    assert_eq!(hello.versions, [1]);
    assert!(!format!("{hello:?}").contains("\"t\""), "token leaked into Debug");
}

#[test]
fn version_selection_needs_a_common_version() {
    assert_eq!(select_version(&[3, 1]), Some(1));
    assert_eq!(select_version(&[4]), None);
}

#[test]
fn a_client_of_both_versions_gets_the_newer_and_one_of_the_first_still_gets_it() {
    assert_eq!(select_version(&[2, 1]), Some(2));
    assert_eq!(select_version(&[1]), Some(1));
}

#[test]
fn scopes_are_ordered_and_lowercase() {
    assert!(Scope::Admin > Scope::Control && Scope::Control > Scope::Read && Scope::Read > Scope::Capture);
    assert_eq!(serde_json::to_value(Scope::Capture).unwrap(), "capture");
}

#[test]
fn engine_files_live_in_the_data_dir() {
    let data = Path::new("/data/bitwire");

    assert_eq!(paths::database(data), data.join("bitwire.db"));
    assert_eq!(paths::token(data), data.join("rpc.token"));
    assert_eq!(paths::lock(data), data.join("engine.lock"));
}

#[cfg(target_os = "linux")]
#[test]
fn linux_sockets_prefer_the_runtime_dir() {
    let data = Path::new("/home/u/.local/share/bitwire");

    let Endpoint::Socket(socket) = paths::endpoint(data, Some(Path::new("/run/user/1000"))) else {
        panic!("socket")
    };
    assert_eq!(socket.parent(), Some(Path::new("/run/user/1000/bitwire")));
    let name = socket.file_name().and_then(|name| name.to_str()).expect("name");
    assert!(name.starts_with("rpc-") && name.ends_with(".sock"), "{name}");
    assert_eq!(
        paths::endpoint(data, None),
        Endpoint::Socket(data.join("rpc.sock"))
    );
}

/// Engines on different data folders must never share a socket.
#[cfg(target_os = "linux")]
#[test]
fn linux_runtime_sockets_are_per_data_dir() {
    let runtime = Some(Path::new("/run/user/1000"));

    let first = paths::endpoint(Path::new("/home/u/a"), runtime);
    let second = paths::endpoint(Path::new("/home/u/A"), runtime);

    assert_ne!(first, second);
    assert_eq!(first, paths::endpoint(Path::new("/home/u/a"), runtime));
}

#[cfg(target_os = "macos")]
#[test]
fn macos_sockets_live_in_the_data_dir() {
    let data = Path::new("/Users/u/Library/Application Support/Bitwire");

    assert_eq!(
        paths::endpoint(data, Some(Path::new("/tmp/run"))),
        Endpoint::Socket(data.join("rpc.sock"))
    );
}

#[cfg(windows)]
#[test]
fn windows_pipes_are_per_data_dir() {
    let Endpoint::Pipe(first) = paths::endpoint(Path::new(r"C:\Users\a\AppData\Local\Bitwire"), None) else {
        panic!("pipe")
    };
    let Endpoint::Pipe(second) = paths::endpoint(Path::new(r"C:\Users\b\AppData\Local\Bitwire"), None) else {
        panic!("pipe")
    };

    assert!(first.starts_with(r"\\.\pipe\bitwire-"));
    assert_ne!(first, second);
}

/// Found by fuzzing: without exact float parsing this number changed by one
/// bit after a decode and re-encode.
#[test]
fn request_numbers_survive_a_round_trip() {
    let text = r#"{"jsonrpc":"2.0","id":1,"method":"m","params":{"ns":[5.555555555555556e109]}}"#;
    let request: Request = serde_json::from_str(text).expect("decodes");

    let again: Request =
        serde_json::from_slice(&serde_json::to_vec(&request).expect("encodes")).expect("decodes");

    assert_eq!(request, again);
}

#[test]
fn a_null_result_is_a_result_and_an_absent_one_is_not() {
    let read = |text: &str| serde_json::from_str::<Response>(text).expect("a response");

    let empty = read(r#"{"jsonrpc":"2.0","id":1,"result":null}"#);
    assert_eq!(empty.result, Some(serde_json::Value::Null));
    let failed = read(r#"{"jsonrpc":"2.0","id":1,"error":{"code":1101,"message":"no queue"}}"#);
    assert_eq!(failed.result, None);
    let text =
        serde_json::to_string(&Response::success(Some(Id::Number(1)), json!(null))).expect("serialize");
    assert_eq!(read(&text), Response::success(Some(Id::Number(1)), json!(null)));
}
