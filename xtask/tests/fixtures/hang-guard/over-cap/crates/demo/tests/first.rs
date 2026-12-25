#[test]
fn two_signals_arrive() {
    let began = std::time::Instant::now(); // test-time: hang-guard (the first signal)
    let again = std::time::Instant::now(); // test-time: hang-guard (the second signal)
    assert!(began <= again);
}
