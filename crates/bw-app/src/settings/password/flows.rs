//! Each flow commits the mark that covers its store call first, makes the
//! call holding no settings lock, then commits the mark its result leaves.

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

    /// The password is unsaved, and said so, before the delete; one the
    /// store does not delete is never sent again, and its delete is owed.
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

    pub(crate) fn view(&self, password: &ProxyPassword) -> SettingsView {
        self.view_with(password.facts(&self.get().proxy))
    }
}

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

fn owed(mark: &Mark) -> Mark {
    Mark {
        binding: None,
        ..mark.clone()
    }
}

/// The refusal never carries the password's text.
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
