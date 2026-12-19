//! Whether the Linux desktop has a StatusNotifierItem host to show the tray
//! icon. GNOME has none without an extension.

use zbus::Connection;
use zbus::zvariant::OwnedValue;

const WATCHER: &str = "org.kde.StatusNotifierWatcher";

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
