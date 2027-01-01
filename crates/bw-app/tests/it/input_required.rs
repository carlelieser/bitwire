use crate::support::{Fixture, GatedProtocol, URL};
use bw_app::AddJob;
use bw_core::job::{PauseReason, State};
use bw_core::locator::Locator;
use bw_core::ports::InputForm;

const ASKING: State = State::Paused {
    reason: PauseReason::InputRequired,
    resume_step: None,
};

const BY_THE_PERSON: State = State::Paused {
    reason: PauseReason::User,
    resume_step: None,
};

fn add() -> AddJob {
    AddJob {
        input: Locator::parse(URL).expect("fixture URL"),
        directory: None,
        queue: None,
    }
}

fn challenge(number: usize) -> InputForm {
    InputForm(format!("challenge {number}"))
}

#[tokio::test(start_paused = true)]
async fn a_pause_by_the_person_replaces_the_request_and_resume_meets_a_fresh_challenge() {
    let fixture = Fixture::start(GatedProtocol::open().asking_for_input()).await;
    let job = fixture.engine.add(add()).await.expect("add");
    fixture.wait_for_state(job.id, ASKING).await;
    assert_eq!(fixture.protocol.asked(), [challenge(1)]);

    let paused = fixture.engine.pause(job.id).await.expect("pause");

    assert_eq!(paused.status.state, BY_THE_PERSON, "the request no longer stands");
    assert_eq!(paused.failure_message(), None);
    assert_eq!(paused.failure_challenge(), None);
    fixture.engine.resume(job.id).await.expect("resume");
    let asked_again = fixture.wait_for_state(job.id, ASKING).await;
    assert_eq!(
        fixture.protocol.asked(),
        [challenge(1), challenge(2)],
        "the resumed attempt asked the source again"
    );
    assert_eq!(asked_again.failure_challenge(), None);
}
