//! What changes the password: `proxy.setPassword`, `proxy.clearPassword`,
//! and the delete a change of the proxy owes. Each commits the mark that
//! covers its store call first, makes the call holding no settings lock,
//! then commits the mark its result leaves; the view and each
//! `settings.changed` read that mark.

use bw_core::api::proxy::MAX_PROXY_PASSWORD_BYTES;
use bw_core::api::settings::SettingsView;
use bw_core::ports::DomainEvent;
use bw_core::request::Secret;

use super::mark::{Cause, Mark, binding};
use super::{ProxyPassword, store_failure};
use crate::engine::Shared;
use crate::settings::LiveSettings;
use crate::{AppError, PasswordRefusal, ProxyKeys};

impl LiveSettings {
    /// `proxy.setPassword`: keeps `password` in place of any saved, for
    /// the proxy in effect, while `proxy.manual.user` is set.
    pub async fn save_password(&self, shared: &Shared, password: &Secret) -> Result<SettingsView, AppError> {
        check_length(password)?;
        let held = &shared.proxy_password;
        let _call = held.0.calls.lock().await;
        let mut bound = String::new();
        self.commit_mark(shared, |mark, proxy| {
            if proxy.user.is_none() {
                return Err(AppError::Password(PasswordRefusal::UserNotSet));
            }
            bound = binding(proxy);
            Ok(Mark {
                is_held: true,
                ..mark.clone()
            })
        })
        .await?;
        let replaced = held.0.credentials.replace(&held.0.reference, password).await;
        replaced.map_err(|error| AppError::Credentials(store_failure(&error, "save")))?;
        self.commit_mark(shared, |_, proxy| Ok(saved(proxy, bound)))
            .await?;
        shared.jobs.events.publish(DomainEvent::SettingsChanged);
        Ok(self.view(held))
    }

    /// `proxy.clearPassword`: deletes the saved password, if the mark says
    /// the store may hold one. It is unsaved, and said so, before the
    /// delete; one the store does not delete is never sent again, and its
    /// delete is owed.
    pub async fn clear_password(&self, shared: &Shared) -> Result<SettingsView, AppError> {
        let held = &shared.proxy_password;
        let _call = held.0.calls.lock().await;
        if !held.mark().is_held {
            return Ok(self.view(held));
        }
        self.commit_mark(shared, |mark, _| Ok(owed(mark))).await?;
        shared.jobs.events.publish(DomainEvent::SettingsChanged);
        let deleted = held.0.credentials.delete(&held.0.reference).await;
        deleted.map_err(|error| AppError::Credentials(store_failure(&error, "delete")))?;
        let cleared = |mark: &Mark, _: &ProxyKeys| {
            Ok(Mark {
                password_removed: mark.password_removed,
                ..Mark::default()
            })
        };
        self.commit_mark(shared, cleared).await?;
        Ok(self.view(held))
    }

    /// Makes the delete the mark owes for the proxy now in effect, if it
    /// owes one; a store that fails leaves it owed, for the next change or
    /// start. True when the store failed.
    pub(crate) async fn settle(&self, shared: &Shared) -> bool {
        let held = &shared.proxy_password;
        if !self.is_owed_a_delete(held) {
            return false;
        }
        let _call = held.0.calls.lock().await;
        if !self.is_owed_a_delete(held) {
            return false;
        }
        if held.0.credentials.delete(&held.0.reference).await.is_err() {
            return true;
        }
        let deleted = |mark: &Mark, proxy: &ProxyKeys| Ok(mark.deleted(proxy));
        if self.commit_mark(shared, deleted).await.is_ok() {
            shared.jobs.events.publish(DomainEvent::SettingsChanged);
        }
        false
    }

    /// Commits the mark `next` makes of the one stored and the proxy in
    /// effect, under the settings lock and with no store call.
    pub(super) async fn commit_mark(
        &self,
        shared: &Shared,
        next: impl FnOnce(&Mark, &ProxyKeys) -> Result<Mark, AppError>,
    ) -> Result<(), AppError> {
        let _stored = self.stored.lock().await;
        let held = &shared.proxy_password;
        let current = held.mark().clone();
        let next = next(&current, &self.get().proxy)?;
        if next != current {
            shared.jobs.commit(vec![next.write()]).await?;
            *held.mark() = next;
        }
        Ok(())
    }

    fn is_owed_a_delete(&self, password: &ProxyPassword) -> bool {
        password.mark().is_owed_a_delete(&self.get().proxy)
    }

    /// The settings in effect with the layer of each value, and what the
    /// mark says of the password.
    pub(crate) fn view(&self, password: &ProxyPassword) -> SettingsView {
        self.view_with(password.facts(&self.get().proxy))
    }
}

/// The mark once a password for the proxy `bound` names is saved: one
/// for the proxy in effect, or, if that changed during the call, one owed
/// a delete.
fn saved(proxy: &ProxyKeys, bound: String) -> Mark {
    if binding(proxy) == bound {
        return Mark {
            is_held: true,
            binding: Some(bound),
            ..Mark::default()
        };
    }
    Mark {
        is_held: true,
        pending: Some(Cause::Write),
        ..Mark::default()
    }
}

/// `mark` while its password, cleared by hand, waits on the delete: never
/// sent again.
fn owed(mark: &Mark) -> Mark {
    Mark {
        binding: None,
        ..mark.clone()
    }
}

/// A password that is none or longer than its bound, refused without its text.
fn check_length(password: &Secret) -> Result<(), AppError> {
    let bytes = password.expose().len();
    if bytes == 0 {
        return Err(AppError::Password(PasswordRefusal::Empty));
    }
    if bytes > MAX_PROXY_PASSWORD_BYTES {
        return Err(AppError::Password(PasswordRefusal::TooLong));
    }
    Ok(())
}
