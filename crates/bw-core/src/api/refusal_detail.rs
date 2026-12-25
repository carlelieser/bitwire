//! Which `invalid_input` refusal an error is (ARCHITECTURE §9.3,
//! `data.detail`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Which `invalid_input` refusal it is, beyond the code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RefusalDetail {
    /// `job.add` held a magnet link or a `.torrent` file while torrents are
    /// switched off in this build (FEATURES F-2.10).
    TorrentsUnavailable,
    /// The folder `data.field` names is not valid Unicode, so no text of
    /// it names the same folder (#598).
    FolderNotUnicode,
    /// `settings.patch` named a key `settings.get` shows but nothing sets;
    /// `data.path` names it.
    ReadOnly,
    /// `proxy.setPassword` was given no password.
    PasswordEmpty,
    /// `proxy.setPassword` was given more than 1,024 bytes.
    PasswordTooLong,
    /// `proxy.setPassword` while `proxy.manual.user` is unset.
    UserNotSet,
}
