//! The engine process this shell keeps as a connection opens (#443).

use super::Started;

/// What the shell keeps of the engine it started, `kept`, once a connection
/// opened and found `started`: none was started when the connection found
/// an engine already running, which is `kept` while it runs. Whatever is
/// not kept is collected once it ends ([`Started::reap`]), never ended.
pub fn kept(kept: Option<Started>, started: Option<Started>) -> Option<Started> {
    let Some(mut previous) = kept else {
        return started;
    };
    let is_running = matches!(previous.try_wait(), Ok(None));
    if started.is_none() && is_running {
        return Some(previous);
    }
    previous.reap();
    started
}
