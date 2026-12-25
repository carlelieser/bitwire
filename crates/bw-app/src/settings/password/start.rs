//! A password saved for a proxy other than the one in effect is no longer
//! trusted, so a start deletes it. Without a mark the store is never called.

use std::sync::Weak;

use super::ProxyPassword;
use super::mark::{Cause, Mark};
use crate::ProxyKeys;
use crate::engine::Core;

/// Fixed text, so no value of the store's reaches the log.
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
