//! The ids are fixed, so each prints at the 8 characters the table's floor
//! gives it unless a test says otherwise.

use crate::support::library::{Held, job, night_queue, sized};
use crate::support::schema::violations_of_result;
use bitwire::Terminal;
use bw_core::api::job::JobView;
use bw_core::job::{Failure, JobErrorKind, PauseReason, State};
use serde_json::{Value, json};

const FIRST: &str = "01H1000000000000000000000A";
const SECOND: &str = "01H2000000000000000000000B";
const THIRD: &str = "01H3000000000000000000000C";
const FOURTH: &str = "01H4000000000000000000000D";
const FIFTH: &str = "01H5000000000000000000000E";

const DEFAULT_TABLE: &str = "\
ID        NAME                     SIZE  PROGRESS  SPEED  ETA  STATE
01H10000  a.iso                   512 B        0%      -    -  queued
01H20000  bb.iso                2.0 MiB       50%      -    -  downloading
01H30000  cccccc-long-name.iso        -         -      -    -  paused
";

fn jobs() -> Vec<JobView> {
    let paused = State::Paused {
        reason: PauseReason::User,
        resume_step: None,
    };
    let failed = State::Failed(Failure {
        kind: JobErrorKind::Network,
        failed_step: None,
    });
    let mut night = sized(job(FIFTH, "e.iso", failed), 100, Some(1_073_741_000));
    night.queue = night_queue();
    vec![
        sized(job(FIRST, "a.iso", State::Queued), 0, Some(512)),
        sized(job(SECOND, "bb.iso", State::Active), 1_048_576, Some(2_097_152)),
        sized(job(THIRD, "cccccc-long-name.iso", paused), 0, None),
        sized(
            job(FOURTH, "d.iso", State::Complete),
            4_724_464_026,
            Some(4_724_464_026),
        ),
        night,
    ]
}

fn on_terminal(width: usize) -> Terminal {
    Terminal {
        width: Some(width),
        has_no_color: false,
    }
}

fn on_terminal_without_color(width: usize) -> Terminal {
    Terminal {
        has_no_color: true,
        ..on_terminal(width)
    }
}

fn states_asked(held: &Held) -> Value {
    held.seen.params_of("job.list")[0]["states"].clone()
}

#[tokio::test]
async fn lists_the_downloads_that_are_not_over_as_a_table() {
    let held = Held::start(jobs(), 100);

    let ran = held.bitwire(&["ls"]).await;

    assert_eq!((ran.code, ran.err.as_str()), (0, ""));
    assert_eq!(ran.out, DEFAULT_TABLE);
    let asked = states_asked(&held);
    assert_eq!(
        asked,
        json!([
            "starting",
            "resolving",
            "active",
            "verifying",
            "post_processing",
            "queued",
            "waiting",
            "paused"
        ])
    );
}

#[tokio::test]
async fn all_adds_the_downloads_that_are_over() {
    let held = Held::start(jobs(), 100);

    let ran = held.bitwire(&["ls", "--all"]).await;

    let expected = format!(
        "{DEFAULT_TABLE}01H40000  d.iso                 4.4 GiB      100%      -    -  completed\n\
         01H50000  e.iso                 1.0 GiB        0%      -    -  failed\n"
    );
    assert_eq!(ran.out, expected);
    assert!(held.seen.params_of("job.list")[0].get("states").is_none());
}

#[tokio::test]
async fn pages_are_followed_to_the_end() {
    let held = Held::start(jobs(), 2);

    let ran = held.bitwire(&["ls", "--all"]).await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    assert_eq!(ran.out.lines().count(), 6, "{}", ran.out);
    let cursors: Vec<Value> = held
        .seen
        .params_of("job.list")
        .iter()
        .map(|params| params.get("cursor").cloned().unwrap_or(Value::Null))
        .collect();
    assert_eq!(cursors, [Value::Null, json!("2"), json!("4")]);
}

#[tokio::test]
async fn limit_stops_at_that_many_downloads() {
    let held = Held::start(jobs(), 2);

    let ran = held.bitwire(&["ls", "--all", "--limit", "3"]).await;

    assert_eq!(ran.out.lines().count(), 4, "{}", ran.out);
    let asked: Vec<Value> = held
        .seen
        .params_of("job.list")
        .iter()
        .map(|params| params["limit"].clone())
        .collect();
    assert_eq!(asked, [json!(3), json!(1)]);
}

#[tokio::test]
async fn no_downloads_say_so_on_stderr_and_print_nothing() {
    let held = Held::start(Vec::new(), 100);

    let ran = held.bitwire(&["ls"]).await;

    assert_eq!(
        (ran.code, ran.out.as_str(), ran.err.as_str()),
        (0, "", "No downloads.\n")
    );
}

