//! Which category a file is in (FEATURES F-3.3): its name's extension
//! first, then the media type its source reports, else Other.

use std::path::{Path, PathBuf};

use bw_core::category::{Categories, Category, OTHER};

fn assigned(name: &str, media_type: Option<&str>) -> String {
    Categories::default().assign(name, media_type).to_owned()
}

#[test]
fn each_built_in_category_takes_its_extensions_in_any_case() {
    let cases = [
        ("film.MKV", "video"),
        ("report.pdf", "documents"),
        ("backup.tar.gz", "archives"),
        ("song.flac", "audio"),
        ("photo.png", "images"),
        ("setup.exe", "programs"),
        ("ubuntu.iso", "disk_images"),
    ];

    for (name, expected) in cases {
        assert_eq!(assigned(name, None), expected, "{name}");
    }
}

#[test]
fn a_name_without_a_known_extension_goes_by_its_media_type() {
    let cases = [
        ("report", "application/pdf", "documents"),
        ("report", "Application/PDF; charset=binary", "documents"),
        ("clip", "video/x-matroska", "video"),
        (
            "sheet",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            "documents",
        ),
        ("data.unknown", "application/zip", "archives"),
    ];

    for (name, media_type, expected) in cases {
        assert_eq!(assigned(name, Some(media_type)), expected, "{media_type}");
    }
}

#[test]
fn the_extension_wins_over_the_media_type() {
    assert_eq!(assigned("setup.exe", Some("application/pdf")), "programs");
}

#[test]
fn a_file_no_category_claims_is_other() {
    let cases = [
        ("README", None),
        (".profile", None),
        ("notes.unknown", Some("application/octet-stream")),
        ("page", Some("not a media type")),
    ];

    for (name, media_type) in cases {
        assert_eq!(assigned(name, media_type), OTHER, "{name}");
    }
}

fn anime() -> Category {
    Category {
        id: "anime".to_owned(),
        name: "Anime".to_owned(),
        extensions: vec!["mkv".to_owned()],
        folder: Some(PathBuf::from("/media/anime")),
    }
}

#[test]
fn a_persons_category_is_matched_before_the_built_in_ones() {
    let categories = Categories {
        user: vec![anime()],
        ..Categories::default()
    };

    assert_eq!(categories.assign("episode.mkv", None), "anime");
    assert_eq!(categories.assign("clip", Some("video/mp4")), "video");
}

#[test]
fn a_category_without_a_folder_uses_its_name_in_the_download_folder() {
    let categories = Categories {
        user: vec![anime()],
        ..Categories::default()
    };
    let downloads = Path::new("/home/me/Downloads");

    assert_eq!(
        categories.folder("disk_images", downloads),
        Some(downloads.join("Disk images"))
    );
    assert_eq!(
        categories.folder("anime", downloads),
        Some(PathBuf::from("/media/anime"))
    );
    assert_eq!(categories.folder("gone", downloads), None);
}
