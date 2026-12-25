//! The Linux half: asks the StatusNotifierWatcher whether a host is
//! registered, and asks again at each signal [`heard`] says may change
//! that. It decides nothing itself.

use futures_lite::StreamExt as _;
use tokio::sync::mpsc::UnboundedSender;
use zbus::zvariant::OwnedValue;
use zbus::{Connection, MatchRule, MessageStream};

use super::{Heard, heard};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const BUS: &str = "org.freedesktop.DBus";

/// Tells `tell` whether a host is there, first now and then at each change,
/// for as long as the session bus answers; no host once it fails.
pub(super) fn follow(tell: UnboundedSender<bool>) {
    tauri::async_runtime::spawn(async move {
        if watch(&tell).await.is_err() {
            say(&tell, false);
        }
    });
}

async fn watch(tell: &UnboundedSender<bool>) -> zbus::Result<()> {
    let session = Connection::session().await?;
    let owners = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(BUS)?
        .interface(BUS)?
        .member("NameOwnerChanged")?
        .arg(0, WATCHER)?
        .build();
    let hosts = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(WATCHER)?
        .path(WATCHER_PATH)?
        .build();
    let owners = MessageStream::for_match_rule(owners, &session, None).await?;
    let mut signals = owners.or(MessageStream::for_match_rule(hosts, &session, None).await?);
    // Asked once listening, so nothing between the two is missed.
    say(tell, is_registered(&session).await);
    while let Some(signal) = signals.next().await {
        let Ok(signal) = signal else { continue };
        let header = signal.header();
        let member = header.member().map_or("", |member| member.as_str());
        let owner = signal.body().deserialize::<(String, String, String)>().ok();
        match heard(member, owner.as_ref().map(|(_, _, owner)| owner.as_str())) {
            Some(Heard::AskAgain) => say(tell, is_registered(&session).await),
            Some(Heard::Gone) => say(tell, false),
            None => {}
        }
    }
    Ok(())
}

/// Whether a host is registered now, on a connection of its own; `false`
/// also when the session bus can't be asked.
pub(crate) async fn is_present() -> bool {
    match Connection::session().await {
        Ok(session) => is_registered(&session).await,
        Err(_) => false,
    }
}

/// Once the send fails the app no longer listens, and nothing is left to
/// tell.
fn say(tell: &UnboundedSender<bool>, is_present: bool) {
    let _ = tell.send(is_present);
}

/// `false` also when the watcher can't be asked.
async fn is_registered(session: &Connection) -> bool {
    ask(session).await.unwrap_or(false)
}

async fn ask(session: &Connection) -> zbus::Result<bool> {
    let reply = session
        .call_method(
            Some(WATCHER),
            WATCHER_PATH,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(WATCHER, "IsStatusNotifierHostRegistered"),
        )
        .await?;
    let value: OwnedValue = reply.body().deserialize()?;
    Ok(bool::try_from(value)?)
}