#[tokio::test]
async fn state_asks_for_the_states_named() {
    let held = Held::start(jobs(), 100);

    let ran = held.bitwire(&["ls", "--state", "completed,failed"]).await;

    assert_eq!(states_asked(&held), json!(["complete", "failed"]));
    assert_eq!(ran.out.lines().count(), 3, "{}", ran.out);
    assert!(
        ran.out.contains("completed") && ran.out.contains("failed"),
        "{}",
        ran.out
    );
}

#[tokio::test]
async fn queue_is_found_by_name_ignoring_case() {
    let held = Held::start(jobs(), 100);

    let ran = held.bitwire(&["ls", "--all", "--queue", "NIGHT"]).await;

    assert_eq!(ran.out.lines().count(), 2, "{}", ran.out);
    assert_eq!(held.seen.params_of("job.list")[0]["queue"], night_queue());
}

#[tokio::test]
async fn a_queue_that_does_not_exist_exits_2_with_a_hint() {
    let held = Held::start(jobs(), 100);

    let ran = held.bitwire(&["ls", "--queue", "day"]).await;

    assert_eq!((ran.code, ran.out.as_str()), (2, ""));
    assert_eq!(
        ran.err,
        "error: no queue named day\nhint: run 'bitwire queue ls' to list them.\n"
    );
    assert!(held.seen.params_of("job.list").is_empty());
}

#[tokio::test]
async fn category_and_search_go_to_the_engine() {
    let held = Held::start(jobs(), 100);

    held.bitwire(&["ls", "--category", "video", "--search", "iso"])
        .await;

    let asked = &held.seen.params_of("job.list")[0];
    assert_eq!(
        (&asked["category"], &asked["query"]),
        (&json!("video"), &json!("iso"))
    );
}

#[tokio::test]
async fn a_narrow_terminal_cuts_the_middle_of_names_and_a_pipe_cuts_nothing() {
    let held = Held::start(jobs(), 100);

    let narrow = held.bitwire_on(&["ls"], on_terminal_without_color(70)).await;
    let piped = held.bitwire(&["ls"]).await;

    let expected = "\
ID        NAME                 SIZE  PROGRESS  SPEED  ETA  STATE
01H10000  a.iso               512 B        0%      -    -  queued
01H20000  bb.iso            2.0 MiB       50%      -    -  downloading
01H30000  cccccc-l…ame.iso        -         -      -    -  paused
";
    assert_eq!(narrow.out, expected);
    assert_eq!(piped.out, DEFAULT_TABLE);
}

#[tokio::test]
async fn a_terminal_too_narrow_for_the_other_columns_leaves_names_ten_characters() {
    let held = Held::start(jobs(), 100);

    let ran = held.bitwire_on(&["ls"], on_terminal_without_color(20)).await;

    let expected = "\
ID        NAME           SIZE  PROGRESS  SPEED  ETA  STATE
01H10000  a.iso         512 B        0%      -    -  queued
01H20000  bb.iso      2.0 MiB       50%      -    -  downloading
01H30000  ccccc….iso        -         -      -    -  paused
";
    assert_eq!(ran.out, expected);
}

#[tokio::test]
async fn color_follows_the_terminal_no_color_and_the_option() {
    let held = Held::start(jobs(), 100);
    let tty = on_terminal(120);
    let no_color = on_terminal_without_color(120);

    let auto = held.bitwire_on(&["ls", "--all"], tty).await;
    let asked_off = held.bitwire_on(&["ls", "--all"], no_color).await;
    let never = held.bitwire_on(&["ls", "--all", "--color", "never"], tty).await;
    let piped = held.bitwire(&["ls", "--all"]).await;
    let always = held.bitwire(&["ls", "--all", "--color", "always"]).await;

    assert!(auto.out.contains("\x1b[1mID"), "{}", auto.out);
    assert!(auto.out.contains("\x1b[31mfailed\x1b[0m"), "{}", auto.out);
    for plain in [asked_off, never, piped] {
        assert!(!plain.out.contains('\x1b'), "{}", plain.out);
    }
    assert!(always.out.contains("\x1b[32mcompleted\x1b[0m"), "{}", always.out);
    assert!(always.out.contains("\x1b[33mpaused\x1b[0m"), "{}", always.out);
}

#[tokio::test]
async fn json_is_the_engines_answer_when_one_call_holds_it() {
    let held = Held::start(jobs(), 100);

    let ran = held.bitwire(&["ls", "--json"]).await;

    let document: Value = serde_json::from_str(&ran.out).expect("JSON");
    assert_eq!(violations_of_result("job.list", &document), Vec::<String>::new());
    assert_eq!(document["jobs"].as_array().map(Vec::len), Some(3));
    assert_eq!(document["total"], 3);
    assert!(document.get("nextCursor").is_none());
    assert_eq!(document["jobs"][0]["idPrefixLength"], 4);
}

