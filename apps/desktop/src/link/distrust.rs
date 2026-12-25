//! What the window says when the link did not trust what it found
//! (A-167): a data folder or a file in it the engine's own walk refuses,
//! in the sentence the engine's start gives it; or another user's program
//! answering at the engine's endpoint, which was sent nothing (P-136).

use std::io;
use std::path::Path;

use bw_core::paths::Endpoint;
use bw_rpc_client::Distrust;

use super::Failure;

/// The failure `error` carries, or none when it is no distrust.
pub fn distrusted(error: &io::Error, data_dir: &Path) -> Option<Failure> {
    let distrust = Distrust::of(error)?;
    let cause = match distrust {
        Distrust::Folder { refusal, .. } => {
            refusal.data_folder_sentence(data_dir, distrust.marked().as_ref())?
        }
        Distrust::EngineNotYours { endpoint } => not_yours(endpoint),
    };
    Some(cause.into())
}

/// Whether `error` is a file the engine left that this shell refused, not
/// the folder: a leftover once no engine holds the folder's lock, which
/// the next engine's start replaces. The shell itself never removes one.
pub fn is_left_file(error: &io::Error) -> bool {
    matches!(Distrust::of(error), Some(Distrust::Folder { file: Some(_), .. }))
}

fn not_yours(endpoint: &Endpoint) -> String {
    let address = match endpoint {
        Endpoint::Socket(path) => path.display().to_string(),
        Endpoint::Pipe(name) => name.clone(),
    };
    format!(
        "Bitwire didn't connect to its engine because the program answering at {address} belongs to another user of this computer, so Bitwire sent it nothing. If another user is running Bitwire, ask them to quit it; otherwise, ask whoever manages this computer."
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use bw_core::exit::Refusal;
    use bw_core::paths;

    use super::*;
    use crate::link::Reason;

    const DATA: &str = "/home/me/.local/share/bitwire";

    #[test]
    fn another_users_program_at_the_endpoint_is_named_by_its_address() {
        let socket = PathBuf::from("/run/user/501/bitwire/rpc.sock");
        let error = io::Error::from(Distrust::EngineNotYours {
            endpoint: Endpoint::Socket(socket),
        });

        let failure = distrusted(&error, Path::new(DATA)).expect("a distrust");

        assert_eq!(
            failure.cause,
            "Bitwire didn't connect to its engine because the program answering at /run/user/501/bitwire/rpc.sock belongs to another user of this computer, so Bitwire sent it nothing. If another user is running Bitwire, ask them to quit it; otherwise, ask whoever manages this computer."
        );
        assert_eq!(failure.reason, Reason::Other);
    }

    #[test]
    fn a_data_folder_the_walk_refuses_is_said_as_the_engine_says_it() {
        let error = io::Error::from(Distrust::Folder {
            refusal: Refusal::DataFolderForeign,
            reason: "it belongs to another user of this computer".to_owned(),
            depth: None,
            file: None,
        });

        let failure = distrusted(&error, Path::new(DATA)).expect("a distrust");

        assert_eq!(
            failure.cause,
            "Bitwire can't use its data folder, /home/me/.local/share/bitwire, because it belongs to another user of this computer."
        );
    }

    /// T1336 condition 1 (#565): a client file the engine left that is
    /// refused while the engine runs is the Start failed screen's cause,
    /// with the screen's usual actions, so Restart engine is there.
    #[test]
    fn a_refused_client_file_is_said_with_the_usual_actions_restart_engine_among_them() {
        let error = io::Error::from(Distrust::Folder {
            refusal: Refusal::DataFolderNotPrivate,
            reason: "its rpc.token is refused: it is not a regular file".to_owned(),
            depth: None,
            file: Some(paths::TOKEN.to_owned()),
        });

        let failure = distrusted(&error, Path::new(DATA)).expect("a distrust");

        assert_eq!(
            failure.cause,
            "Bitwire didn't start because it couldn't make its data folder, /home/me/.local/share/bitwire, private to your account: its rpc.token is refused: it is not a regular file."
        );
        assert_eq!(failure.reason, Reason::Other);
    }

    #[test]
    fn any_other_error_is_no_distrust() {
        let error = io::Error::from(io::ErrorKind::PermissionDenied);

        assert_eq!(distrusted(&error, Path::new(DATA)), None);
    }
}
