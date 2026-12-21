//! Notifications on Linux through the desktop's notification server on the
//! session bus (`org.freedesktop.Notifications`). One connection shows them
//! all and one task hears every answer, so a notification nobody touches
//! holds nothing but its place in the notifier. The server cannot start
//! Bitwire to answer one, so those still shown are closed when it quits
//! (ARCHITECTURE §13).

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

use futures_lite::StreamExt as _;
use tauri::AppHandle;
use tokio::sync::OnceCell;
use zbus::zvariant::Value;
use zbus::{Connection, MatchRule, MessageStream};

use super::content::{Answer, Notification, Response};
use super::notifier::{ANSWERABLE, AT_QUIT};
use super::shown::{DEFAULT_ACTION, Heard, Shown, response_of};
use super::{Permission, answer};

const SERVER: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

static BUS: OnceCell<Connection> = OnceCell::const_new();
static SHOWN: LazyLock<Mutex<Shown>> = LazyLock::new(Mutex::default);

fn shown() -> std::sync::MutexGuard<'static, Shown> {
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn failed(error: &zbus::Error) -> String {
    format!("Bitwire can't show a notification: {error}.")
}

/// Nothing to ready: the system knows the app from its bundle or its bus name.
pub fn start(_app: &AppHandle) {}

/// Closes each notification still shown, on the server that showed it,
/// waiting no longer than [`AT_QUIT`] for servers that do not answer.
pub fn stop(_app: &AppHandle) {
    let Some(bus) = BUS.get() else {
        return;
    };
    let shown = shown().take_all();
    // The timer needs the runtime, so it starts inside it.
    let is_closed = tauri::async_runtime::block_on(async {
        tokio::time::timeout(AT_QUIT, close_all(bus, shown)).await.is_ok()
    });
    if !is_closed {
        eprintln!("bitwire: the notification server did not answer as Bitwire quit");
    }
}

async fn close_all(bus: &Connection, shown: Vec<(u32, String)>) {
    for (server_id, server) in shown {
        let closed = bus
            .call_method(
                Some(server.as_str()),
                PATH,
                Some(SERVER),
                "CloseNotification",
                &(server_id,),
            )
            .await;
        if let Err(error) = closed {
            eprintln!("bitwire: can't close a notification as Bitwire quits: {error}");
        }
    }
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
    let mut actions = vec![DEFAULT_ACTION, ""];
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
    let server = reply
        .header()
        .sender()
        .map(ToString::to_string)
        .unwrap_or_default();
    shown().put(server_id, server, notification.id.clone());
    Ok(())
}

/// Opens the connection, and starts the one task that hears every answer
/// on it for as long as the app runs; a message it can't take is skipped.
async fn connect(app: AppHandle) -> zbus::Result<Connection> {
    let bus = Connection::session().await?;
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(SERVER)?
        .interface(SERVER)?
        .path(PATH)?
        .build();
    let mut answers = MessageStream::for_match_rule(rule, &bus, None).await?;
    tauri::async_runtime::spawn(async move {
        while let Some(message) = answers.next().await {
            if let Ok(message) = message {
                hear(&app, &message);
            }
        }
    });
    Ok(bus)
}

fn hear(app: &AppHandle, message: &zbus::Message) {
    let header = message.header();
    let body = message.body();
    let answered = match header.member().map(|member| member.as_str()) {
        Some("ActionInvoked") => body
            .deserialize::<(u32, String)>()
            .ok()
            .map(|(id, key)| (id, response_of(&key))),
        Some("NotificationClosed") => body
            .deserialize::<(u32, u32)>()
            .ok()
            .map(|(id, _)| (id, Response::Closed)),
        _ => None,
    };
    let (Some((server_id, response)), Some(sender)) = (answered, header.sender()) else {
        return;
    };
    let heard = Heard {
        server_id,
        sender: sender.to_string(),
        response,
    };
    let id = shown().bitwire_id(&heard);
    if let Some(id) = id {
        answer(app, &Answer::in_run(id, heard.response));
    }
}
