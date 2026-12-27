//! The `watch` view's own rules: what the state holds and does, what each key
//! stands for, and what the screen draws. All of it is pure, so it is tested
//! here without a terminal or an engine.

use bw_core::api::Request;
use bw_core::api::job::JobView;
use bw_core::job::{Failure as JobFailure, JobErrorKind, PauseReason, State};
use bw_rpc_client::Event;
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use serde_json::Value;

use bitwire::watch::keys::{Action, action_of};
use bitwire::watch::screen::render;
use bitwire::watch::{Mode, Pending, Sort, Watch};

use crate::support::events;
use crate::support::library::{job, sized};

const GIB: u64 = 1 << 30;
const MIB: u64 = 1 << 20;
const A: &str = "01HF8Q2K3M0000000000000001";
const B: &str = "01HF8Q2K3M0000000000000002";
const C: &str = "01HF8Q2K3M0000000000000003";

fn paused() -> State {
    State::Paused {
        reason: PauseReason::User,
        resume_step: None,
    }
}

fn failed() -> State {
    State::Failed(JobFailure {
        kind: JobErrorKind::Network,
        failed_step: None,
    })
}

fn view(id: &str, name: &str, state: State, done: u64, total: Option<u64>) -> JobView {
    sized(job(id, name, state), done, total)
}

fn view_json(view: &JobView) -> Value {
    serde_json::to_value(view).expect("a job")
}

fn event_of(notification: Request) -> Event {
    Event::from_notification(notification)
        .expect("a notification")
        .expect("a kind this build knows")
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn watch_with(jobs: Vec<JobView>) -> Watch {
    Watch::new(jobs, Some(10 * MIB))
}

// — the list: filter, sort, selection —

#[test]
fn a_watch_shows_every_job_it_holds() {
    let watch = watch_with(vec![view(A, "a.iso", State::Queued, 0, None)]);
    assert_eq!(watch.displayed().len(), 1);
    assert_eq!(watch.selected_job().map(|job| job.name.as_str()), Some("a.iso"));
}

#[test]
fn the_filter_keeps_the_jobs_whose_name_holds_it() {
    let mut watch = watch_with(vec![
        view(A, "apple.iso", State::Queued, 0, None),
        view(B, "banana.iso", State::Queued, 0, None),
    ]);
    watch.filter = "AP".to_owned();
    let shown = watch.displayed();
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].name, "apple.iso");
}

#[test]
fn sorting_by_name_ignores_case() {
    let mut watch = watch_with(vec![
        view(A, "ze.iso", State::Queued, 0, None),
        view(B, "apple.iso", State::Queued, 0, None),
        view(C, "Mango.iso", State::Queued, 0, None),
    ]);
    watch.sort = Sort::Name;
    let names: Vec<_> = watch.displayed().iter().map(|job| job.name.as_str()).collect();
    assert_eq!(names, ["apple.iso", "Mango.iso", "ze.iso"]);
}

#[test]
fn sorting_by_size_orders_by_the_total() {
    let mut watch = watch_with(vec![
        view(A, "big.iso", State::Queued, 0, Some(4 * GIB)),
        view(B, "small.iso", State::Queued, 0, Some(GIB)),
        view(C, "unknown.iso", State::Queued, 0, None),
    ]);
    watch.sort = Sort::Size;
    let names: Vec<_> = watch.displayed().iter().map(|job| job.name.as_str()).collect();
    assert_eq!(names, ["unknown.iso", "small.iso", "big.iso"]);
}

#[test]
fn sorting_by_progress_orders_by_the_share_done() {
    let mut watch = watch_with(vec![
        view(A, "half.iso", State::Active, 2 * GIB, Some(4 * GIB)),
        view(B, "full.iso", State::Complete, 4 * GIB, Some(4 * GIB)),
        view(C, "start.iso", State::Active, GIB, Some(4 * GIB)),
    ]);
    watch.sort = Sort::Progress;
    let names: Vec<_> = watch.displayed().iter().map(|job| job.name.as_str()).collect();
    assert_eq!(names, ["start.iso", "half.iso", "full.iso"]);
}

