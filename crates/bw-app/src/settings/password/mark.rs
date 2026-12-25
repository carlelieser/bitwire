//! The stored mark (A-105): whether the credential store may hold the
//! proxy password, and the proxy it was saved for, as a digest; kept in
//! the settings table under a key no setting has, so no migration.

use bw_core::ports::StateWrite;
use bw_core::proxy::PasswordRemoved;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::ProxyKeys;

/// The mark's key in the settings table.
pub(super) const MARK_KEY: &str = "proxy.password_mark";

/// What changed the proxy away from the one a password was saved for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Cause {
    Write,
    FixedLayer,
}

impl From<Cause> for PasswordRemoved {
    fn from(cause: Cause) -> Self {
        match cause {
            Cause::Write => Self::Write,
            Cause::FixedLayer => Self::FixedLayer,
        }
    }
}

/// No row is the default: the store holds no password of this engine's,
/// so nothing calls it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::settings) struct Mark {
    /// The store may hold a password: set before each call that can leave
    /// one there, cleared only once a delete succeeds.
    #[serde(default, rename = "held")]
    pub is_held: bool,
    /// The SHA-256 of the proxy the held password was saved for; none
    /// while it is held for no proxy, waiting to be deleted.
    #[serde(default)]
    pub binding: Option<String>,
    /// What made the delete still owed.
    #[serde(default)]
    pub pending: Option<Cause>,
    /// What made the last delete, until a password is saved or the user
    /// is emptied (P-124).
    #[serde(default)]
    pub password_removed: Option<Cause>,
    /// A start logged that the owed delete failed; no later start logs it
    /// again until a delete succeeds.
    #[serde(default, rename = "warned")]
    pub is_warned: bool,
}

impl Mark {
    /// The stored mark; one that does not read as a mark may hold a
    /// password for no proxy, so it is owed a delete.
    pub fn read(text: Option<&str>) -> Self {
        let Some(text) = text else {
            return Self::default();
        };
        serde_json::from_str(text).unwrap_or(Self {
            is_held: true,
            ..Self::default()
        })
    }

    /// The write that stores this mark: none stored is no row.
    pub fn write(&self) -> StateWrite {
        if *self == Self::default() {
            return StateWrite::DeleteSetting(MARK_KEY.to_owned());
        }
        StateWrite::PutSetting {
            key: MARK_KEY.to_owned(),
            value: serde_json::to_string(self).expect("a mark serializes"),
        }
    }

    /// Whether the store holds a password for `proxy`.
    pub fn is_saved_for(&self, proxy: &ProxyKeys) -> bool {
        self.is_held && self.binding.as_deref() == Some(binding(proxy).as_str())
    }

    /// Whether the store may hold a password for another proxy, or for none.
    pub fn is_owed_a_delete(&self, proxy: &ProxyKeys) -> bool {
        self.is_held && !self.is_saved_for(proxy)
    }

    /// This mark once a start logged that its delete failed.
    pub fn warned(&self) -> Self {
        Self {
            is_warned: true,
            ..self.clone()
        }
    }

    /// This mark once `proxy` is in effect, as `cause` put it there: a held
    /// password saved for another proxy is no longer trusted, and the
    /// fact of a delete is dropped with the user.
    pub fn after(&self, proxy: &ProxyKeys, cause: Cause) -> Self {
        let mut next = self.clone();
        if self.binding.is_some() && self.is_owed_a_delete(proxy) {
            next.binding = None;
            next.pending = Some(cause);
        }
        if proxy.user.is_none() {
            next.password_removed = None;
        }
        next
    }

    /// This mark once its delete succeeded, with `proxy` in effect.
    pub fn deleted(&self, proxy: &ProxyKeys) -> Self {
        let removed = self.pending.or(self.password_removed);
        Self {
            password_removed: removed.filter(|_| proxy.user.is_some()),
            ..Self::default()
        }
    }
}

/// The SHA-256, in hex, of `proxy`'s kind, host, port and user in their
/// canonical forms: what a saved password is bound to.
pub(super) fn binding(proxy: &ProxyKeys) -> String {
    let host = proxy.host.as_ref().map(ToString::to_string);
    let canonical = serde_json::json!([proxy.kind, host, proxy.port, proxy.user]);
    hex::encode(Sha256::digest(canonical.to_string().as_bytes()))
}
