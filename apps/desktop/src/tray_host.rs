//! Whether the Linux desktop has a StatusNotifierItem host to show the tray
//! icon, and when one comes. GNOME has none without an extension.

use futures_lite::StreamExt as _;
use zbus::zvariant::OwnedValue;
use zbus::{Connection, MatchRule, MessageStream};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const BUS: &str = "org.freedesktop.DBus";

/// `false` also when the session bus can't be asked.
pub async fn is_present() -> bool {
    ask().await.unwrap_or(false)
}

async fn ask() -> zbus::Result<bool> {
    let session = Connection::session().await?;
    let reply = session
        .call_method(
            Some(WATCHER),
            "/StatusNotifierWatcher",
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(WATCHER, "IsStatusNotifierHostRegistered"),
        )
        .await?;
    let value: OwnedValue = reply.body().deserialize()?;
    Ok(bool::try_from(value)?)
}

/// Ends once the StatusNotifierWatcher has an owner on the session bus, or
/// a host is there already; never where the bus can't be watched. The tray
/// icon (ksni) registers itself with a watcher that comes later.
pub async fn appeared() {
    if !matches!(watch().await, Ok(true)) {
        std::future::pending::<()>().await;
    }
}

/// `true` once the watcher has an owner; `false` if the bus stops telling.
async fn watch() -> zbus::Result<bool> {
    let session = Connection::session().await?;
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(BUS)?
        .interface(BUS)?
        .member("NameOwnerChanged")?
        .arg(0, WATCHER)?
        .build();
    let mut changes = MessageStream::for_match_rule(rule, &session, None).await?;
    // One that came between the start's own check and this watch.
    if is_present().await {
        return Ok(true);
    }
    while let Some(change) = changes.next().await {
        let Ok(change) = change else { continue };
        let (_name, _old, owner): (String, String, String) = change.body().deserialize()?;
        if !owner.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}
