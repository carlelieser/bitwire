//! Whether a pipe's client runs as the engine's user, decided from what
//! the system said of the client's process. Pure, so it is tested on
//! every system.

use std::io;

use bw_private::UserSid;

/// Whether a client whose process runs as `client` is `owner`'s. A client
/// whose process or token the engine may not open is another user's.
pub(super) fn is_owners(client: io::Result<UserSid>, owner: &UserSid) -> io::Result<bool> {
    match client {
        Ok(user) => Ok(user == *owner),
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => Ok(false),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sid(text: &str) -> UserSid {
        UserSid::parse(text).expect("a SID")
    }

    const OWNER: &str = "S-1-5-21-1004336348-1177238915-682003330-1001";

    #[test]
    fn a_client_of_the_owner_is_served() {
        assert!(is_owners(Ok(sid(OWNER)), &sid(OWNER)).expect("decided"));
    }

    #[test]
    fn a_client_of_another_user_is_dropped() {
        let other = sid("S-1-5-21-1004336348-1177238915-682003330-1002");

        assert!(!is_owners(Ok(other), &sid(OWNER)).expect("decided"));
    }

    #[test]
    fn a_client_whose_process_is_closed_to_the_engine_is_dropped() {
        let closed = Err(io::Error::from(io::ErrorKind::PermissionDenied));

        assert!(!is_owners(closed, &sid(OWNER)).expect("decided"));
    }

    #[test]
    fn a_client_whose_process_cannot_be_read_is_an_error() {
        let gone = Err(io::Error::from(io::ErrorKind::NotFound));

        let decided = is_owners(gone, &sid(OWNER)).map_err(|error| error.kind());

        assert_eq!(decided, Err(io::ErrorKind::NotFound));
    }
}
