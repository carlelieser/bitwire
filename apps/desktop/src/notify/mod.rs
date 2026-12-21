//! OS notifications (FEATURES §5 "Feedback components"): the front end says
//! what to show and what each button does; the shell shows it and does that
//! when the person activates it.

mod effect;
#[cfg(target_os = "macos")]
mod macos;
mod settings;
#[cfg(not(target_os = "macos"))]
mod toast;

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(not(target_os = "macos"))]
use toast as platform;

/// What the shell does by itself when a notification or one of its buttons is activated.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Effect {
    /// Brings the main window forward and selects these jobs.
    ShowJobs { ids: Vec<String> },
    /// Opens the finished job's file.
    OpenJob { id: String },
    /// Shows the finished job's file in the file manager.
    RevealJob { id: String },
    /// Tells the main window, which knows what the notification was for.
    Report,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Action {
    pub id: String,
    pub label: String,
    pub effect: Effect,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Notification {
    pub id: String,
    pub title: String,
    pub body: String,
    pub actions: Vec<Action>,
    /// Activating the notification itself.
    pub effect: Effect,
}

/// What the person did with a notification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Response {
    Action(String),
    Default,
    /// Dismissed, expired, or closed some other way.
    Closed,
}

/// The effect of `response` to `notification`; none when it was only closed or names no button.
pub fn effect_of<'a>(notification: &'a Notification, response: &Response) -> Option<&'a Effect> {
    match response {
        Response::Default => Some(&notification.effect),
        Response::Action(id) => notification
            .actions
            .iter()
            .find(|action| &action.id == id)
            .map(|action| &action.effect),
        Response::Closed => None,
    }
}

/// What the system lets Bitwire do.
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Permission {
    Granted,
    Denied,
    /// The person was not asked yet.
    Unknown,
}

/// Shows a notification; the effect of what the person does with it follows
/// later. Rejects with the reason when the system won't show it.
#[tauri::command]
pub async fn notify(app: AppHandle, notification: Notification) -> Result<(), String> {
    let waiting = platform::show(&app, &notification).await?;
    tauri::async_runtime::spawn(async move {
        let response = waiting.response().await;
        if let Some(effect) = effect_of(&notification, &response) {
            let action = match &response {
                Response::Action(id) => id.as_str(),
                _ => "default",
            };
            effect::run(&app, &notification.id, action, effect).await;
        }
    });
    Ok(())
}

#[tauri::command]
pub async fn notification_permission() -> Result<Permission, String> {
    platform::permission().await
}

#[tauri::command]
pub async fn open_notification_settings(app: AppHandle) -> Result<(), String> {
    settings::open(&app)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Notification {
        Notification {
            id: "n1".to_owned(),
            title: "disk.iso finished".to_owned(),
            body: String::new(),
            actions: vec![
                Action {
                    id: "open".to_owned(),
                    label: "Open".to_owned(),
                    effect: Effect::OpenJob { id: "j1".to_owned() },
                },
                Action {
                    id: "reveal".to_owned(),
                    label: "Reveal".to_owned(),
                    effect: Effect::RevealJob { id: "j1".to_owned() },
                },
            ],
            effect: Effect::ShowJobs {
                ids: vec!["j1".to_owned()],
            },
        }
    }

    #[test]
    fn a_button_does_its_own_effect() {
        let notification = sample();

        let effect = effect_of(&notification, &Response::Action("reveal".to_owned()));

        assert_eq!(effect, Some(&Effect::RevealJob { id: "j1".to_owned() }));
    }

    #[test]
    fn the_notification_itself_does_its_own_effect() {
        let notification = sample();

        assert_eq!(
            effect_of(&notification, &Response::Default),
            Some(&notification.effect)
        );
    }

    #[test]
    fn closing_and_an_unknown_button_do_nothing() {
        let notification = sample();

        assert_eq!(effect_of(&notification, &Response::Closed), None);
        assert_eq!(
            effect_of(&notification, &Response::Action("save".to_owned())),
            None
        );
    }

    #[test]
    fn the_front_end_wording_of_an_effect_is_read() {
        let json = r#"{"kind":"showJobs","ids":["a","b"]}"#;
        let effect: Effect = serde_json::from_str(json).expect("showJobs");
        assert_eq!(
            effect,
            Effect::ShowJobs {
                ids: vec!["a".to_owned(), "b".to_owned()]
            }
        );
        let report: Effect = serde_json::from_str(r#"{"kind":"report"}"#).expect("report");
        assert_eq!(report, Effect::Report);
    }
}
