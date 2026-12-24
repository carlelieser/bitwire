//! A job named on the command line: a full id, or 4 to 26 characters of
//! its start, in either case. `show` reads the job named, so it stands for
//! every command that takes one. The ids are fixed, and the fake engine
//! finds the jobs a prefix starts as the engine does.

use crate::support::library::{Held, job, sized};
use bw_core::api::job::JobView;
use bw_core::job::State;

const ONE: &str = "01HF8Q2K3M0000000000000001";
const TWO: &str = "01HF8Q2K3M0000000000000002";
const THREE: &str = "01HF8Q5NZZ0000000000000003";
const FOUR: &str = "01HG0A1B2C0000000000000004";
const FIVE: &str = "01J2K3M4N50000000000000005";

fn jobs() -> Vec<JobView> {
    [
        (ONE, "one.iso"),
        (TWO, "two.iso"),
        (THREE, "three.iso"),
        (FOUR, "four.iso"),
        (FIVE, "five.iso"),
    ]
    .map(|(id, name)| sized(job(id, name, State::Queued), 0, Some(10)))
    .to_vec()
}

/// The name `show` prints for the job `reference` names.
async fn named(held: &Held, reference: &str) -> String {
    let ran = held.bitwire(&["show", reference, "--json"]).await;
    assert_eq!((ran.code, ran.err.as_str()), (0, ""), "{reference}");
    let job: serde_json::Value = serde_json::from_str(&ran.out).expect("JSON");
    job["name"].as_str().expect("a name").to_owned()
}

#[tokio::test]
async fn a_full_id_names_its_job() {
    let held = Held::start(jobs(), 100);

    assert_eq!(named(&held, TWO).await, "two.iso");
}

#[tokio::test]
async fn a_unique_prefix_of_four_characters_names_its_job() {
    let held = Held::start(jobs(), 100);

    assert_eq!(named(&held, "01J2").await, "five.iso");
    assert_eq!(named(&held, "01HG").await, "four.iso");
}

#[tokio::test]
async fn a_prefix_in_lower_case_names_the_same_job() {
    let held = Held::start(jobs(), 100);

    assert_eq!(named(&held, &THREE.to_lowercase()[..12]).await, "three.iso");
    assert_eq!(
        held.seen.params_of("job.list")[0]["idPrefix"],
        THREE.to_lowercase()[..12]
    );
}

#[tokio::test]
async fn a_prefix_of_several_jobs_exits_2_listing_them() {
    let held = Held::start(jobs(), 100);

    let ran = held.bitwire(&["show", "01HF"]).await;

    assert_eq!((ran.code, ran.out.as_str()), (2, ""));
    assert_eq!(
        ran.err,
        format!(
            "error: 01HF matches more than one download:\n  {ONE}  one.iso\n  {TWO}  two.iso\n  01HF8Q5N  three.iso\n\
             hint: use more characters of the id.\n"
        )
    );
    assert!(held.seen.params_of("job.get").is_empty(), "no job was read");
}

#[tokio::test]
async fn a_prefix_of_eleven_or_more_jobs_lists_ten_and_says_there_are_more() {
    let many: Vec<JobView> = (1..=12)
        .map(|number| {
            sized(
                job(
                    &format!("01HF8Q2K3M00000000000000{number:02}"),
                    "x.iso",
                    State::Queued,
                ),
                0,
                None,
            )
        })
        .collect();
    let held = Held::start(many, 100);

    let ran = held.bitwire(&["show", "01HF"]).await;

    assert_eq!(ran.code, 2);
    assert_eq!(ran.err.lines().filter(|line| line.contains("x.iso")).count(), 10);
    assert!(ran.err.contains("\n  and more\nhint:"), "{}", ran.err);
    assert_eq!(held.seen.params_of("job.list")[0]["limit"], 11);
}

#[tokio::test]
async fn a_prefix_no_job_starts_exits_1() {
    let held = Held::start(jobs(), 100);

    let ran = held.bitwire(&["show", "7ZZZ"]).await;

    assert_eq!((ran.code, ran.out.as_str()), (1, ""));
    assert_eq!(ran.err, "error: no download matches 7ZZZ\n");
}

#[tokio::test]
async fn a_reference_of_3_or_27_characters_is_refused_without_asking_the_engine() {
    let held = Held::start(jobs(), 100);
    let too_long = format!("{ONE}0");

    for reference in ["01H", too_long.as_str()] {
        let ran = held.bitwire(&["show", reference]).await;

        assert_eq!((ran.code, ran.out.as_str()), (2, ""), "{reference}");
        assert_eq!(
            ran.err,
            format!(
                "error: '{reference}' is not a download's id\n\
                 hint: give 4 to 26 characters of its id, as 'bitwire ls' prints it.\n"
            )
        );
    }
    assert!(held.seen.params_of("job.list").is_empty());
}
