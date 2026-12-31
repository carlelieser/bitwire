use bw_core::ports::{StateErrorKind, StorageErrorKind};

/// The list and the exhaustiveness check come from one list, so a kind
/// left out of the list fails to compile.
macro_rules! every_kind {
    ($kind:ident, $( $variant:ident ),*) => {{
        let kinds = [$( $kind::$variant ),*];
        for kind in kinds {
            match kind {
                $( $kind::$variant => {} )*
            }
        }
        kinds.to_vec()
    }};
}

/// A new kind fails to compile here until it is listed.
fn every_storage_kind() -> Vec<StorageErrorKind> {
    every_kind!(
        StorageErrorKind,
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
        Other
    )
}

/// A new kind fails to compile here until it is listed.
fn every_state_kind() -> Vec<StateErrorKind> {
    every_kind!(
        StateErrorKind,
        MissingParent,
        Taken,
        NewerSchema,
        MigrationFailed,
        SchemaGap,
        Corrupt,
        InvalidQuery,
        PathNotUnicode,
        NoSpace,
        Io
    )
}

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
