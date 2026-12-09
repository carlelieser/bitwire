/// Error codes (ARCHITECTURE §9.3): JSON-RPC's reserved codes plus
/// Bitwire's stable ones; `data.kind` repeats [`ErrorKind::name`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    ParseError,
    InvalidRequest,
    MethodNotFound,
    InvalidParams,
    Internal,
    Unauthorized,
    Forbidden,
    VersionUnsupported,
    NotFound,
    InvalidState,
    Duplicate,
    InvalidInput,
    UnsupportedLocator,
    Storage,
    Plugin,
    CapabilityDenied,
    Busy,
}

impl ErrorKind {
    pub const ALL: [Self; 17] = [
        Self::ParseError,
        Self::InvalidRequest,
        Self::MethodNotFound,
        Self::InvalidParams,
        Self::Internal,
        Self::Unauthorized,
        Self::Forbidden,
        Self::VersionUnsupported,
        Self::NotFound,
        Self::InvalidState,
        Self::Duplicate,
        Self::InvalidInput,
        Self::UnsupportedLocator,
        Self::Storage,
        Self::Plugin,
        Self::CapabilityDenied,
        Self::Busy,
    ];

    pub fn code(self) -> i64 {
        self.code_and_name().0
    }

    pub fn name(self) -> &'static str {
        self.code_and_name().1
    }

    pub fn from_code(code: i64) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.code() == code)
    }

    fn code_and_name(self) -> (i64, &'static str) {
        match self {
            Self::ParseError => (-32700, "parse_error"),
            Self::InvalidRequest => (-32600, "invalid_request"),
            Self::MethodNotFound => (-32601, "method_not_found"),
            Self::InvalidParams => (-32602, "invalid_params"),
            Self::Internal => (-32603, "internal"),
            Self::Unauthorized => (1001, "unauthorized"),
            Self::Forbidden => (1002, "forbidden"),
            Self::VersionUnsupported => (1003, "version_unsupported"),
            Self::NotFound => (1101, "not_found"),
            Self::InvalidState => (1102, "invalid_state"),
            Self::Duplicate => (1103, "duplicate"),
            Self::InvalidInput => (1104, "invalid_input"),
            Self::UnsupportedLocator => (1201, "unsupported_locator"),
            Self::Storage => (1301, "storage"),
            Self::Plugin => (1401, "plugin"),
            Self::CapabilityDenied => (1402, "capability_denied"),
            Self::Busy => (1501, "busy"),
        }
    }
}
