use bitwire_desktop::notify::Permission;
use bitwire_desktop::notify::macos::permission_of;
use mac_usernotifications::AuthorizationStatus;

#[test]
fn a_person_who_was_not_asked_is_unknown_and_one_who_said_no_is_denied() {
    assert_eq!(
        permission_of(AuthorizationStatus::NotDetermined),
        Permission::Unknown
    );
    assert_eq!(permission_of(AuthorizationStatus::Denied), Permission::Denied);
}

#[test]
fn every_kind_of_yes_is_granted() {
    for status in [
        AuthorizationStatus::Authorized,
        AuthorizationStatus::Provisional,
        AuthorizationStatus::Ephemeral,
    ] {
        assert_eq!(permission_of(status), Permission::Granted);
    }
}
