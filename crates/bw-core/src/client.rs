pub type Prefix = [u8; 8];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComponentTooLarge {
    pub component: u64,
}

pub const fn prefix_for(major: u64, minor: u64, patch: u64, pre: &str) -> Result<Prefix, ComponentTooLarge> {
    let Ok(major) = digit(major) else {
        return Err(ComponentTooLarge { component: major });
    };
    let Ok(minor) = digit(minor) else {
        return Err(ComponentTooLarge { component: minor });
    };
    let Ok(patch) = digit(patch) else {
        return Err(ComponentTooLarge { component: patch });
    };
    let kind = if pre.is_empty() { b'0' } else { b'Z' };
    Ok([b'-', b'B', b'V', major, minor, patch, kind, b'-'])
}

const fn digit(component: u64) -> Result<u8, ComponentTooLarge> {
    match component {
        0..=9 => Ok(b'0' + component as u8),
        10..=35 => Ok(b'A' + (component - 10) as u8),
        _ => Err(ComponentTooLarge { component }),
    }
}

const fn number(text: &str) -> u64 {
    let bytes = text.as_bytes();
    let mut value = 0;
    let mut index = 0;
    while index < bytes.len() {
        value = value * 10 + (bytes[index] - b'0') as u64;
        index += 1;
    }
    value
}

const PREFIX: Prefix = match prefix_for(
    number(env!("CARGO_PKG_VERSION_MAJOR")),
    number(env!("CARGO_PKG_VERSION_MINOR")),
    number(env!("CARGO_PKG_VERSION_PATCH")),
    env!("CARGO_PKG_VERSION_PRE"),
) {
    Ok(prefix) => prefix,
    Err(_) => panic!("a version component is past 35 and has no peer-id character"),
};

pub fn client_prefix() -> &'static str {
    const TEXT: &str = match str::from_utf8(&PREFIX) {
        Ok(text) => text,
        Err(_) => panic!("the prefix is ASCII"),
    };
    TEXT
}

pub fn client_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
