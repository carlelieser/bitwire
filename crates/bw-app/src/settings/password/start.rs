//! The start's check (A-105): only when the mark says the store may hold
//! a password. One saved for a proxy other than the one in effect, which
//! a policy, a variable or a flag can bring at a start, is no longer
//! trusted and is deleted, under the store's deadline; without a mark the
//! store is never called. A delete that fails is logged by the first start
//! that owes it, not by every start after, as on a machine with no store.

use std::sync::Weak;

use super::ProxyPassword;
use super::mark::{Cause, Mark};
use crate::ProxyKeys;
use crate::engine::Core;

/// The line a start logs when the delete it owes fails. Fixed text, so no
/// value of the store's reaches the log.
pub(crate) const OWED_DELETE: &str =
    "a proxy password no longer sent is still in the credential store; its delete is retried";

/// Runs beside the engine's calls, so a start never waits on the store.
pub(crate) async fn settle_at_start(core: Weak<Core>) {
    let Some(core) = core.upgrade() else {
        return;
    };
    let shared = &core.shared;
    let settings = &shared.settings;
    let at_start = |mark: &Mark, proxy: &ProxyKeys| Ok(mark.after(proxy, Cause::FixedLayer));
    if settings.commit_mark(shared, at_start).await.is_err() {
        return;
    }
    let is_unwarned = |password: &ProxyPassword| !password.mark().is_warned;
    if settings.settle(shared).await && is_unwarned(&shared.proxy_password) {
        let warned = |mark: &Mark, _: &ProxyKeys| Ok(mark.warned());
        if settings.commit_mark(shared, warned).await.is_ok() {
            drop(shared.jobs.warnings.send(OWED_DELETE.to_owned()));
        }
    }
}
