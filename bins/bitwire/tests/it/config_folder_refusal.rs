//! `bitwire config set` of a folder the engine refuses, worded from the
//! rule the refusal names (`data.rule`, P-102) and never from the engine's
//! text.

use std::sync::Arc;

use bw_core::api::{ErrorData, ErrorField, ErrorKind, Request, Response, RpcError};
use bw_core::folder_rule::FolderRule;
use serde_json::Value;

use crate::support::Ran;
use crate::support::settings_fake::{run_against, this_build_settings};

const KEY: &str = "storage.default_dir";

const NOT_FULL: &str = "give the folder's full path.";
const NOT_FOUND: &str = "create the folder first, or give one that exists.";
const NOT_A_FOLDER: &str = "that is a file; give a folder.";
const NOT_WRITABLE: &str = "give a folder bitwire can save to.";

/// Runs `bitwire config set storage.default_dir folder` against an engine
/// that refuses the change as breaking `rule`, in words of its own.
async fn refused_as(rule: FolderRule) -> Ran {
    let settings: Value = this_build_settings().await;
    let answer = Arc::new(move |request: &Request| {
        if request.method != "settings.patch" {
            return Response::success(request.id.clone(), settings.clone());
        }
        let mut data = ErrorData::of(ErrorKind::InvalidInput);
        data.field = Some(ErrorField::StorageDefaultDir);
        data.rule = Some(rule.into());
        let refused = RpcError::with_data(data, "storage.default_dir the engine's own words");
        Response::failure(request.id.clone(), refused)
    });
    run_against(answer, &["config", "set", KEY, "somewhere"]).await
}

fn assert_hint(ran: &Ran, hint: &str) {
    assert_eq!((ran.code, ran.out.as_str()), (2, ""), "{ran:?}");
    assert_eq!(
        ran.err,
        format!("error: invalid value 'somewhere' for {KEY}\nhint: {hint}\n"),
        "{ran:?}"
    );
}

#[tokio::test]
async fn a_folder_that_is_not_a_full_path_asks_for_one() {
    assert_hint(&refused_as(FolderRule::NotAbsolute).await, NOT_FULL);
}

#[tokio::test]
async fn a_folder_that_is_not_found_asks_for_one_that_exists() {
    assert_hint(&refused_as(FolderRule::NotFound).await, NOT_FOUND);
}

#[tokio::test]
async fn a_file_given_as_the_folder_asks_for_a_folder() {
    assert_hint(&refused_as(FolderRule::NotADirectory).await, NOT_A_FOLDER);
}

#[tokio::test]
async fn a_folder_that_cannot_be_written_asks_for_one_that_can() {
    assert_hint(&refused_as(FolderRule::NotWritable).await, NOT_WRITABLE);
}
