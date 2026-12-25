//! The words a log line names a store's or a disk's failure by are the
//! ones the API uses: a storage kind's `name()` is its serde name, and a
//! state kind's, which is never sent, is spelled by the same rule.

use bw_core::ports::{StateErrorKind, StorageErrorKind};

/// Every storage kind; a new one fails to compile here until it is listed.
fn every_storage_kind() -> Vec<StorageErrorKind> {
    use StorageErrorKind::{
        AlreadyExists, Io, IsFolder, NoSpace, NotADirectory, NotEmpty, NotFound, Other, PartLinked,
        PermissionDenied, UnknownPart,
    };
    let every = [
        NoSpace,
        PermissionDenied,
        NotFound,
        AlreadyExists,
        IsFolder,
        UnknownPart,
        PartLinked,
        NotEmpty,
        Io,
        NotADirectory,
        Other,
    ];
    for kind in every {
        match kind {
            NoSpace | PermissionDenied | NotFound | AlreadyExists | IsFolder | UnknownPart | PartLinked
            | NotEmpty | Io | NotADirectory | Other => {}
        }
    }
    every.to_vec()
}

/// Every state kind; a new one fails to compile here until it is listed.
fn every_state_kind() -> Vec<StateErrorKind> {
    use StateErrorKind::{
        Corrupt, InvalidQuery, Io, MissingParent, NewerSchema, NoSpace, PathNotUnicode, SchemaGap, Taken,
    };
    let every = [
        MissingParent,
        Taken,
        NewerSchema,
        SchemaGap,
        Corrupt,
        InvalidQuery,
        PathNotUnicode,
        NoSpace,
        Io,
    ];
    for kind in every {
        match kind {
            MissingParent | Taken | NewerSchema | SchemaGap | Corrupt | InvalidQuery | PathNotUnicode
            | NoSpace | Io => {}
        }
    }
    every.to_vec()
}

/// `PartLinked` as `part_linked`.
fn snake_case(name: &str) -> String {
    let mut snake = String::new();
    for (index, character) in name.chars().enumerate() {
        if character.is_uppercase() && index > 0 {
            snake.push('_');
        }
        snake.extend(character.to_lowercase());
    }
    snake
}

#[test]
fn storage_kinds_are_logged_by_their_api_names() {
    let (logged, sent): (Vec<_>, Vec<_>) = every_storage_kind()
        .into_iter()
        .map(|kind| {
            (
                kind.name().to_owned(),
                serde_json::to_value(kind).expect("a name"),
            )
        })
        .unzip();

    assert_eq!(
        logged,
        sent.iter()
            .map(|name| name.as_str().unwrap_or_default())
            .collect::<Vec<_>>()
    );
}

#[test]
fn state_kinds_are_logged_by_their_names_in_snake_case() {
    let (logged, spelled): (Vec<_>, Vec<_>) = every_state_kind()
        .into_iter()
        .map(|kind| (kind.name(), snake_case(&format!("{kind:?}"))))
        .unzip();

    assert_eq!(logged, spelled);
}
