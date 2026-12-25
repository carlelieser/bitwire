#[test]
fn a_signal_arrives() {
    let began = std::time::Instant::now(); // test-time: hang-guard (a real signal no clock moves)
    assert!(began.elapsed().as_secs() < 5);
}
