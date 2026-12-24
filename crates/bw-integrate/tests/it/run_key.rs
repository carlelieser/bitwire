use std::path::Path;

use bw_integrate::login_item::{
    APPROVED_KEY, App, LoginItemError, LoginItemPort, LoginItemState, RUN_KEY, RunKey, command,
};

use crate::support::{MemoryValues, Stored, app};

const PROGRAM: &str = r"C:\Program Files\Bitwire\bitwire-desktop.exe";

fn item(values: &MemoryValues, app: App) -> RunKey<MemoryValues> {
    RunKey::new(values.clone(), app)
}

/// Task Manager's mark: a first byte of 2 runs the item, 3 does not.
fn approval(first: u8) -> Stored {
    let mut bytes = vec![0; 12];
    bytes[0] = first;
    Stored::Bytes(bytes)
}

#[test]
fn the_command_quotes_the_program_and_carries_hidden() {
    assert_eq!(
        command(Path::new(PROGRAM)),
        Ok(format!(r#""{PROGRAM}" --hidden"#).into())
    );
    assert_eq!(
        command(Path::new(r#"C:\a"b.exe"#)),
        Err(LoginItemError::UnwritablePath)
    );
}

#[test]
fn turning_it_on_writes_the_run_value_and_clears_task_managers_mark() {
    let values = MemoryValues::default();
    values.put(APPROVED_KEY, "Bitwire", approval(3));

    let state = item(&values, app(PROGRAM)).set(true);

    assert_eq!(state, Ok(LoginItemState::On));
    assert_eq!(
        values.get(RUN_KEY, "Bitwire"),
        Some(Stored::Text(format!(r#""{PROGRAM}" --hidden"#).into()))
    );
    assert_eq!(values.get(APPROVED_KEY, "Bitwire"), None);
}

#[test]
fn turning_it_off_removes_the_run_value() {
    let values = MemoryValues::default();
    let item = item(&values, app(PROGRAM));
    item.set(true).expect("on");
    values.put(APPROVED_KEY, "Bitwire", approval(2));

    let state = item.set(false);

    assert_eq!(state, Ok(LoginItemState::Off));
    assert!(values.is_empty());
}

#[test]
fn an_item_task_manager_turned_off_reads_off() {
    let values = MemoryValues::default();
    let item = item(&values, app(PROGRAM));
    assert_eq!(item.state(), Ok(LoginItemState::Off));
    values.put(RUN_KEY, "Bitwire", Stored::Text("\"x\" --hidden".into()));
    assert_eq!(item.state(), Ok(LoginItemState::On));

    values.put(APPROVED_KEY, "Bitwire", approval(3));
    assert_eq!(item.state(), Ok(LoginItemState::Off));
    values.put(APPROVED_KEY, "Bitwire", approval(2));
    assert_eq!(item.state(), Ok(LoginItemState::On));
}

#[test]
fn with_no_program_to_name_nothing_is_written() {
    let values = MemoryValues::default();
    let lost = App {
        name: "Bitwire".to_owned(),
        program: Err(LoginItemError::UnwritablePath),
    };

    assert_eq!(item(&values, lost).set(true), Err(LoginItemError::UnwritablePath));
    assert!(values.is_empty());
}