#[test]
fn sorting_by_state_orders_by_the_lifecycle_rank() {
    let mut watch = watch_with(vec![
        view(A, "done.iso", State::Complete, 0, None),
        view(B, "now.iso", State::Active, 0, None),
        view(C, "wait.iso", State::Queued, 0, None),
    ]);
    watch.sort = Sort::State;
    let names: Vec<_> = watch.displayed().iter().map(|job| job.name.as_str()).collect();
    assert_eq!(names, ["wait.iso", "now.iso", "done.iso"]);
}

#[test]
fn the_queue_sort_keeps_the_engine_order() {
    let mut watch = watch_with(vec![
        view(A, "a.iso", State::Queued, 0, None),
        view(B, "b.iso", State::Queued, 0, None),
        view(C, "c.iso", State::Queued, 0, None),
    ]);
    watch.sort = Sort::Name;
    watch.sort = Sort::Queue;
    let names: Vec<_> = watch.displayed().iter().map(|job| job.name.as_str()).collect();
    assert_eq!(names, ["a.iso", "b.iso", "c.iso"]);
}

#[test]
fn the_selection_slides_and_stays_inside_the_list() {
    let mut watch = watch_with(vec![
        view(A, "a.iso", State::Queued, 0, None),
        view(B, "b.iso", State::Queued, 0, None),
    ]);
    assert_eq!(watch.selected, 0);
    watch.press(Action::Down);
    assert_eq!(watch.selected, 1);
    watch.press(Action::Down);
    assert_eq!(watch.selected, 1);
    watch.press(Action::Up);
    assert_eq!(watch.selected, 0);
    watch.press(Action::Up);
    assert_eq!(watch.selected, 0);
}

#[test]
fn a_shorter_list_pulls_the_selection_back() {
    let mut watch = watch_with(vec![
        view(A, "a.iso", State::Queued, 0, None),
        view(B, "b.iso", State::Queued, 0, None),
    ]);
    watch.selected = 1;
    watch.set_jobs(vec![view(A, "a.iso", State::Queued, 0, None)]);
    assert_eq!(watch.selected, 0);
}

#[test]
fn a_new_list_drops_the_rates_of_jobs_it_no_longer_holds() {
    let mut watch = watch_with(vec![view(A, "a.iso", State::Active, 0, None)]);
    watch.rates.insert(A.to_owned(), 24 * MIB);
    watch.rates.insert(B.to_owned(), 5 * MIB);
    watch.set_jobs(vec![view(A, "a.iso", State::Active, 0, None)]);
    assert_eq!(watch.rates.get(A), Some(&(24 * MIB)));
    assert_eq!(watch.rates.get(B), None);
}

#[test]
fn the_header_counts_only_the_jobs_downloading_now() {
    let mut watch = watch_with(vec![
        view(A, "now.iso", State::Active, 0, Some(4 * GIB)),
        view(B, "wait.iso", State::Queued, 0, None),
        view(C, "done.iso", State::Complete, 0, None),
    ]);
    watch.rates.insert(A.to_owned(), 24 * MIB);
    watch.rates.insert(B.to_owned(), 5 * MIB);
    assert_eq!(watch.active_count(), 1);
    assert_eq!(watch.total_rate(), 24 * MIB);
    assert_eq!(watch.rate_of(&watch.jobs[0]), 24 * MIB);
}

// — what an engine event does to the state —

#[test]
fn a_progress_event_fills_the_rate_and_the_share() {
    let mut watch = watch_with(vec![view(A, "a.iso", State::Active, 0, Some(4 * GIB))]);
    watch.apply(&event_of(events::progress(1, A, GIB, Some(4 * GIB), 24 * MIB)));
    assert_eq!(watch.rate_of(&watch.jobs[0]), 24 * MIB);
    assert_eq!(watch.jobs[0].completed_bytes, GIB);
    assert_eq!(watch.total_rate(), 24 * MIB);
}

