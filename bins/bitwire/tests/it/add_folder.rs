//! `add` and a folder whose name is not valid text (#598, P-146): `--dir`
//! is refused before anything is sent, and the engine's refusal of the
//! system's download folder is worded from its kind and field, with no
//! path, both with exit 2.

use std::sync::Arc;

use bw_core::api::{ErrorData, ErrorField, ErrorKind, RefusalDetail, Request, RpcError};

use crate::support::changing::jobs;
use crate::support::library::Held;

const LINK: &str = "https://example.com/big.iso";

#[tokio::test]
async fn a_dir_that_is_not_valid_text_is_refused_with_exit_2_before_the_engine_is_reached() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let folder = std::env::temp_dir().join(OsString::from_vec(b"a\xff".to_vec()));
    let args: Vec<OsString> = vec![
        "bitwire".into(),
        "add".into(),
        LINK.into(),
        "--dir".into(),
        folder.into(),
    ];
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = {
        let mut console = bitwire::Console::new(&mut out, &mut err);
        bitwire::run(args, &mut console, |_| crate::support::Unreachable).await
    };

    assert_eq!(code, 2);
    assert_eq!(out, b"");
    assert_eq!(
        String::from_utf8(err).expect("UTF-8"),
        "error: the folder given to --dir has characters in its name, or in a folder above it, that bitwire can't read\n\
         hint: give another folder, or rename it.\n"
    );
}

fn unusable_default() -> RpcError {
    let mut data = ErrorData::of(ErrorKind::InvalidInput);
    data.detail = Some(RefusalDetail::FolderNotUnicode);
    data.field = Some(ErrorField::StorageDefaultDir);
    RpcError::with_data(
        data,
        "storage.default_dir is a folder whose name is not valid Unicode",
    )
}

#[tokio::test]
async fn an_add_with_no_folder_when_the_system_one_is_not_valid_text_says_how_to_give_one() {
    let first = Arc::new(|request: &Request| (request.method == "job.add").then(|| Err(unusable_default())));
    let held = Held::answering(jobs(), 100, first);

    let ran = held.bitwire(&["add", LINK]).await;

    assert_eq!((ran.code, ran.out.as_str()), (2, ""));
    assert_eq!(
        ran.err,
        "error: your system's download folder has characters in its name that bitwire can't read\n\
         hint: give a folder with --dir, or set one with 'bitwire config set storage.default_dir <folder>'.\n"
    );
}
