//! Draws the menu `face` describes, and names its actions.

use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Wry};

use super::face::{Action, COMPLETED_VIEW, DOWNLOADING_VIEW, Entry, FAILED_VIEW};
use super::plugins::is_token;

/// A drawn menu, whose texts can change while it is open.
pub struct Drawn {
    entries: Vec<Entry>,
    menu: Menu<Wry>,
    items: Vec<Item>,
}

enum Item {
    Plain(MenuItem<Wry>),
    Check(CheckMenuItem<Wry>),
    Submenu(Submenu<Wry>, Vec<Item>),
    Separator(PredefinedMenuItem<Wry>),
}

impl Drawn {
    pub fn new(app: &AppHandle, entries: &[Entry]) -> tauri::Result<Self> {
        let items = entries
            .iter()
            .map(|entry| draw(app, entry))
            .collect::<tauri::Result<Vec<_>>>()?;
        let menu = Menu::with_items(app, &as_items(&items))?;
        Ok(Self {
            entries: entries.to_vec(),
            menu,
            items,
        })
    }

    pub fn menu(&self) -> Menu<Wry> {
        self.menu.clone()
    }

    /// Writes the new texts in place. Returns whether it could: a menu with
    /// other items must be drawn anew.
    pub fn rewrite(&mut self, entries: &[Entry]) -> tauri::Result<bool> {
        if !is_same_shape(&self.entries, entries) {
            return Ok(false);
        }
        rewrite(&self.items, &self.entries, entries)?;
        self.entries = entries.to_vec();
        Ok(true)
    }
}

fn draw(app: &AppHandle, entry: &Entry) -> tauri::Result<Item> {
    Ok(match entry {
        Entry::Item { text, action } => {
            let id = action.as_ref().map_or_else(String::new, name);
            Item::Plain(MenuItem::with_id(
                app,
                id,
                literal(text),
                action.is_some(),
                None::<&str>,
            )?)
        }
        Entry::Check {
            text,
            action,
            is_checked,
        } => {
            let id = action.as_ref().map_or_else(String::new, name);
            Item::Check(CheckMenuItem::with_id(
                app,
                id,
                literal(text),
                action.is_some(),
                *is_checked,
                None::<&str>,
            )?)
        }
        Entry::Submenu { text, entries } => {
            let items = entries
                .iter()
                .map(|entry| draw(app, entry))
                .collect::<tauri::Result<Vec<_>>>()?;
            Item::Submenu(
                Submenu::with_items(app, literal(text), true, &as_items(&items))?,
                items,
            )
        }
        Entry::Separator => Item::Separator(PredefinedMenuItem::separator(app)?),
    })
}

fn as_items(items: &[Item]) -> Vec<&dyn IsMenuItem<Wry>> {
    items
        .iter()
        .map(|item| match item {
            Item::Plain(item) => item as &dyn IsMenuItem<Wry>,
            Item::Check(item) => item,
            Item::Submenu(submenu, _) => submenu,
            Item::Separator(separator) => separator,
        })
        .collect()
}

fn rewrite(items: &[Item], old: &[Entry], new: &[Entry]) -> tauri::Result<()> {
    for (item, (old, new)) in items.iter().zip(old.iter().zip(new)) {
        match (item, old, new) {
            (Item::Plain(item), Entry::Item { text: old, .. }, Entry::Item { text, .. }) if old != text => {
                item.set_text(literal(text))?;
            }
            // A click checks the item by itself, whatever the engine says, so every
            // check is set here, not only the ones that changed.
            (Item::Check(item), Entry::Check { text: old, .. }, Entry::Check { text, is_checked, .. }) => {
                if old != text {
                    item.set_text(literal(text))?;
                }
                item.set_checked(*is_checked)?;
            }
            (
                Item::Submenu(submenu, items),
                Entry::Submenu {
                    text: old_text,
                    entries: old,
                },
                Entry::Submenu { text, entries },
            ) => {
                if old_text != text {
                    submenu.set_text(literal(text))?;
                }
                rewrite(items, old, entries)?;
            }
            _ => {}
        }
    }
    Ok(())
}

