use bw_integrate::login_item::{
    ALREADY_REGISTERED, JOB_NOT_FOUND, LoginItemError, LoginItemPort, LoginItemState, MainAppService,
    Operation, ServiceError, ServiceStatus,
};

use crate::support::FakeService;

fn error(code: isize) -> ServiceError {
    ServiceError {
        code,
        reason: format!("error {code}"),
    }
}

#[test]
fn the_services_status_is_the_items_state() {
    let state_of = |raw| MainAppService::new(FakeService::new(ServiceStatus::from_raw(raw))).state();

    assert_eq!(state_of(0), Ok(LoginItemState::Off));
    assert_eq!(state_of(1), Ok(LoginItemState::On));
    assert_eq!(state_of(2), Ok(LoginItemState::RequiresApproval));
    assert_eq!(state_of(3), Err(LoginItemError::Unavailable));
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
    let service = FakeService::new(ServiceStatus::NotRegistered)
        .registering(Ok(ServiceStatus::RequiresApproval));

    let state = MainAppService::new(service.clone()).set(true);

    assert_eq!(state, Ok(LoginItemState::RequiresApproval));
    assert_eq!(service.calls(), ["register"]);
}

#[test]
fn an_item_already_registered_is_no_failure() {
    let service = FakeService::new(ServiceStatus::Enabled).registering(Err(error(ALREADY_REGISTERED)));

    assert_eq!(MainAppService::new(service).set(true), Ok(LoginItemState::On));
}

#[test]
fn turning_it_off_unregisters_and_one_not_registered_is_no_failure() {
    let service = FakeService::new(ServiceStatus::Enabled).unregistering_fails(error(JOB_NOT_FOUND));

    let state = MainAppService::new(service.clone()).set(false);

    assert_eq!(state, Ok(LoginItemState::Off));
    assert_eq!(service.calls(), ["unregister"]);
}

#[test]
fn a_program_outside_an_app_bundle_registers_nothing() {
    let service = FakeService::new(ServiceStatus::NotFound);

    assert_eq!(
        MainAppService::new(service.clone()).set(true),
        Err(LoginItemError::Unavailable)
    );
    assert!(service.calls().is_empty());
}

#[test]
fn a_refused_registration_names_the_operation_and_why() {
    let service = FakeService::new(ServiceStatus::NotRegistered).registering(Err(error(3)));

    assert_eq!(
        MainAppService::new(service).set(true),
        Err(LoginItemError::Failed {
            operation: Operation::Write,
            reason: "error 3".to_owned(),
        })
    );
}
