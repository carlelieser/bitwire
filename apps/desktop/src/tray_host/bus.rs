//! The Linux half: asks the StatusNotifierWatcher whether a host is
//! registered, and asks again at each signal [`heard`] says may change
//! that. It decides nothing itself.

use futures_lite::{Stream, StreamExt as _};
use tokio::sync::mpsc::UnboundedSender;
use zbus::zvariant::OwnedValue;
use zbus::{Connection, MatchRule, Message, MessageStream};

use super::{ANSWER_PATIENCE, Heard, SIGNALS, answered_in_time, heard};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const BUS: &str = "org.freedesktop.DBus";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// Tells `tell` whether a host is there, first now and then at each change,
/// for as long as the session bus answers. Its end tells nothing: the
/// caller then says no host ([`super::SystemTrayHost::following`]).
pub(super) async fn watch(tell: UnboundedSender<bool>) {
    let _ = follow(&tell).await;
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

/// The [`SIGNALS`], in their order there, each about the watcher alone, so
/// no item's signal fills a queue.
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

/// A rule for the signal `member` of `interface` on the watcher's path.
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

/// A session-bus connection whose method calls end after
/// [`ANSWER_PATIENCE`]: the one connection builder of the watch and of each
/// question.
async fn session() -> zbus::Result<Connection> {
    zbus::connection::Builder::session()?
        .method_timeout(ANSWER_PATIENCE)
        .build()
        .await
}

/// Whether a host is registered now, on a connection of its own; `false`
/// also when the session bus can't be asked. Each call stands alone and ends
/// within [`ANSWER_PATIENCE`] altogether (connecting included): its future is
/// dropped then, and the connection, which lives only inside it, is closed
/// with it, on every path.
pub(crate) async fn is_present() -> bool {
    answered_in_time(async {
        match session().await {
            Ok(session) => is_registered(&session).await,
            Err(_) => false,
        }
    })
    .await
}

/// Once the send fails the app no longer listens, and nothing is left to
/// tell.
fn say(tell: &UnboundedSender<bool>, is_present: bool) {
    let _ = tell.send(is_present);
}

/// `false` also when the watcher can't be asked, or does not answer in
/// time.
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
