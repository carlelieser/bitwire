use bw_core::client::{ComponentTooLarge, client_prefix, client_version, prefix_for};

fn prefix(major: u64, minor: u64, patch: u64, pre: &str) -> String {
    let bytes = prefix_for(major, minor, patch, pre).expect("components within 35");
    String::from_utf8(bytes.to_vec()).expect("ASCII")
}

#[test]
fn a_release_sends_a_zero() {
    assert_eq!(prefix(0, 1, 0, ""), "-BV0100-");
    assert_eq!(prefix(0, 3, 0, ""), "-BV0300-");
}

#[test]
fn a_dev_build_sends_a_z() {
    assert_eq!(prefix(0, 1, 0, "dev"), "-BV010Z-");
}

#[test]
fn a_release_candidate_sends_a_z() {
    assert_eq!(prefix(0, 1, 0, "rc.1"), "-BV010Z-");
}

#[test]
fn a_component_past_nine_is_a_letter() {
    assert_eq!(prefix(1, 12, 0, ""), "-BV1C00-");
    assert_eq!(prefix(35, 35, 35, ""), "-BVZZZ0-");
}

#[test]
fn a_component_past_35_is_refused() {
    assert_eq!(prefix_for(0, 36, 0, ""), Err(ComponentTooLarge { component: 36 }));
    assert_eq!(prefix_for(36, 0, 0, ""), Err(ComponentTooLarge { component: 36 }));
    assert_eq!(
        prefix_for(0, 0, 100, ""),
        Err(ComponentTooLarge { component: 100 })
    );
}

#[test]
fn this_build_announces_its_own_version() {
    let version = client_version();
    let mut parts = version.split(['.', '-']);
    let numbers: Vec<u64> = parts
        .by_ref()
        .take(3)
        .map(|part| part.parse().expect("number"))
        .collect();
    let pre = version.split_once('-').map_or("", |(_, pre)| pre);
    assert_eq!(client_prefix(), prefix(numbers[0], numbers[1], numbers[2], pre));
}