#[tokio::test]
async fn json_over_several_pages_is_one_list_with_every_job() {
    let held = Held::start(jobs(), 2);

    let ran = held.bitwire(&["ls", "--all", "--json"]).await;

    let document: Value = serde_json::from_str(&ran.out).expect("JSON");
    assert_eq!(violations_of_result("job.list", &document), Vec::<String>::new());
    assert_eq!(document["jobs"].as_array().map(Vec::len), Some(5));
    assert_eq!(document["total"], 5);
    assert!(document.get("nextCursor").is_none());
}

#[tokio::test]
async fn json_stopped_by_limit_keeps_the_cursor_after_its_last_job() {
    let held = Held::start(jobs(), 2);

    let ran = held.bitwire(&["ls", "--all", "--limit", "3", "--json"]).await;

    let document: Value = serde_json::from_str(&ran.out).expect("JSON");
    assert_eq!(violations_of_result("job.list", &document), Vec::<String>::new());
    assert_eq!(document["jobs"].as_array().map(Vec::len), Some(3));
    assert_eq!(document["nextCursor"], "3");
}

#[tokio::test]
async fn a_limit_past_a_page_asks_for_the_most_a_page_holds() {
    let held = Held::start(jobs(), 100);

    held.bitwire(&["ls", "--limit", "5000"]).await;

    assert_eq!(held.seen.params_of("job.list")[0]["limit"], 1_000);
}

#[tokio::test]
async fn no_downloads_in_json_are_an_empty_list() {
    let held = Held::start(Vec::new(), 100);

    let ran = held.bitwire(&["ls", "--json"]).await;

    assert_eq!(
        (ran.out.as_str(), ran.err.as_str()),
        ("{\"jobs\":[],\"total\":0}\n", "")
    );
}

#[tokio::test]
async fn quiet_prints_nothing() {
    let held = Held::start(jobs(), 100);

    let ran = held.bitwire(&["ls", "-q"]).await;

    assert_eq!((ran.code, ran.out.as_str(), ran.err.as_str()), (0, "", ""));
}

const TWIN_A: &str = "01HG0A1B2C3D00000000000001";
const TWIN_B: &str = "01HG0A1B2C3E00000000000002";
const APART: &str = "01J100000000000000000000A0";

#[tokio::test]
async fn ids_that_share_their_first_characters_print_longer_and_each_names_its_job() {
    let held = Held::start(
        [(TWIN_A, "x.iso"), (TWIN_B, "y.iso"), (APART, "z.iso")]
            .map(|(id, name)| sized(job(id, name, State::Queued), 0, Some(1024)))
            .to_vec(),
        100,
    );

    let ran = held.bitwire(&["ls"]).await;

    let expected = "\
ID            NAME      SIZE  PROGRESS  SPEED  ETA  STATE
01HG0A1B2C3D  x.iso  1.0 KiB        0%      -    -  queued
01HG0A1B2C3E  y.iso  1.0 KiB        0%      -    -  queued
01J10000      z.iso  1.0 KiB        0%      -    -  queued
";
    assert_eq!(ran.out, expected);
    for (printed, name) in [("01HG0A1B2C3D", "x.iso"), ("01HG0A1B2C3E", "y.iso")] {
        let shown = held.bitwire(&["show", printed, "--json"]).await;
        let job: Value = serde_json::from_str(&shown.out).expect("JSON");
        assert_eq!(job["name"], name, "{printed}");
    }
}

#[tokio::test]
async fn private_downloads_are_marked() {
    let mut private = sized(job(FIRST, "a.iso", State::Queued), 0, Some(512));
    private.is_private = true;
    let held = Held::start(vec![private], 100);

    let ran = held.bitwire(&["ls"]).await;

    assert_eq!(ran.code, 0, "{}", ran.err);
    assert!(ran.out.contains("a.iso [private]"), "{}", ran.out);
    let document: Value = serde_json::from_str(&held.bitwire(&["ls", "--json"]).await.out).expect("JSON");
    assert_eq!(document["jobs"][0]["isPrivate"], json!(true));
}

#[tokio::test]
async fn json_rows_leave_speed_and_eta_out() {
    let held = Held::start(jobs(), 100);

    let ran = held.bitwire(&["ls", "--json"]).await;

    let document: Value = serde_json::from_str(&ran.out).expect("JSON");
    for row in document["jobs"].as_array().expect("jobs") {
        for key in ["speed", "eta"] {
            assert!(row.get(key).is_none(), "{key} in {row}");
        }
    }
}
