//! `bitwire config`: the engine's settings by their dotted keys
//! (FEATURES F-5.2, ARCHITECTURE §12.4).

mod refusal;
mod render;
mod view;

use bw_core::api::settings::{SettingsResetParams, kind_of};
use serde_json::{Value, json};

use crate::cli::ConfigCommand;
use crate::connect::{Connect, Session};
use crate::console::Printed;
use crate::exit;
use crate::failure::Failure;
use view::Settings;

/// What a command prints, as text and as its `--json` document.
struct Reply {
    text: String,
    json: Value,
}

/// The reply, and on stderr, once, the warning of a settings file others
/// may read that its settings answer carried (P-139).
pub async fn run(
    command: &ConfigCommand,
    is_json: bool,
    connector: &impl Connect,
) -> Result<Printed, Failure> {
    for key in keys_of(command) {
        known(key)?;
    }
    let mut client = connector.connect().await?;
    let reply = match command {
        ConfigCommand::Show { effective } => show(&mut client, *effective).await?,
        ConfigCommand::Get { key } => get(&mut client, key).await?,
        ConfigCommand::Set { key, value } => set(&mut client, (key, value)).await?,
        ConfigCommand::Reset { keys } => reset(&mut client, keys).await?,
    };
    let out = if is_json {
        reply.json.to_string()
    } else {
        reply.text
    };
    Ok(Printed {
        notice: client.config_warning().map(str::to_owned),
        ..Printed::from(out)
    })
}

fn keys_of(command: &ConfigCommand) -> &[String] {
    match command {
        ConfigCommand::Show { .. } => &[],
        ConfigCommand::Get { key } | ConfigCommand::Set { key, .. } => std::slice::from_ref(key),
        ConfigCommand::Reset { keys } => keys,
    }
}

fn known(key: &str) -> Result<(), Failure> {
    match kind_of(key) {
        Some(_) => Ok(()),
        None => Err(Failure::new(exit::USAGE, format!("unknown setting '{key}'"))
            .hint("run 'bitwire config show' to list the settings.")),
    }
}

/// `--json` prints the view as `settings.get` answers it, sources and
/// policy included, so it validates against the OpenRPC result schema.
async fn show(client: &mut Session, is_effective: bool) -> Result<Reply, Failure> {
    let view = client.settings_get().await?;
    let settings = Settings::new(view.clone())?;
    Ok(Reply {
        text: render::show_text(&settings, is_effective),
        json: view,
    })
}

async fn get(client: &mut Session, key: &str) -> Result<Reply, Failure> {
    let settings = Settings::new(client.settings_get().await?)?;
    entry(&settings, key)
}

fn entry(settings: &Settings, key: &str) -> Result<Reply, Failure> {
    Ok(Reply {
        text: render::text_of(key, settings.held(key)?),
        json: render::entry_json(settings, key),
    })
}

async fn set(client: &mut Session, (key, text): (&str, &str)) -> Result<Reply, Failure> {
    let kind = kind_of(key).expect("the key was checked");
    let value = kind
        .value_of(text)
        .map_err(|refused| refusal::invalid(key, text, refusal::of_kind(refused)))?;
    let view = match client.call("settings.patch", json!({ key: value })).await {
        Ok(result) => result,
        Err(error) => return Err(refusal::of_change(error, (key, text), client).await),
    };
    client.heard(&view);
    entry(&Settings::new(view)?, key)
}

async fn reset(client: &mut Session, keys: &[String]) -> Result<Reply, Failure> {
    let named = (!keys.is_empty()).then(|| keys.to_vec());
    let params = SettingsResetParams { keys: named };
    let view = match client.settings_reset(&params).await {
        Ok(view) => view,
        Err(error) => return Err(refusal::of_reset(error, keys, client).await),
    };
    let settings = Settings::new(view.clone())?;
    let text = match keys {
        [] => render::reset_all_text(&settings),
        keys => render::lines(&settings, keys, false),
    };
    Ok(Reply { text, json: view })
}