#[test]
fn a_state_event_carrying_a_view_replaces_the_job() {
    let mut watch = watch_with(vec![view(A, "a.iso", State::Active, 0, Some(4 * GIB))]);
    let done = view(A, "a.iso", State::Complete, 4 * GIB, Some(4 * GIB));
    watch.apply(&event_of(events::state(
        1,
        A,
        "a.iso",
        "active",
        "complete",
        Some(view_json(&done)),
    )));
    assert_eq!(watch.jobs[0].state, bw_core::job::JobState::Complete);
    assert_eq!(watch.active_count(), 0);
}

#[test]
fn a_state_event_with_no_view_is_the_job_leaving() {
    let mut watch = watch_with(vec![view(A, "a.iso", State::Active, 0, Some(4 * GIB))]);
    watch.apply(&event_of(events::state(
        1, A, "a.iso", "active", "complete", None,
    )));
    assert!(watch.jobs.is_empty());
}

// — what a key asks the engine to do —

#[test]
fn p_resumes_a_paused_job_and_pauses_the_rest() {
    let mut watch = watch_with(vec![view(A, "a.iso", paused(), 0, None)]);
    assert_eq!(
        watch.press(Action::PauseResume),
        Some(Pending::Resume(A.to_owned()))
    );
    let mut watch = watch_with(vec![view(A, "a.iso", State::Active, 0, None)]);
    assert_eq!(
        watch.press(Action::PauseResume),
        Some(Pending::Pause(A.to_owned()))
    );
}

#[test]
fn r_asks_for_the_selected_job_to_be_retried() {
    let mut watch = watch_with(vec![view(A, "a.iso", failed(), 0, None)]);
    assert_eq!(watch.press(Action::Retry), Some(Pending::Retry(A.to_owned())));
}

#[test]
fn d_asks_first_and_removes_only_on_a_yes() {
    let mut watch = watch_with(vec![view(A, "a.iso", State::Complete, 0, None)]);
    assert_eq!(watch.press(Action::Remove), None);
    assert_eq!(watch.mode, Mode::Confirming);
    assert_eq!(watch.confirming.as_deref(), Some(A));
    assert_eq!(
        watch.press(Action::ConfirmYes),
        Some(Pending::Remove(A.to_owned()))
    );
    assert_eq!(watch.mode, Mode::Normal);
    assert_eq!(watch.confirming, None);
}

#[test]
fn d_is_called_off_by_a_no() {
    let mut watch = watch_with(vec![view(A, "a.iso", State::Complete, 0, None)]);
    watch.press(Action::Remove);
    assert_eq!(watch.press(Action::ConfirmNo), None);
    assert_eq!(watch.mode, Mode::Normal);
    assert_eq!(watch.confirming, None);
}

#[test]
fn the_filter_takes_characters_and_gives_them_back() {
    let mut watch = watch_with(vec![view(A, "apple.iso", State::Queued, 0, None)]);
    watch.press(Action::StartFilter);
    assert_eq!(watch.mode, Mode::Filtering);
    watch.press(Action::FilterChar('a'));
    watch.press(Action::FilterChar('p'));
    assert_eq!(watch.filter, "ap");
    watch.press(Action::FilterBackspace);
    assert_eq!(watch.filter, "a");
    watch.press(Action::FilterSubmit);
    assert_eq!(watch.mode, Mode::Normal);
}

#[test]
fn s_cycles_the_sort_and_help_closes_on_any_key() {
    let mut watch = watch_with(vec![view(A, "a.iso", State::Queued, 0, None)]);
    watch.press(Action::CycleSort);
    assert_eq!(watch.sort, Sort::Name);
    watch.press(Action::CycleSort);
    assert_eq!(watch.sort, Sort::Size);
    watch.press(Action::Help);
    assert_eq!(watch.mode, Mode::Help);
    watch.press(Action::Dismiss);
    assert_eq!(watch.mode, Mode::Normal);
}

// — what each key stands for —

