//! The `proxy.*` keys (FEATURES F-2.5, ARCHITECTURE §12.4).

use std::ops::RangeInclusive;

use bw_core::net::is_blocked_port;
use bw_core::proxy::{Bypass, ProxyField, ProxyMode, proxy_host};
use serde_json::Value;
use url::Host;

use super::conflicts::Conflict;
use super::keys::{Key, Kind};
use super::parse::{Reason, Refusal, choice, count};
use crate::Settings;

const PORTS: RangeInclusive<u16> = 1..=65_535;
const MAX_USER_BYTES: usize = 256;

pub(super) const MODE: Key = Key {
    name: "proxy.mode",
    kind: Kind::Text,
    kept_by_reset_all: false,
    set: |settings, value| {
        settings.proxy.mode = choice(value)?;
        Ok(())
    },
};

pub(super) const KIND: Key = Key {
    name: "proxy.manual.type",
    kind: Kind::Text,
    kept_by_reset_all: false,
    set: |settings, value| {
        settings.proxy.kind = choice(value)?;
        Ok(())
    },
};

pub(super) const HOST: Key = Key {
    name: "proxy.manual.host",
    kind: Kind::Text,
    kept_by_reset_all: false,
    set: |settings, value| {
        settings.proxy.host = host(value)?;
        Ok(())
    },
};

pub(super) const PORT: Key = Key {
    name: "proxy.manual.port",
    kind: Kind::Number,
    kept_by_reset_all: false,
    set: |settings, value| {
        settings.proxy.port = port(value)?;
        Ok(())
    },
};

pub(super) const REMOTE_DNS: Key = Key {
    name: "proxy.remote_dns",
    kind: Kind::Switch,
    kept_by_reset_all: false,
    set: |settings, value| {
        settings.proxy.remote_dns = value.as_bool().ok_or("must be true or false")?;
        Ok(())
    },
};

pub(super) const USER: Key = Key {
    name: "proxy.manual.user",
    kind: Kind::Text,
    kept_by_reset_all: false,
    set: |settings, value| {
        settings.proxy.user = user(value)?;
        Ok(())
    },
};

pub(super) const BYPASS: Key = Key {
    name: "proxy.bypass",
    kind: Kind::List,
    kept_by_reset_all: false,
    set: |settings, value| {
        settings.proxy.bypass = bypass(value)?;
        Ok(())
    },
};

/// Whether `name` is one of the keys manual mode's need of a host and
/// port is about.
pub(super) fn takes_part(name: &str) -> bool {
    [MODE.name, HOST.name, PORT.name].contains(&name)
}

/// Manual mode needs the proxy's host and port. Checked on a change of a
/// key that [`takes_part`] only: without them, the proxy fails closed.
pub(super) fn conflict(settings: &Settings) -> Option<Conflict> {
    let keys = &settings.proxy;
    if keys.mode != ProxyMode::Manual {
        return None;
    }
    let (missing, field) = match (&keys.host, keys.port) {
        (None, _) => (HOST.name, ProxyField::Host),
        (_, None) => (PORT.name, ProxyField::Port),
        _ => return None,
    };
    Some(Conflict {
        first: MODE.name,
        second: missing,
        reason: "is manual without",
        field: Some(field),
    })
}

fn host(value: &Value) -> Result<Option<Host<String>>, Reason> {
    if value.is_null() {
        return Ok(None);
    }
    let text = value.as_str().ok_or("must be a host name or IP address")?;
    proxy_host(text).map(Some).map_err(|invalid| invalid.to_string())
}

fn port(value: &Value) -> Result<Option<u16>, Refusal> {
    if value.is_null() {
        return Ok(None);
    }
    let port = count(value, &PORTS)?;
    if is_blocked_port(port) {
        // Named by its key, never its value: the value is the person's (A-123).
        let reason = "is on the blocked-port list".to_owned();
        return Err(Refusal::Proxy(ProxyField::Port, reason));
    }
    Ok(Some(port))
}

fn user(value: &Value) -> Result<Option<String>, Reason> {
    if value.is_null() {
        return Ok(None);
    }
    let text = value.as_str().ok_or("must be text")?;
    if text.is_empty() {
        return Err("is empty".to_owned());
    }
    if text.len() > MAX_USER_BYTES {
        return Err(format!("may hold at most {MAX_USER_BYTES} bytes"));
    }
    Ok(Some(text.to_owned()))
}

fn bypass(value: &Value) -> Result<Bypass, Reason> {
    let not_a_list = "must be a list of hosts, *.domains, addresses, or address ranges";
    let entries = value.as_array().ok_or(not_a_list)?;
    let texts = entries
        .iter()
        .map(|entry| entry.as_str().ok_or(not_a_list))
        .collect::<Result<Vec<_>, _>>()?;
    Bypass::parse(texts).map_err(|invalid| invalid.to_string())
}
