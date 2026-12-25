//! Reading `categories.builtin` and `categories.user` (FEATURES F-3.3): a
//! refusal names the list and the place in it.

use std::collections::HashSet;

use bw_core::api::settings::{CategorySetting, SettingsPatch};
use bw_core::category::{Categories, Category, CategoryField, CategoryRefusal, builtin_ids, is_builtin};
use bw_core::filename::sanitize;
use bw_core::folder_rule::FolderRule;
use bw_core::path::NameFolding;
use bw_core::ports::StoragePort;
use serde_json::Value;

use super::parse::{Refusal, extensions, folder};
use super::values::{folder_problem, folder_reason};
use crate::AppError;

const MAX_NAME_CHARS: usize = 64;
const MAX_USER_CATEGORIES: usize = 64;
const MAX_ID_CHARS: usize = 64;

/// One of the two lists, by its key.
#[derive(Clone, Copy)]
struct List {
    key: &'static str,
    field: CategoryField,
}

const BUILTIN: List = List {
    key: "categories.builtin",
    field: CategoryField::Builtin,
};
const USER: List = List {
    key: "categories.user",
    field: CategoryField::User,
};

impl List {
    fn refused(self, place: &str, reason: impl Into<String>) -> Refusal {
        Refusal::Category(self.refusal(place, reason))
    }

    fn refusal(self, place: &str, reason: impl Into<String>) -> CategoryRefusal {
        CategoryRefusal {
            field: self.field,
            path: format!("{}{place}", self.key),
            reason: reason.into(),
            folder: None,
        }
    }

    /// A refused `folder` of the category at `place`, with its rule.
    fn folder_refusal(self, place: &str, rule: FolderRule) -> CategoryRefusal {
        CategoryRefusal {
            folder: Some(rule),
            ..self.refusal(place, folder_reason(rule))
        }
    }
}

/// Refuses a person's category whose name would give it a built-in
/// one's folder.
pub(super) fn distinct_names(categories: &Categories) -> Result<(), CategoryRefusal> {
    let builtin: HashSet<String> = categories
        .builtin
        .iter()
        .map(|category| folder_key(&category.name))
        .collect();
    let repeated = categories
        .user
        .iter()
        .position(|category| builtin.contains(&folder_key(&category.name)));
    match repeated {
        Some(index) => Err(USER.refusal(&format!("[{index}].name"), "repeats a built-in category's name")),
        None => Ok(()),
    }
}

/// Takes out of `categories` each built-in category that one of the
/// person's is named as, so it is neither used nor listed while they
/// clash; the person's stay. Returns the names of theirs that clash.
pub(super) fn set_aside(categories: &mut Categories) -> Vec<String> {
    let builtin: HashSet<String> = categories
        .builtin
        .iter()
        .map(|category| folder_key(&category.name))
        .collect();
    let clashing = |category: &&Category| builtin.contains(&folder_key(&category.name));
    let names: Vec<String> = categories
        .user
        .iter()
        .filter(clashing)
        .map(|category| category.name.clone())
        .collect();
    let taken: HashSet<String> = names.iter().map(|name| folder_key(name)).collect();
    categories
        .builtin
        .retain(|category| !taken.contains(&folder_key(&category.name)));
    names
}

/// Refuses a folder of a list `patch` sets, as `next` reads it, that is
/// missing or cannot be written to, as `storage.default_dir` is refused.
pub(super) async fn usable_folders(
    storage: &dyn StoragePort,
    patch: &SettingsPatch,
    next: &Categories,
) -> Result<(), AppError> {
    let lists = [
        (BUILTIN, patch.categories_builtin.is_some(), &next.builtin),
        (USER, patch.categories_user.is_some(), &next.user),
    ];
    for (list, is_patched, categories) in lists {
        let folders = categories.iter().map(|category| category.folder.as_deref());
        for (index, folder) in folders.enumerate().filter(|_| is_patched) {
            let Some(folder) = folder else { continue };
            if let Some(rule) = folder_problem(storage, folder).await? {
                let refusal = list.folder_refusal(&format!("[{index}].folder"), rule);
                return Err(AppError::Category(refusal));
            }
        }
    }
    Ok(())
}

