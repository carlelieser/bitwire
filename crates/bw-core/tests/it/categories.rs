use std::path::{Path, PathBuf};

use bw_core::category::{Categories, Category};

fn anime() -> Category {
    Category {
        id: "anime".to_owned(),
        name: "Anime".to_owned(),
        extensions: vec!["mkv".to_owned()],
        folder: Some(PathBuf::from("/media/anime")),
    }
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
