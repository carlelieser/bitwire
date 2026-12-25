//! What the engine warns of once, in its log, as it starts: each warning
//! a fixed variant of fixed words, never text from a layer (ARCHITECTURE
//! §12.4).

use std::fmt;

use bw_core::proxy::ProxyUse;

use crate::Settings;

const PROXY_NOT_SET: &str =
    "A manual proxy is on without a host or port, so downloads that would use it can't connect.";

/// A state the engine starts in that it warns of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartWarning {
    /// Manual proxy mode without a host or port: a download that would use
    /// the proxy fails as `proxy_not_set` (F-2.5).
    ProxyNotSet,
}

impl StartWarning {
    /// The warning `settings` start with, if any.
    pub(crate) fn of(settings: &Settings) -> Option<Self> {
        let using = settings.proxy.settings().using;
        matches!(using, ProxyUse::Unusable).then_some(Self::ProxyNotSet)
    }
}

/// The lines a start writes to the engine log: `owed`, the start's other
/// warnings, then those of `settings`.
pub(crate) fn lines(owed: Vec<String>, settings: &Settings) -> impl Iterator<Item = String> + use<> {
    let more = StartWarning::of(settings).map(|warning| warning.to_string());
    owed.into_iter().chain(more)
}

impl fmt::Display for StartWarning {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::ProxyNotSet => PROXY_NOT_SET,
        })
    }
}
