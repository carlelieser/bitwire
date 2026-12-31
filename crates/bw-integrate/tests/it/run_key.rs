use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use bw_integrate::login_item::{
    APPROVED_KEY, App, LoginItemError, LoginItemPort, LoginItemState, Operation, POLICY_KEY, POLICY_VALUE,
    RUN_KEY, Refreshed, RunKey, absent_as_none, command, command_target,
};

use crate::support::{MemoryValues, Stored, app, names};

const PROGRAM: &str = r"C:\Program Files\Bitwire\bitwire-desktop.exe";
const MOVED: &str = r"C:\Users\a\Apps\Bitwire\bitwire-desktop.exe";

fn item(values: &MemoryValues, app: App) -> RunKey<MemoryValues> {
    RunKey::new(values.clone(), app)
}

fn approval(first: u8) -> Stored {
    let mut bytes = vec![0; 12];
    bytes[0] = first;
    Stored::Bytes(bytes)
}

fn run_value(program: &str) -> Stored {
    Stored::Text(format!(r#""{program}" --hidden"#).into())
}

fn failed(operation: Operation) -> LoginItemError {
    LoginItemError::Failed {
        operation,
        reason: "permission denied".to_owned(),
    }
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
fn the_commands_program_is_read_back_only_from_its_quoted_form() {
    let command = command(Path::new(PROGRAM)).expect("a command");

    assert_eq!(command_target(&command), Some(PathBuf::from(PROGRAM)));
    assert_eq!(command_target(OsStr::new(r"C:\x.exe --hidden")), None);
    assert_eq!(command_target(OsStr::new(r#""C:\x.exe"#)), None);
}

/// HRESULT_FROM_WIN32(ERROR_FILE_NOT_FOUND) is 0x80070002 (winerror.h).
#[test]
fn only_the_systems_not_found_means_absent() {
    let code = |error: &u32| i32::from_be_bytes(error.to_be_bytes());

    assert_eq!(absent_as_none(Ok::<_, u32>(7), code), Ok(Some(7)));
    assert_eq!(absent_as_none(Err::<u8, _>(0x8007_0002), code), Ok(None));
    // ERROR_ACCESS_DENIED, and ERROR_FILE_NOT_FOUND not as an HRESULT.
    assert_eq!(absent_as_none(Err::<u8, _>(0x8007_0005), code), Err(0x8007_0005));
    assert_eq!(absent_as_none(Err::<u8, _>(2), code), Err(2));
}

#[test]
fn turning_it_on_writes_the_run_value_and_clears_task_managers_mark() {
    let values = MemoryValues::default();
    values.put(APPROVED_KEY, "Bitwire", approval(3));

    let state = item(&values, app(PROGRAM)).set(true);

    assert_eq!(state, Ok(LoginItemState::On));
    assert_eq!(values.get(RUN_KEY, "Bitwire"), Some(run_value(PROGRAM)));
    assert_eq!(values.get(APPROVED_KEY, "Bitwire"), None);
}

#[test]
fn a_mark_windows_will_not_clear_keeps_it_off_and_says_so() {
    let values = MemoryValues::refusing_removal_at(APPROVED_KEY);
    values.put(APPROVED_KEY, "Bitwire", approval(3));
    let item = item(&values, app(PROGRAM));

    assert_eq!(item.set(true), Err(LoginItemError::KeptOff));
    assert_eq!(values.get(RUN_KEY, "Bitwire"), Some(run_value(PROGRAM)));
    assert_eq!(item.status(), Ok(LoginItemState::Off));
}

#[test]
fn a_locked_key_with_no_mark_turns_on_with_no_error() {
    let values = MemoryValues::refusing_removal_at(APPROVED_KEY);

    assert_eq!(item(&values, app(PROGRAM)).set(true), Ok(LoginItemState::On));
    assert_eq!(values.get(RUN_KEY, "Bitwire"), Some(run_value(PROGRAM)));
}

#[test]
fn task_managers_key_is_touched_only_when_it_holds_a_mark() {
    let values = MemoryValues::default();
    let item = item(&values, app(PROGRAM));

    item.set(true).expect("on");
    item.set(false).expect("off");
    assert_eq!(values.removals_at(APPROVED_KEY), 0);

    values.put(APPROVED_KEY, "Bitwire", approval(3));
    item.set(true).expect("on");
    values.put(APPROVED_KEY, "Bitwire", approval(2));
    item.set(false).expect("off");
    assert_eq!(values.removals_at(APPROVED_KEY), 2);
}

#[test]
fn a_refused_clear_of_a_mark_that_runs_it_is_no_failure() {
    let values = MemoryValues::refusing_removal_at(APPROVED_KEY);
    values.put(APPROVED_KEY, "Bitwire", approval(2));

    assert_eq!(item(&values, app(PROGRAM)).set(true), Ok(LoginItemState::On));
}

#[test]
fn a_locked_key_turns_off_with_no_error() {
    for first in [2, 3] {
        let values = MemoryValues::refusing_removal_at(APPROVED_KEY);
        values.put(RUN_KEY, "Bitwire", run_value(PROGRAM));
        values.put(APPROVED_KEY, "Bitwire", approval(first));

        assert_eq!(item(&values, app(PROGRAM)).set(false), Ok(LoginItemState::Off));
        assert_eq!(values.get(RUN_KEY, "Bitwire"), None);
    }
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
    assert_eq!(item.status(), Ok(LoginItemState::Off));
    values.put(RUN_KEY, "Bitwire", Stored::Text("\"x\" --hidden".into()));
    assert_eq!(item.status(), Ok(LoginItemState::On));

    values.put(APPROVED_KEY, "Bitwire", approval(3));
    assert_eq!(item.status(), Ok(LoginItemState::Off));
    values.put(APPROVED_KEY, "Bitwire", approval(2));
    assert_eq!(item.status(), Ok(LoginItemState::On));
}

#[test]
fn a_set_policy_blocks_the_item_even_with_a_run_value() {
    let values = MemoryValues::default();
    values.put(RUN_KEY, "Bitwire", run_value(PROGRAM));
    values.put_dword(POLICY_KEY, POLICY_VALUE, 1);

    assert_eq!(item(&values, app(PROGRAM)).status(), Ok(LoginItemState::Blocked));
}

#[test]
fn a_zero_policy_does_not_block_the_item() {
    let values = MemoryValues::default();
    values.put(RUN_KEY, "Bitwire", run_value(PROGRAM));
    values.put_dword(POLICY_KEY, POLICY_VALUE, 0);

    assert_eq!(item(&values, app(PROGRAM)).status(), Ok(LoginItemState::On));
}

#[test]
fn a_disabled_mark_on_an_unwritable_key_blocks_the_item() {
    let values = MemoryValues::refusing_write_open_at(APPROVED_KEY);
    values.put(RUN_KEY, "Bitwire", run_value(PROGRAM));
    values.put(APPROVED_KEY, "Bitwire", approval(3));

    assert_eq!(item(&values, app(PROGRAM)).status(), Ok(LoginItemState::Blocked));
}

#[test]
fn a_disabled_mark_on_a_writable_key_reads_off() {
    let values = MemoryValues::default();
    values.put(RUN_KEY, "Bitwire", run_value(PROGRAM));
    values.put(APPROVED_KEY, "Bitwire", approval(3));

    assert_eq!(item(&values, app(PROGRAM)).status(), Ok(LoginItemState::Off));
}

#[test]
fn an_enabled_mark_on_an_unwritable_key_reads_on() {
    let values = MemoryValues::refusing_write_open_at(APPROVED_KEY);
    values.put(RUN_KEY, "Bitwire", run_value(PROGRAM));
    values.put(APPROVED_KEY, "Bitwire", approval(2));

    assert_eq!(item(&values, app(PROGRAM)).status(), Ok(LoginItemState::On));
}

#[test]
fn a_registry_that_fails_is_never_read_as_off_and_nothing_is_written() {
    let values = MemoryValues::failing_at(RUN_KEY);
    let item = item(&values, app(PROGRAM));

    assert_eq!(item.status(), Err(failed(Operation::Read)));
    assert_eq!(item.set(true), Err(failed(Operation::Write)));
    assert_eq!(item.set(false), Err(failed(Operation::Remove)));
    assert!(values.is_empty());
}

#[test]
fn a_mark_that_cannot_be_read_is_never_read_as_on() {
    let values = MemoryValues::failing_at(APPROVED_KEY);
    values.put(RUN_KEY, "Bitwire", run_value(PROGRAM));

    assert_eq!(item(&values, app(PROGRAM)).status(), Err(failed(Operation::Read)));
}

#[test]
fn with_no_program_to_name_nothing_is_written() {
    let values = MemoryValues::default();
    let lost = App {
        names: names(),
        program: Err(LoginItemError::UnwritablePath),
    };

    assert_eq!(item(&values, lost).set(true), Err(LoginItemError::UnwritablePath));
    assert!(values.is_empty());
}

#[test]
fn a_start_rewrites_an_item_whose_program_is_gone() {
    let values = MemoryValues::default();
    values.put(RUN_KEY, "Bitwire", run_value(PROGRAM));

    let refreshed = item(&values, app(MOVED)).refresh(&|_| Ok(false));

    assert_eq!(refreshed, Ok(Refreshed::Rewritten));
    assert_eq!(values.get(RUN_KEY, "Bitwire"), Some(run_value(MOVED)));
}

#[test]
fn a_start_leaves_an_item_naming_another_copy_that_exists() {
    let values = MemoryValues::default();
    values.put(RUN_KEY, "Bitwire", run_value(PROGRAM));
    let item = item(&values, app(MOVED));

    assert_eq!(item.refresh(&|_| Ok(true)), Ok(Refreshed::OtherCopy));
    assert_eq!(values.get(RUN_KEY, "Bitwire"), Some(run_value(PROGRAM)));

    values.put(APPROVED_KEY, "Bitwire", approval(3));
    assert_eq!(item.refresh(&|_| Ok(false)), Ok(Refreshed::Kept));
    assert_eq!(values.get(RUN_KEY, "Bitwire"), Some(run_value(PROGRAM)));
}

#[test]
fn a_start_with_no_item_writes_nothing() {
    let values = MemoryValues::default();

    assert_eq!(
        item(&values, app(MOVED)).refresh(&|_| Ok(false)),
        Ok(Refreshed::Kept)
    );
    assert!(values.is_empty());
}

#[test]
fn a_start_keeps_an_item_whose_program_it_cannot_look_at() {
    let values = MemoryValues::default();
    values.put(RUN_KEY, "Bitwire", run_value(PROGRAM));

    let unknown = |_: &Path| Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));

    assert_eq!(item(&values, app(MOVED)).refresh(&unknown), Ok(Refreshed::Kept));
    assert_eq!(values.get(RUN_KEY, "Bitwire"), Some(run_value(PROGRAM)));
}
