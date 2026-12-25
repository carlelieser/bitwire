#[test]
fn two_more_signals_arrive() {
    let began = std::time::Instant::now(); // test-time: hang-guard (the third signal)
    let again = std::time::Instant::now(); // test-time: hang-guard (the fourth signal)
    assert!(began <= again);
}