/// Whether two menus differ in their texts at most.
fn is_same_shape(left: &[Entry], right: &[Entry]) -> bool {
    left.len() == right.len()
        && left.iter().zip(right).all(|pair| match pair {
            (Entry::Item { action: left, .. }, Entry::Item { action: right, .. }) => left == right,
            (Entry::Check { action: left, .. }, Entry::Check { action: right, .. }) => left == right,
            (Entry::Submenu { entries: left, .. }, Entry::Submenu { entries: right, .. }) => {
                is_same_shape(left, right)
            }
            (Entry::Separator, Entry::Separator) => true,
            _ => false,
        })
}

/// Menus take "&" for a shortcut mark; names contain it as a letter.
fn literal(text: &str) -> String {
    text.replace('&', "&&")
}

/// The menu item id for `action`; [`parse`] reads it back.
fn name(action: &Action) -> String {
    match action {
        Action::Show => "show".into(),
        Action::ShowJob(id) => format!("job:{id}"),
        Action::ShowView(key) => format!("view:{key}"),
        Action::Plugin(token) => format!("plugin:{token}"),
        Action::Add => "add".into(),
        Action::PauseAll => "pause-all".into(),
        Action::ResumeAll => "resume-all".into(),
        Action::OpenFile(id) => format!("open:{id}"),
        Action::RevealFile(id) => format!("reveal:{id}"),
        Action::Settings => crate::settings_window::LABEL.into(),
        Action::SetLimit(None) => "limit:off".into(),
        Action::SetLimit(Some(rate)) => format!("limit:{rate}"),
        Action::CustomLimit => "limit-custom".into(),
        Action::RestartEngine => "restart-engine".into(),
        Action::Quit => "quit".into(),
        Action::StopAndQuit => "stop-and-quit".into(),
    }
}

const VIEWS: [&str; 3] = [DOWNLOADING_VIEW, COMPLETED_VIEW, FAILED_VIEW];

/// `None` for items that are not this app's, such as the Edit menu's.
pub fn parse(name: &str) -> Option<Action> {
    if let Some((kind, id)) = name.split_once(':') {
        let id = id.to_owned();
        return match kind {
            "job" => Some(Action::ShowJob(id)),
            "view" => VIEWS.into_iter().find(|key| *key == id).map(Action::ShowView),
            "limit" => match id.as_str() {
                "off" => Some(Action::SetLimit(None)),
                _ => id.parse().ok().map(|rate| Action::SetLimit(Some(rate))),
            },
            "plugin" => is_token(&id).then_some(Action::Plugin(id)),
            "open" => Some(Action::OpenFile(id)),
            "reveal" => Some(Action::RevealFile(id)),
            _ => None,
        };
    }
    let plain = [
        Action::Show,
        Action::Add,
        Action::PauseAll,
        Action::ResumeAll,
        Action::Settings,
        Action::CustomLimit,
        Action::RestartEngine,
        Action::Quit,
        Action::StopAndQuit,
    ];
    plain.into_iter().find(|action| self::name(action) == name)
}

#[cfg(test)]
mod tests {
    use super::{Action, COMPLETED_VIEW, DOWNLOADING_VIEW, FAILED_VIEW, literal, name, parse};

    #[test]
    fn writes_an_ampersand_as_a_letter_not_a_shortcut_mark() {
        assert_eq!(literal("Fish & Chips"), "Fish && Chips");
        assert_eq!(literal("&Quit"), "&&Quit");
        assert_eq!(literal("No marks"), "No marks");
    }

    #[test]
    fn reads_back_every_action() {
        let id = || "01J:X".to_owned();
        for action in [
            Action::Show,
            Action::ShowJob(id()),
            Action::ShowView(DOWNLOADING_VIEW),
            Action::ShowView(COMPLETED_VIEW),
            Action::ShowView(FAILED_VIEW),
            Action::Plugin("12.3".to_owned()),
            Action::Add,
            Action::PauseAll,
            Action::ResumeAll,
            Action::OpenFile(id()),
            Action::RevealFile(id()),
            Action::Settings,
            Action::SetLimit(None),
            Action::SetLimit(Some(5_000_000)),
            Action::CustomLimit,
            Action::RestartEngine,
            Action::Quit,
            Action::StopAndQuit,
        ] {
            assert_eq!(parse(&name(&action)), Some(action));
        }
        assert_eq!(parse("copy"), None);
        assert_eq!(parse("limit:fast"), None);
        assert_eq!(parse("plugin:not a token"), None);
    }
}
