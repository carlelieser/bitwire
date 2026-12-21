//! Notifications on Linux through the desktop's notification server on the
//! session bus (`org.freedesktop.Notifications`). One connection shows them
//! all and one task hears every answer, so a notification nobody touches
//! holds nothing but its place in the notifier (ARCHITECTURE §13).

use std::collections::{HashMap, VecDeque};
use std::sync::{LazyLock, Mutex, PoisonError};

use futures_lite::StreamExt as _;
use tauri::AppHandle;
use tokio::sync::OnceCell;
use zbus::zvariant::Value;
use zbus::{Connection, MatchRule, MessageStream};

use super::content::{Notification, Response};
use super::notifier::{ANSWERABLE, MAX_WAITING};
use super::{Permission, answer};

const SERVER: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
/// What the specification calls activating the notification itself.
const DEFAULT: &str = "default";

static BUS: OnceCell<Connection> = OnceCell::const_new();
static SHOWN: LazyLock<Mutex<Shown>> = LazyLock::new(Mutex::default);

/// The server's id of each notification shown and Bitwire's, oldest first;
/// as many as the notifier remembers.
#[derive(Default)]
struct Shown(VecDeque<(u32, String)>);

impl Shown {
    fn put(&mut self, server_id: u32, id: String) {
        self.0.push_back((server_id, id));
        if self.0.len() > MAX_WAITING {
            self.0.pop_front();
        }
    }

    /// Bitwire's id for an answer. An action comes before the close that
    /// follows it; the close forgets the id.
    fn bitwire_id(&mut self, server_id: u32, response: &Response) -> Option<String> {
        let at = self.0.iter().position(|(shown_id, _)| *shown_id == server_id)?;
        if *response == Response::Closed {
            return self.0.remove(at).map(|(_, id)| id);
        }
        self.0.get(at).map(|(_, id)| id.clone())
    }
}

fn shown() -> std::sync::MutexGuard<'static, Shown> {
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn failed(error: &zbus::Error) -> String {
    format!("Bitwire can't show a notification: {error}.")
}

/// The specification gives no way to ask whether notifications are on.
#[allow(clippy::unused_async)]
pub async fn permission(_app: &AppHandle) -> Result<Permission, String> {
    Ok(Permission::Unreported)
}

pub async fn show(app: &AppHandle, notification: &Notification) -> Result<(), String> {
    let bus = BUS
        .get_or_try_init(|| connect(app.clone()))
        .await
        .map_err(|error| failed(&error))?;
    let content = &notification.content;
    let mut actions = vec![DEFAULT, ""];
    for action in &content.actions {
        actions.extend([action.id, action.label]);
    }
    let hints: HashMap<&str, Value<'_>> = HashMap::new();
    let arguments = (
        "Bitwire",
        0u32,
        "",
        content.title.as_str(),
        content.body.as_str(),
        actions,
        hints,
        i32::try_from(ANSWERABLE.as_millis()).unwrap_or(i32::MAX),
    );
    let reply = bus
        .call_method(Some(SERVER), PATH, Some(SERVER), "Notify", &arguments)
        .await
        .map_err(|error| failed(&error))?;
    let server_id: u32 = reply.body().deserialize().map_err(|error| failed(&error))?;
    shown().put(server_id, notification.id.clone());
    Ok(())
}

/// Opens the connection, and starts the one task that hears every answer on it.
async fn connect(app: AppHandle) -> zbus::Result<Connection> {
    let bus = Connection::session().await?;
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(SERVER)?
        .path(PATH)?
        .build();
    let mut answers = MessageStream::for_match_rule(rule, &bus, None).await?;
    tauri::async_runtime::spawn(async move {
        while let Some(Ok(message)) = answers.next().await {
            hear(&app, &message);
        }
    });
    Ok(bus)
}

fn hear(app: &AppHandle, message: &zbus::Message) {
    let header = message.header();
    let body = message.body();
    let heard = match header.member().map(|member| member.as_str()) {
        Some("ActionInvoked") => body
            .deserialize::<(u32, String)>()
            .ok()
            .map(|(id, key)| (id, response_of(key))),
        Some("NotificationClosed") => body
            .deserialize::<(u32, u32)>()
            .ok()
            .map(|(id, _)| (id, Response::Closed)),
        _ => None,
    };
    let Some((server_id, response)) = heard else {
        return;
    };
    let id = shown().bitwire_id(server_id, &response);
    if let Some(id) = id {
        answer(app, &id, response);
    }
}

fn response_of(key: String) -> Response {
    if key == DEFAULT {
        Response::Default
    } else {
        Response::Action(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_notification_itself_and_each_button_answer_as_themselves() {
        assert_eq!(response_of(DEFAULT.to_owned()), Response::Default);
        assert_eq!(
            response_of("open".to_owned()),
            Response::Action("open".to_owned())
        );
    }

    #[test]
    fn an_answer_finds_bitwires_id_and_the_close_after_it_forgets_it() {
        let mut shown = Shown::default();
        shown.put(7, "bitwire-1".to_owned());

        let action = shown.bitwire_id(7, &Response::Action("open".to_owned()));
        let closed = shown.bitwire_id(7, &Response::Closed);
        let after = shown.bitwire_id(7, &Response::Default);

        assert_eq!(
            (action.as_deref(), closed.as_deref(), after),
            (Some("bitwire-1"), Some("bitwire-1"), None)
        );
    }

    #[test]
    fn only_as_many_as_the_notifier_remembers_are_kept() {
        let mut shown = Shown::default();
        for server_id in 0..=u32::try_from(MAX_WAITING).expect("fits") {
            shown.put(server_id, format!("bitwire-{server_id}"));
        }

        assert_eq!(shown.bitwire_id(0, &Response::Default), None);
        assert_eq!(
            shown.bitwire_id(1, &Response::Default).as_deref(),
            Some("bitwire-1")
        );
    }
}
