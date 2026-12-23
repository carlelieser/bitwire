//! The **Plugins** submenu (FEATURES §5 "Tray and menu bar"): the actions
//! plugins place in the tray. The main window sends them; a native menu never
//! trusts what a web view says, so every text is cleaned and cut here again.

use serde::{Deserialize, Serialize};
use tauri::ipc::{InvokeBody, Request};
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, Runtime, WebviewWindow};

use super::Tray;
use super::face::{Action, Entry};
use crate::window;

/// Items listed in all, whatever the plugins send.
pub const MAX_ITEMS: usize = 32;
/// Characters of a label or a plugin's name, as the window keeps them.
pub const MAX_TEXT: usize = 80;
/// Bytes of the token an item carries back.
const MAX_TOKEN: usize = 24;
const ELLIPSIS: char = '…';
/// Bytes of the list the window sends, read before any of it is parsed. The
/// window sends at most 32 actions, each a token (at most 24 bytes), a label
/// of at most 80 characters (320 bytes), and the JSON around them (about 40),
/// and a plugin's name of the same size above its actions: about 24,000 bytes,
/// so this leaves more than twice that.
pub const MAX_BODY: usize = 64 * 1024;

/// What the window sends for one plugin.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub name: String,
    pub items: Vec<Item>,
}

/// An action of a plugin; the token is echoed back when it is chosen.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub token: String,
    pub label: String,
}

/// The groups as the menu shows them: cleaned, cut, and within the bounds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listed(Vec<Group>);

impl Listed {
    pub const fn none() -> Self {
        Self(Vec::new())
    }

    /// Keeps what can be shown: an item with an empty label or a token that is
    /// not one, or a second with a token already listed, is dropped, and so is
    /// a plugin left with no name or no item.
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

    /// The tokens of the items listed, in the order they are listed.
    pub fn tokens(&self) -> Vec<String> {
        let items = self.0.iter().flat_map(|group| &group.items);
        items.map(|item| item.token.clone()).collect()
    }
}

/// The group as it can be shown, taking its items' tokens into `tokens`.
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

/// **Plugins ▸**: a disabled line with each plugin's name, then its actions;
/// shown only while the engine is connected and some plugin has one.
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

/// Whether `text` can be the token of an item: what the window builds for
/// one publish of the list, a generation and an index, as `3.0`.
pub fn is_token(text: &str) -> bool {
    let is_number = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    text.len() <= MAX_TOKEN
        && text
            .split_once('.')
            .is_some_and(|(generation, index)| is_number(generation) && is_number(index))
}

/// A label as the window shows it (`shownText` there; both read the cases of
/// `texts` in api/plugin-ui-cases.json): without controls, invisible
/// formatting, and line and paragraph separators, trimmed, and cut after the
/// cleaning, at `MAX_TEXT` characters, with an ellipsis. A text is never more
/// than the body it came in, which `MAX_BODY` bounds.
fn plain(raw: &str) -> String {
    let shown: String = raw.chars().filter(|letter| !is_unshown(*letter)).collect();
    let text = shown.trim();
    if text.chars().nth(MAX_TEXT).is_none() {
        return text.to_owned();
    }
    let kept: String = text.chars().take(MAX_TEXT - 1).collect();
    format!("{kept}{ELLIPSIS}")
}

/// Controls, line and paragraph separators, and the formatting characters
/// (general category Cf) a menu draws as nothing: the bidirectional marks and
/// isolates among them.
fn is_unshown(letter: char) -> bool {
    const FORMAT: &[(u32, u32)] = &[
        (0x00AD, 0x00AD),
        (0x0600, 0x0605),
        (0x061C, 0x061C),
        (0x06DD, 0x06DD),
        (0x070F, 0x070F),
        (0x0890, 0x0891),
        (0x08E2, 0x08E2),
        (0x180E, 0x180E),
        (0x200B, 0x200F),
        (0x2028, 0x202E),
        (0x2060, 0x2064),
        (0x2066, 0x206F),
        (0xFEFF, 0xFEFF),
        (0xFFF9, 0xFFFB),
        (0x110BD, 0x110BD),
        (0x110CD, 0x110CD),
        (0x13430, 0x1343F),
        (0x1BCA0, 0x1BCA3),
        (0x1D173, 0x1D17A),
        (0xE0001, 0xE0001),
        (0xE0020, 0xE007F),
    ];
    let code = u32::from(letter);
    letter.is_control()
        || FORMAT
            .iter()
            .any(|(first, last)| (*first..=*last).contains(&code))
}

/// Why a list of actions was not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Refused {
    /// Only the main window lists the actions.
    NotMainWindow,
    /// The list did not come as bytes.
    NotBytes,
    /// The body is over `limit` bytes; none of it was read.
    TooLarge { limit: usize },
    /// The body is not a list of plugins with actions.
    Malformed,
}

/// The groups in `body`, which is measured before it is parsed.
pub fn read(body: &[u8]) -> Result<Vec<Group>, Refused> {
    if body.len() > MAX_BODY {
        return Err(Refused::TooLarge { limit: MAX_BODY });
    }
    serde_json::from_slice(body).map_err(|_| Refused::Malformed)
}

impl Tray {
    /// The window sent the actions plugins place in the tray, as JSON; the
    /// tokens of those the menu lists.
    pub fn set_plugins(&self, body: &[u8]) -> Result<Vec<String>, Refused> {
        let listed = Listed::clean(read(body)?);
        let tokens = listed.tokens();
        self.change(|known| known.plugins = listed);
        Ok(tokens)
    }

    /// The page that listed the actions is gone, and with it what its
    /// tokens stood for.
    pub fn clear_plugins(&self) {
        self.change(|known| known.plugins = Listed::none());
    }
}

/// The command alone, for an app that serves no other: a command's own macro
/// cannot be named from outside the crate.
pub fn handler<R: Runtime>() -> impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![set_tray_plugins]
}

/// A page of a web view loads: when it is the main window's, what the page
/// before it listed leaves the menu, whether it was reloaded, crashed, or
/// replaced; the new page lists its own.
pub fn on_page_load<R: Runtime>(app: &AppHandle<R>, label: &str, event: PageLoadEvent) {
    if label == window::MAIN && event == PageLoadEvent::Started {
        app.state::<Tray>().clear_plugins();
    }
}

/// The main window lists the actions plugins place in the tray; none empties
/// the submenu. The answer is the tokens the menu lists: the window runs no other.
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
