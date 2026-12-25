//! The launch agent against a fake service. The numbers are the macOS SDK
//! header's own (SDK 27.3): `SMAppServiceStatus` counts from 0 in
//! `SMAppService.h`, and `SMErrors.h` counts its errors from
//! `kSMErrorInternalFailure = 2`, so `kSMErrorJobNotFound` is 6 and
//! `kSMErrorAlreadyRegistered` 12.

use bw_integrate::login_item::{
    LaunchAgent, LoginItemError, LoginItemPort, LoginItemState, Operation, Refreshed, ServiceError,
    ServiceStatus,
};

use crate::support::FakeService;

const JOB_NOT_FOUND: isize = 6;
const ALREADY_REGISTERED: isize = 12;

/// `SMAppServiceErrorDomain`, as the binding will pass it on.
const DOMAIN: &str = "SMAppServiceErrorDomain";

fn error(code: isize) -> ServiceError {
    ServiceError {
        domain: DOMAIN.to_owned(),
        code,
    }
}

#[test]
fn the_services_status_is_the_items_state() {
    let state_of = |raw| LaunchAgent::new(FakeService::new(ServiceStatus::from_raw(raw))).status();

    assert_eq!(state_of(0), Ok(LoginItemState::Off));
    assert_eq!(state_of(1), Ok(LoginItemState::On));
    assert_eq!(state_of(2), Ok(LoginItemState::NeedsApproval));
    assert_eq!(state_of(3), Ok(LoginItemState::Off));
    assert_eq!(
        state_of(9),
        Err(LoginItemError::Failed {
            operation: Operation::Read,
            reason: "unknown status 9".to_owned(),
        })
    );
}

#[test]
fn turning_it_on_registers_and_surfaces_a_needed_approval() {
    let service =
        FakeService::new(ServiceStatus::NotRegistered).registering(Ok(ServiceStatus::RequiresApproval));

    let state = LaunchAgent::new(service.clone()).set(true);

    assert_eq!(state, Ok(LoginItemState::NeedsApproval));
    assert_eq!(service.calls(), ["register"]);
}

#[test]
fn turning_it_on_while_it_needs_approval_registers_again() {
    let service = FakeService::new(ServiceStatus::RequiresApproval);

    let state = LaunchAgent::new(service.clone()).set(true);

    assert_eq!(state, Ok(LoginItemState::On));
    assert_eq!(service.calls(), ["register"]);
}

#[test]
fn an_item_already_registered_is_no_failure() {
    let service = FakeService::new(ServiceStatus::Enabled).registering(Err(error(ALREADY_REGISTERED)));

    assert_eq!(LaunchAgent::new(service).set(true), Ok(LoginItemState::On));
}

#[test]
fn turning_it_off_unregisters_and_one_not_registered_is_no_failure() {
    let service = FakeService::new(ServiceStatus::Enabled).unregistering_fails(error(JOB_NOT_FOUND));

    let state = LaunchAgent::new(service.clone()).set(false);

    assert_eq!(state, Ok(LoginItemState::Off));
    assert_eq!(service.calls(), ["unregister"]);
}

#[test]
fn a_service_not_found_reads_off_and_is_registered_when_turned_on() {
    let service = FakeService::new(ServiceStatus::NotFound);
    let agent = LaunchAgent::new(service.clone());

    assert_eq!(agent.status(), Ok(LoginItemState::Off));
    assert_eq!(agent.set(true), Ok(LoginItemState::On));
    assert_eq!(service.calls(), ["register"]);
}

#[test]
fn a_refused_registration_names_the_operation_and_why() {
    let refused = |code| {
        let service = FakeService::new(ServiceStatus::NotRegistered).registering(Err(error(code)));
        LaunchAgent::new(service).set(true)
    };

    for code in [3, JOB_NOT_FOUND] {
        assert_eq!(
            refused(code),
            Err(LoginItemError::Failed {
                operation: Operation::Write,
                reason: format!("{DOMAIN} {code}"),
            })
        );
    }
}

#[test]
fn a_refused_removal_names_the_operation_and_why() {
    let service = FakeService::new(ServiceStatus::Enabled).unregistering_fails(error(ALREADY_REGISTERED));

    assert_eq!(
        LaunchAgent::new(service).set(false),
        Err(LoginItemError::Failed {
            operation: Operation::Remove,
            reason: format!("{DOMAIN} 12"),
        })
    );
}

#[test]
fn login_items_open_through_the_service_and_a_start_rewrites_nothing() {
    let service = FakeService::new(ServiceStatus::RequiresApproval);
    let agent = LaunchAgent::new(service.clone());

    assert_eq!(agent.open_settings(), Ok(()));
    assert_eq!(agent.refresh(&|_| Ok(false)), Ok(Refreshed::Kept));
    assert_eq!(service.calls(), ["open_login_items"]);
}