/// Every built-in category once, in the order given.
pub(super) fn builtin(value: &Value) -> Result<Vec<Category>, Refusal> {
    let categories = read(BUILTIN, value)?;
    for (index, category) in categories.iter().enumerate() {
        if !is_builtin(&category.id) {
            return Err(BUILTIN.refused(&format!("[{index}].id"), "is not a built-in category"));
        }
    }
    let ids: HashSet<&str> = categories.iter().map(|category| category.id.as_str()).collect();
    if builtin_ids().any(|id| !ids.contains(id)) {
        return Err(BUILTIN.refused("", "must list every built-in category"));
    }
    Ok(categories)
}

/// At most 64 categories, none with a built-in category's id.
pub(super) fn user(value: &Value) -> Result<Vec<Category>, Refusal> {
    let categories = read(USER, value)?;
    if categories.len() > MAX_USER_CATEGORIES {
        let reason = format!("must have at most {MAX_USER_CATEGORIES} categories");
        return Err(USER.refused("", reason));
    }
    for (index, category) in categories.iter().enumerate() {
        let id = &category.id;
        if is_builtin(id) {
            return Err(USER.refused(&format!("[{index}].id"), "is a built-in category's id"));
        }
        if !is_user_id(id) {
            let reason = "must be 1 to 64 lowercase letters, digits, and -";
            return Err(USER.refused(&format!("[{index}].id"), reason));
        }
    }
    Ok(categories)
}

/// The list with each entry checked, and ids and names each once.
fn read(list: List, value: &Value) -> Result<Vec<Category>, Refusal> {
    let not_a_list = || list.refused("", "must be a list of categories, each with an id and a name");
    let settings: Vec<CategorySetting> = serde_json::from_value(value.clone()).map_err(|_| not_a_list())?;
    let mut ids = HashSet::new();
    let mut names = HashSet::new();
    let mut categories = Vec::with_capacity(settings.len());
    for (index, setting) in settings.into_iter().enumerate() {
        let category = entry(list, index, setting)?;
        if !ids.insert(category.id.clone()) {
            return Err(list.refused(&format!("[{index}].id"), "repeats another category's id"));
        }
        if !names.insert(folder_key(&category.name)) {
            return Err(list.refused(&format!("[{index}].name"), "repeats another category's name"));
        }
        categories.push(category);
    }
    Ok(categories)
}

fn entry(list: List, index: usize, setting: CategorySetting) -> Result<Category, Refusal> {
    let at = |field: &str| format!("[{index}].{field}");
    let name = setting.name.trim().to_owned();
    if !(1..=MAX_NAME_CHARS).contains(&name.chars().count()) {
        return Err(list.refused(&at("name"), "must be 1 to 64 characters"));
    }
    if sanitize(&name) != name {
        return Err(list.refused(&at("name"), "cannot be a folder's name as it is"));
    }
    let listed = Value::from(setting.extensions);
    let extensions = extensions(&listed).map_err(|reason| list.refused(&at("extensions"), reason))?;
    let folder = setting
        .folder
        .map(|text| folder(&Value::from(text)))
        .transpose()
        .map_err(|refusal| folder_refused(list, &at("folder"), refusal))?;
    Ok(Category {
        id: setting.id,
        name,
        extensions,
        folder,
    })
}

/// A category's refused `folder`: with its rule when it is not a full
/// path, else with the reason.
fn folder_refused(list: List, place: &str, refusal: Refusal) -> Refusal {
    match refusal {
        Refusal::Folder(rule, _) => Refusal::Category(list.folder_refusal(place, rule)),
        other => list.refused(place, other.to_string()),
    }
}

fn is_user_id(id: &str) -> bool {
    let is_allowed = |letter: char| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '-';
    let starts_well = id.chars().next().is_some_and(|first| first != '-');
    let is_short = id.len() <= MAX_ID_CHARS;
    starts_well && is_short && id.chars().all(is_allowed)
}

/// What tells a category's default folder apart from another's, on whatever
/// volume it lands: its name as a file name, by the strictest folding.
fn folder_key(name: &str) -> String {
    NameFolding::STRICTEST.key(&sanitize(name))
}
