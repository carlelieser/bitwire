//! A resolver plugin that does what its input names, so the plugin host's
//! tests can run its lifecycle and guards against a real toolchain's
//! output: `fixture:kv` stores and reads back a value, `fixture:log`
//! writes a line, `fixture:loop` never returns, and `fixture:alloc:<n>`
//! fills `n` bytes of memory. `init` refuses, traps, or sleeps for a year
//! when its settings hold `"refuse"`, `"trap"`, or `"sleep"`; `shutdown`
//! and `on-uninstall` each write a line.

wit_bindgen::generate!({
    path: "../../../../wit",
    world: "resolver-plugin",
    generate_all,
});

use bitwire::plugin::kv;
use bitwire::plugin::log::{Level, write};
use bitwire::plugin::types::PluginError;
use exports::bitwire::plugin::lifecycle;
use exports::bitwire::plugin::resolver::{self, Locator, ResolveRequest, Resolution};

struct Fixture;

fn resolved(title: String) -> Resolution {
    Resolution {
        title: Some(title),
        resources: Vec::new(),
        post: Vec::new(),
        meta: Vec::new(),
        extra: Vec::new(),
    }
}

fn round_trip() -> Result<Resolution, PluginError> {
    let failed = |error: bitwire::plugin::types::HostError| PluginError::Fatal(format!("{error:?}"));
    kv::set("fixture", b"kept", None).map_err(failed)?;
    let read = kv::get("fixture").map_err(failed)?;
    let title = if read.as_deref() == Some(b"kept".as_slice()) { "kv kept" } else { "kv lost" };
    Ok(resolved(title.to_owned()))
}

fn filled(bytes: usize) -> Resolution {
    let mut memory = vec![0_u8; bytes];
    memory.iter_mut().step_by(4096).for_each(|byte| *byte = 1);
    let touched = memory.iter().step_by(4096).filter(|byte| **byte == 1).count();
    resolved(format!("filled {touched} pages"))
}

fn spin() -> Resolution {
    let mut turns = 0_u64;
    loop {
        turns = std::hint::black_box(turns.wrapping_add(1));
    }
}

impl resolver::Guest for Fixture {
    fn resolve(request: ResolveRequest) -> Result<Resolution, PluginError> {
        let Locator::Url(url) = request.input else {
            return Err(PluginError::NotApplicable);
        };
        match url.as_str() {
            "fixture:kv" => round_trip(),
            "fixture:log" => {
                write(Level::Info, "fixture resolves");
                Ok(resolved("logged".to_owned()))
            }
            "fixture:loop" => Ok(spin()),
            other => match other.strip_prefix("fixture:alloc:").map(str::parse) {
                Some(Ok(bytes)) => Ok(filled(bytes)),
                _ => Err(PluginError::NotApplicable),
            },
        }
    }
}

impl lifecycle::Guest for Fixture {
    fn init(settings_json: String) -> Result<(), String> {
        if settings_json.contains("\"refuse\"") {
            return Err("asked to refuse".to_owned());
        }
        if settings_json.contains("\"trap\"") {
            std::process::abort();
        }
        if settings_json.contains("\"sleep\"") {
            std::thread::sleep(std::time::Duration::from_secs(365 * 24 * 60 * 60));
        }
        write(Level::Info, "fixture starts");
        Ok(())
    }

    fn on_settings_changed(_settings_json: String) -> Result<(), String> {
        Ok(())
    }

    fn migrate(_from_version: String) -> Result<(), String> {
        Ok(())
    }

    fn shutdown() {
        write(Level::Info, "fixture stops");
    }

    fn on_uninstall() {
        write(Level::Info, "fixture uninstalled");
    }
}

export!(Fixture);
