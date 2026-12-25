//! A report's channel (A-125): `beta` for a version with a pre-release
//! part, `stable` for a plain one, as the update feeds publish them.

use bw_crash::Channel;

#[test]
fn a_pre_release_is_beta_and_a_plain_version_stable() {
    assert_eq!(Channel::of("1.2.0-beta.1"), Channel::Beta);
    assert_eq!(Channel::of("1.2.0-dev"), Channel::Beta);
    assert_eq!(Channel::of("1.2.0"), Channel::Stable);
    assert_eq!(Channel::of("1.2.0+build.5"), Channel::Stable);
    assert_eq!(Channel::of("1.2.0+build-5"), Channel::Stable);
    assert_eq!(Channel::of("1.2.0-beta.1+b-2"), Channel::Beta);
}
