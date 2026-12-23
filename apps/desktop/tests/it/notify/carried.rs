use bitwire_desktop::notify::carried::{effect_of, words_of};
use bitwire_desktop::notify::content::Effect;

const JOB: &str = "01J9ZQ3W4X5Y6Z7A8B9C0D1E2F";

fn job() -> String {
    JOB.to_owned()
}

#[test]
fn each_effect_on_one_job_comes_back_from_its_words() {
    let effects = [
        Effect::OpenJob { id: job() },
        Effect::RevealJob { id: job() },
        Effect::ShowJobs { ids: vec![job()] },
    ];

    for effect in effects {
        let (verb, id) = words_of(&effect).expect("words");
        assert_eq!(effect_of(verb, id), Some(effect.clone()));
    }
}

#[test]
fn effects_on_several_jobs_or_on_links_carry_nothing() {
    assert_eq!(
        words_of(&Effect::ShowJobs {
            ids: vec![job(), job()]
        }),
        None
    );
    assert_eq!(
        words_of(&Effect::Add {
            text: "https://a.example/a.iso".to_owned()
        }),
        None
    );
}

#[test]
fn only_bitwires_verbs_on_a_job_id_as_the_engine_writes_it_are_taken() {
    assert_eq!(effect_of("delete", JOB), None);
    assert_eq!(effect_of("OPEN", JOB), None);
    assert_eq!(effect_of("open", &JOB.to_lowercase()), None);
    assert_eq!(effect_of("open", "id-a.iso"), None);
    assert_eq!(effect_of("open", ""), None);
}
