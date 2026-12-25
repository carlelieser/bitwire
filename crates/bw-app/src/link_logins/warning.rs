use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginWarning {
    LinkLoginsNotMoved { count: usize },
    CredentialsScrubOwed,
}

impl LoginWarning {
    pub fn code(&self) -> &'static str {
        match self {
            Self::LinkLoginsNotMoved { .. } => "link_logins_not_moved",
            Self::CredentialsScrubOwed => "credentials_scrub_owed",
        }
    }
}

impl fmt::Display for LoginWarning {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code = self.code();
        match self {
            Self::LinkLoginsNotMoved { count } => write!(
                formatter,
                "{code} {{ count: {count} }}: the credential store did not take the login {count} \
                 stored links hold; each stays where it was, moves at its job's next attempt, and \
                 is tried again at the next start"
            ),
            Self::CredentialsScrubOwed => write!(
                formatter,
                "{code}: the store's files may still hold the old copy of a moved login; \
                 overwriting them is tried again at each checkpoint, at exit, and at the next start"
            ),
        }
    }
}