#[test]
fn the_navigation_and_control_keys_mean_their_actions() {
    assert_eq!(action_of(&key(KeyCode::Up), Mode::Normal), Action::Up);
    assert_eq!(action_of(&key(KeyCode::Char('k')), Mode::Normal), Action::Up);
    assert_eq!(action_of(&key(KeyCode::Down), Mode::Normal), Action::Down);
    assert_eq!(action_of(&key(KeyCode::Char('j')), Mode::Normal), Action::Down);
    assert_eq!(
        action_of(&key(KeyCode::Char('p')), Mode::Normal),
        Action::PauseResume
    );
    assert_eq!(action_of(&key(KeyCode::Char('r')), Mode::Normal), Action::Retry);
    assert_eq!(action_of(&key(KeyCode::Char('d')), Mode::Normal), Action::Remove);
    assert_eq!(
        action_of(&key(KeyCode::Char('/')), Mode::Normal),
        Action::StartFilter
    );
    assert_eq!(
        action_of(&key(KeyCode::Char('s')), Mode::Normal),
        Action::CycleSort
    );
    assert_eq!(action_of(&key(KeyCode::Char('?')), Mode::Normal), Action::Help);
    assert_eq!(action_of(&key(KeyCode::Char('q')), Mode::Normal), Action::Quit);
}

#[test]
fn ctrl_c_interrupts_from_every_mode() {
    let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
    for mode in [Mode::Normal, Mode::Filtering, Mode::Help, Mode::Confirming] {
        assert_eq!(action_of(&ctrl_c, mode), Action::Interrupt, "in {mode:?}");
    }
}

#[test]
fn a_key_release_stands_for_nothing() {
    let release = KeyEvent::new_with_kind(KeyCode::Char('j'), KeyModifiers::NONE, KeyEventKind::Release);
    assert_eq!(action_of(&release, Mode::Normal), Action::None);
}

#[test]
fn while_filtering_every_character_is_the_filter() {
    assert_eq!(
        action_of(&key(KeyCode::Char('a')), Mode::Filtering),
        Action::FilterChar('a')
    );
    assert_eq!(
        action_of(&key(KeyCode::Backspace), Mode::Filtering),
        Action::FilterBackspace
    );
    assert_eq!(
        action_of(&key(KeyCode::Enter), Mode::Filtering),
        Action::FilterSubmit
    );
    assert_eq!(
        action_of(&key(KeyCode::Esc), Mode::Filtering),
        Action::FilterSubmit
    );
    assert_eq!(
        action_of(&key(KeyCode::Char('j')), Mode::Filtering),
        Action::FilterChar('j')
    );
}

#[test]
fn while_confirming_yes_and_no_are_read() {
    assert_eq!(
        action_of(&key(KeyCode::Char('y')), Mode::Confirming),
        Action::ConfirmYes
    );
    assert_eq!(
        action_of(&key(KeyCode::Char('Y')), Mode::Confirming),
        Action::ConfirmYes
    );
    assert_eq!(
        action_of(&key(KeyCode::Char('n')), Mode::Confirming),
        Action::ConfirmNo
    );
    assert_eq!(action_of(&key(KeyCode::Esc), Mode::Confirming), Action::ConfirmNo);
    assert_eq!(
        action_of(&key(KeyCode::Char('d')), Mode::Confirming),
        Action::None
    );
}

#[test]
fn the_help_overlay_closes_on_any_key_but_ctrl_c() {
    assert_eq!(action_of(&key(KeyCode::Char('x')), Mode::Help), Action::Dismiss);
    assert_eq!(action_of(&key(KeyCode::Char('q')), Mode::Help), Action::Dismiss);
}

// — what the screen draws —

#[test]
fn the_header_counts_the_active_jobs_and_names_the_limit() {
    let mut watch = watch_with(vec![view(A, "now.iso", State::Active, 0, Some(4 * GIB))]);
    watch.rates.insert(A.to_owned(), 24 * MIB);
    let lines = render(&watch, 80, false);
    assert_eq!(lines[0], "1 active · 24.0 MiB/s · limit 10.0 MiB/s");
}

#[test]
fn the_header_reads_the_disconnect_line_when_the_engine_is_away() {
    let mut watch = watch_with(vec![view(A, "a.iso", State::Active, 0, None)]);
    watch.disconnected = true;
    let lines = render(&watch, 80, false);
    assert_eq!(lines[0], "Engine disconnected, reconnecting…");
}

