//! The Linux half: asks the StatusNotifierWatcher whether a host is
//! registered, and asks again at each signal [`heard`] says may change
//! that. It decides nothing itself.

use std::time::Duration;

use futures_lite::{Stream, StreamExt as _};
use tokio::sync::mpsc::UnboundedSender;
use zbus::zvariant::OwnedValue;
use zbus::{Connection, MatchRule, Message, MessageStream};

use super::{ANSWER_PATIENCE, Heard, SIGNALS, answered_in_time, heard};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const BUS: &str = "org.freedesktop.DBus";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

pub(super) const FIRST_RETRY: Duration = Duration::from_secs(1);
pub(super) const LONGEST_RETRY: Duration = Duration::from_secs(60);

/// Follows the bus again after an attempt ends, doubling the wait between
/// attempts up to [`LONGEST_RETRY`]. Each end says no host, so a drop is
/// counted at once and a host is only re-armed by a fresh
/// `IsStatusNotifierHostRegistered` answer on a new connection.
pub(super) async fn watch(tell: UnboundedSender<bool>) {
    let mut wait = FIRST_RETRY;
    loop {
        let _ = follow(&tell).await;
        if tell.send(false).is_err() {
            return;
        }
        tokio::time::sleep(wait).await;
        wait = next_wait(wait);
    }
}

pub(super) fn next_wait(wait: Duration) -> Duration {
    (wait * 2).min(LONGEST_RETRY)
}

async fn follow(tell: &UnboundedSender<bool>) -> zbus::Result<()> {
    let session = session().await?;
    let mut signals = signals(&session).await?;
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

/// Each rule is about the watcher alone, so no item's signal fills a queue.
async fn signals(session: &Connection) -> zbus::Result<impl Stream<Item = zbus::Result<Message>> + Unpin> {
    let [
        owner_changed,
        host_registered,
        host_unregistered,
        properties_changed,
    ] = SIGNALS;
    let owners = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(BUS)?
        .interface(BUS)?
        .member(owner_changed)?
        .arg(0, WATCHER)?
        .build();
    let properties = watcher_signal(PROPERTIES, properties_changed)?
        .arg(0, WATCHER)?
        .build();
    let registered = watcher_signal(WATCHER, host_registered)?.build();
    let unregistered = watcher_signal(WATCHER, host_unregistered)?.build();
    let owners = MessageStream::for_match_rule(owners, session, None).await?;
    let registered = MessageStream::for_match_rule(registered, session, None).await?;
    let unregistered = MessageStream::for_match_rule(unregistered, session, None).await?;
    let properties = MessageStream::for_match_rule(properties, session, None).await?;
    Ok(owners.or(registered).or(unregistered).or(properties))
}

fn watcher_signal(
    interface: &'static str,
    member: &'static str,
) -> zbus::Result<zbus::match_rule::Builder<'static>> {
    MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(interface)?
        .path(WATCHER_PATH)?
        .member(member)
}

/// Method calls end after [`ANSWER_PATIENCE`].
async fn session() -> zbus::Result<Connection> {
    zbus::connection::Builder::session()?
        .method_timeout(ANSWER_PATIENCE)
        .build()
        .await
}

/// Ends within [`ANSWER_PATIENCE`] (connecting included); the connection is
/// closed with the dropped future.
pub(crate) async fn is_present() -> bool {
    answered_in_time(async {
        match session().await {
            Ok(session) => is_registered(&session).await,
            Err(_) => false,
        }
    })
    .await
}

/// A failed send means the app no longer listens.
fn say(tell: &UnboundedSender<bool>, is_present: bool) {
    let _ = tell.send(is_present);
}

async fn is_registered(session: &Connection) -> bool {
    ask(session).await.unwrap_or(false)
}

async fn ask(session: &Connection) -> zbus::Result<bool> {
    let reply = session
        .call_method(
            Some(WATCHER),
            WATCHER_PATH,
            Some(PROPERTIES),
            "Get",
            &(WATCHER, "IsStatusNotifierHostRegistered"),
        )
        .await?;
    let value: OwnedValue = reply.body().deserialize()?;
    Ok(bool::try_from(value)?)
}

#[cfg(test)]
mod tests {
    use super::{FIRST_RETRY, LONGEST_RETRY, next_wait};
    use std::time::Duration;

    #[test]
    fn retry_wait_doubles_and_stays_capped() {
        assert_eq!(next_wait(Duration::from_secs(1)), Duration::from_secs(2));
        assert_eq!(next_wait(Duration::from_secs(32)), LONGEST_RETRY);
        assert_eq!(next_wait(LONGEST_RETRY), LONGEST_RETRY);
        assert_eq!(FIRST_RETRY, Duration::from_secs(1));
    }
}
