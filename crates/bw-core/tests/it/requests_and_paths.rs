use std::path::PathBuf;

use bw_core::ids::{ResourceId, SourceId};
use bw_core::locator::Locator;
use bw_core::path::{ConflictPolicy, PathErrorKind, TargetPath};
use bw_core::request::{RangeRequest, RequestContext, RequestOptions, Secret, SourceRef};

#[test]
fn secrets_never_appear_in_debug_output() {
    let context = RequestContext {
        cookies: Some(Secret::new("session=hunter2")),
        headers: vec![("Authorization".into(), Secret::new("Bearer hunter2"))],
        ..RequestContext::default()
    };

    let printed = format!("{context:?}");

    assert!(!printed.contains("hunter2"), "{printed}");
    assert!(printed.contains("Authorization"));
}

#[test]
fn range_with_open_end_is_open_ended() {
    let source = SourceRef {
        id: SourceId::from_parts(1, 1),
        resource: ResourceId::from_parts(1, 2),
        locator: Locator::parse("https://example.com/file").unwrap(),
        state: None,
    };
    let request = RangeRequest {
        source,
        context: RequestContext::default(),
        options: RequestOptions::default(),
        range: 0..RangeRequest::OPEN_END,
        validator: None,
    };

    assert!(request.is_open_ended());
}

#[test]
fn target_path_accepts_an_absolute_file_path() {
    let path = std::env::temp_dir().join("file.iso");

    let target = TargetPath::new(path.clone()).expect("absolute path");

    assert_eq!(target.as_path(), path);
}

#[test]
fn target_path_rejects_relative_paths() {
    let error = TargetPath::new(PathBuf::from("file.iso")).unwrap_err();

    assert_eq!(error.kind, PathErrorKind::NotAbsolute);
}

#[test]
fn target_path_rejects_parent_components() {
    let path = std::env::temp_dir().join("..").join("file.iso");

    let error = TargetPath::new(path).unwrap_err();

    assert_eq!(error.kind, PathErrorKind::NotNormal);
}

#[test]
fn conflicts_rename_by_default() {
    assert_eq!(ConflictPolicy::default(), ConflictPolicy::Rename);
}

#[test]
fn numbered_names_keep_every_extension() {
    use bw_core::path::numbered;
    let dir = std::env::temp_dir();

    assert_eq!(numbered(&dir.join("file.iso"), 1), dir.join("file (1).iso"));
    assert_eq!(
        numbered(&dir.join("archive.tar.gz"), 2),
        dir.join("archive (2).tar.gz")
    );
    assert_eq!(numbered(&dir.join("README"), 3), dir.join("README (3)"));
    assert_eq!(numbered(&dir.join(".bashrc"), 1), dir.join(".bashrc (1)"));
}