#[test]
fn the_table_marks_the_row_the_selection_rests_on() {
    let mut watch = watch_with(vec![
        view(A, "a.iso", State::Queued, 0, None),
        view(B, "b.iso", State::Queued, 0, None),
    ]);
    watch.selected = 1;
    let lines = render(&watch, 80, false);
    let marked: Vec<_> = lines.iter().filter(|line| line.contains('▸')).collect();
    assert_eq!(marked.len(), 1);
    assert!(marked[0].contains("b.iso"));
}

#[test]
fn the_table_fills_a_live_speed_and_time_left() {
    let mut watch = watch_with(vec![view(A, "big.iso", State::Active, GIB, Some(4 * GIB))]);
    watch.rates.insert(A.to_owned(), 24 * MIB);
    let lines = render(&watch, 100, false);
    let row = lines
        .iter()
        .find(|line| line.contains("big.iso"))
        .expect("the row");
    assert!(row.contains("24.0 MiB/s"), "{row}");
    assert!(row.contains("2m 8s"), "{row}");
    assert!(row.contains("25%"), "{row}");
}

#[test]
fn an_empty_list_says_so_under_the_header() {
    let watch = watch_with(Vec::new());
    let lines = render(&watch, 80, false);
    assert_eq!(lines[1], "No downloads.");
}

#[test]
fn the_status_shows_the_filter_being_typed_and_the_sort_chosen() {
    let mut watch = watch_with(vec![view(A, "apple.iso", State::Queued, 0, None)]);
    watch.mode = Mode::Filtering;
    watch.filter = "ap".to_owned();
    watch.sort = Sort::Name;
    let lines = render(&watch, 80, false);
    assert!(lines.contains(&"filter: ap".to_owned()), "{lines:?}");
    assert!(lines.contains(&"sort: name".to_owned()), "{lines:?}");
}

#[test]
fn the_status_asks_before_it_removes() {
    let mut watch = watch_with(vec![view(A, "a.iso", State::Complete, 0, None)]);
    watch.press(Action::Remove);
    let lines = render(&watch, 80, false);
    assert!(lines.contains(&"remove a.iso? [y/N]".to_owned()), "{lines:?}");
}

#[test]
fn the_help_overlay_lists_the_keys() {
    let mut watch = watch_with(vec![view(A, "a.iso", State::Queued, 0, None)]);
    watch.mode = Mode::Help;
    let lines = render(&watch, 80, false);
    assert!(
        lines.iter().any(|line| line.contains("pause or resume")),
        "{lines:?}"
    );
    assert!(
        lines.iter().any(|line| line.contains("filter by name")),
        "{lines:?}"
    );
}

#[test]
fn the_footer_lists_the_keys() {
    let watch = watch_with(vec![view(A, "a.iso", State::Queued, 0, None)]);
    let lines = render(&watch, 80, false);
    assert_eq!(
        lines.last().unwrap(),
        "↑↓/jk select  p pause/resume  r retry  d remove  / filter  s sort  ? help  q quit"
    );
}

#[test]
fn the_pending_carries_the_method_and_the_id() {
    assert_eq!(Pending::Pause(A.to_owned()).method(), "job.pause");
    assert_eq!(Pending::Resume(A.to_owned()).method(), "job.resume");
    assert_eq!(Pending::Retry(A.to_owned()).method(), "job.retry");
    assert_eq!(Pending::Remove(A.to_owned()).method(), "job.remove");
    assert_eq!(Pending::Remove(B.to_owned()).id(), B);
}

#[test]
fn the_sort_cycles_through_every_column_and_back() {
    assert_eq!(Sort::Queue.next(), Sort::Name);
    assert_eq!(Sort::Name.next(), Sort::Size);
    assert_eq!(Sort::Size.next(), Sort::Progress);
    assert_eq!(Sort::Progress.next(), Sort::State);
    assert_eq!(Sort::State.next(), Sort::Queue);
    assert_eq!(Sort::Progress.name(), "progress");
}
