//! The **Plugins** submenu: the actions
//! plugins place in the tray. The main window sends them; a native menu never
//! trusts what a web view says, so every text is cleaned and cut here again.

use bw_core::text;
use serde::{Deserialize, Serialize};
use tauri::ipc::{InvokeBody, Request};
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};

use super::Tray;
use super::face::{Action, Entry};
use crate::window;

pub const MAX_ITEMS: usize = 32;
pub const MAX_TEXT: usize = 80;
const MAX_TOKEN: usize = 24;
/// Bytes of the list the window sends, checked before parsing; over twice
/// the most the window can legitimately send.
pub const MAX_BODY: usize = 64 * 1024;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub name: String,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub token: String,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listed(Vec<Group>);

impl Listed {
    pub const fn none() -> Self {
        Self(Vec::new())
    }

    pub fn clean(sent: Vec<Group>) -> Self {
        let mut tokens = Vec::new();
        Self(
            sent.into_iter()
                .filter_map(|group| keep(group, &mut tokens))
                .collect(),
        )
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn tokens(&self) -> Vec<String> {
        let items = self.0.iter().flat_map(|group| &group.items);
        items.map(|item| item.token.clone()).collect()
    }
}

fn keep(group: Group, tokens: &mut Vec<String>) -> Option<Group> {
    let name = plain(&group.name);
    let mut items = Vec::new();
    for item in group.items {
        if tokens.len() >= MAX_ITEMS {
            break;
        }
        let label = plain(&item.label);
        let is_listed = tokens.contains(&item.token);
        let is_shown = is_token(&item.token) && !label.is_empty();
        if is_shown && !is_listed {
            tokens.push(item.token.clone());
            items.push(Item {
                token: item.token,
                label,
            });
        }
    }
    (!name.is_empty() && !items.is_empty()).then_some(Group { name, items })
}

pub fn submenu(listed: &Listed, is_connected: bool) -> Option<Entry> {
    if !is_connected || listed.is_empty() {
        return None;
    }
    let mut entries = Vec::new();
    for (index, group) in listed.0.iter().enumerate() {
        if index > 0 {
            entries.push(Entry::Separator);
        }
        entries.push(Entry::Item {
            text: group.name.clone(),
            action: None,
        });
        entries.extend(group.items.iter().map(|item| Entry::Item {
            text: item.label.clone(),
            action: Some(Action::Plugin(item.token.clone())),
        }));
    }
    Some(Entry::Submenu {
        text: "Plugins".to_owned(),
        entries,
    })
}

/// A token is a generation and an index, as `3.0`.
pub fn is_token(text: &str) -> bool {
    let is_number = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    text.len() <= MAX_TOKEN
        && text
            .split_once('.')
            .is_some_and(|(generation, index)| is_number(generation) && is_number(index))
}

/// A label as the window shows it (`shownText` there; both read the cases in
/// api/plugin-ui-cases.json): cleaned, then cut at `MAX_TEXT` characters.
fn plain(raw: &str) -> String {
    text::shown_within(raw, MAX_TEXT)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Refused {
    NotMainWindow,
    NotBytes,
    TooLarge { limit: usize },
    Malformed,
}

pub fn read(body: &[u8]) -> Result<Vec<Group>, Refused> {
    if body.len() > MAX_BODY {
        return Err(Refused::TooLarge { limit: MAX_BODY });
    }
    serde_json::from_slice(body).map_err(|_| Refused::Malformed)
}

impl Tray {
    pub fn set_plugins(&self, body: &[u8]) -> Result<Vec<String>, Refused> {
        let listed = Listed::clean(read(body)?);
        let tokens = listed.tokens();
        self.change(|known| known.plugins = listed);
        Ok(tokens)
    }

    pub fn clear_plugins(&self) {
        self.change(|known| known.plugins = Listed::none());
    }
}

/// A command's own macro cannot be named from outside the crate.
pub fn handler<R: Runtime>() -> impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![set_tray_plugins]
}

/// A new main-window page clears what the old one listed, however it ended.
pub fn on_page_load<R: Runtime>(app: &AppHandle<R>, label: &str, event: PageLoadEvent) {
    if label == window::MAIN && event == PageLoadEvent::Started {
        app.state::<Tray>().clear_plugins();
    }
}

/// Answers the tokens the menu lists: the window runs no other.
#[tauri::command]
pub fn set_tray_plugins<R: Runtime>(
    app: AppHandle<R>,
    window: WebviewWindow<R>,
    request: Request<'_>,
) -> Result<Vec<String>, Refused> {
    if window.label() != window::MAIN {
        return Err(Refused::NotMainWindow);
    }
    let InvokeBody::Raw(body) = request.body() else {
        return Err(Refused::NotBytes);
    };
    app.state::<Tray>().set_plugins(body)
}
