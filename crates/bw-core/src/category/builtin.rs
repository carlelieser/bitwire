//! The built-in categories (FEATURES F-3.3) as they start: the extensions
//! a person can change, and the media types, which are fixed.

/// One built-in category as it ships.
pub(super) struct Builtin {
    pub id: &'static str,
    pub name: &'static str,
    pub extensions: &'static [&'static str],
    /// Media types, exact or a prefix ending in `*`, such as `video/*`.
    pub media_types: &'static [&'static str],
}

pub(super) const BUILTINS: &[Builtin] = &[
    Builtin {
        id: "documents",
        name: "Documents",
        extensions: &[
            "pdf", "doc", "docx", "odt", "rtf", "txt", "md", "xls", "xlsx", "ods", "csv", "ppt", "pptx",
            "odp", "epub", "mobi", "pages", "numbers", "key",
        ],
        media_types: &[
            "application/pdf",
            "application/msword",
            "application/rtf",
            "application/epub+zip",
            "application/vnd.ms-excel",
            "application/vnd.ms-powerpoint",
            "application/vnd.openxmlformats-officedocument.*",
            "application/vnd.oasis.opendocument.*",
            "text/plain",
            "text/csv",
            "text/markdown",
        ],
    },
    Builtin {
        id: "archives",
        name: "Archives",
        extensions: &[
            "zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "tbz2", "xz", "txz", "zst", "lz", "lzma", "cab",
        ],
        media_types: &[
            "application/zip",
            "application/vnd.rar",
            "application/x-rar-compressed",
            "application/x-7z-compressed",
            "application/x-tar",
            "application/gzip",
            "application/x-gzip",
            "application/x-bzip2",
            "application/x-xz",
            "application/zstd",
        ],
    },
    Builtin {
        id: "audio",
        name: "Audio",
        extensions: &[
            "mp3", "m4a", "aac", "flac", "wav", "ogg", "oga", "opus", "wma", "aiff", "aif", "mid", "midi",
        ],
        media_types: &["audio/*"],
    },
    Builtin {
        id: "video",
        name: "Video",
        extensions: &[
            "mp4", "m4v", "mkv", "webm", "avi", "mov", "wmv", "flv", "mpg", "mpeg", "m2ts", "3gp", "ogv",
        ],
        media_types: &["video/*"],
    },
    Builtin {
        id: "images",
        name: "Images",
        extensions: &[
            "jpg", "jpeg", "png", "gif", "webp", "bmp", "tif", "tiff", "svg", "heic", "heif", "avif", "ico",
            "psd",
        ],
        media_types: &["image/*"],
    },
    Builtin {
        id: "programs",
        name: "Programs",
        extensions: &[
            "exe", "msi", "msix", "appx", "apk", "deb", "rpm", "pkg", "appimage", "flatpak", "snap", "jar",
        ],
        media_types: &[
            "application/x-msdownload",
            "application/x-msi",
            "application/vnd.microsoft.portable-executable",
            "application/vnd.android.package-archive",
            "application/vnd.debian.binary-package",
            "application/x-rpm",
            "application/java-archive",
        ],
    },
    Builtin {
        id: "disk_images",
        name: "Disk images",
        extensions: &["iso", "img", "dmg", "vhd", "vhdx", "vmdk", "qcow2"],
        media_types: &["application/x-iso9660-image", "application/x-apple-diskimage"],
    },
    Builtin {
        id: super::OTHER,
        name: "Other",
        extensions: &[],
        media_types: &[],
    },
];
