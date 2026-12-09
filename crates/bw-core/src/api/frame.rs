use std::fmt;

/// Largest message a frame may carry: 16 MiB.
pub const MAX_FRAME_LEN: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameError {
    pub len: usize,
}

impl fmt::Display for FrameError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "frame of {} bytes exceeds the {MAX_FRAME_LEN}-byte limit",
            self.len
        )
    }
}

impl std::error::Error for FrameError {}

/// The 4-byte header for a message of `len` bytes.
pub fn frame_header(len: usize) -> Result<[u8; 4], FrameError> {
    let fits = len <= MAX_FRAME_LEN;
    let len32 = u32::try_from(len)
        .ok()
        .filter(|_| fits)
        .ok_or(FrameError { len })?;
    Ok(len32.to_be_bytes())
}

/// The message length a header announces.
pub fn frame_len(header: [u8; 4]) -> Result<usize, FrameError> {
    let len = usize::try_from(u32::from_be_bytes(header)).unwrap_or(usize::MAX);
    if len > MAX_FRAME_LEN {
        return Err(FrameError { len });
    }
    Ok(len)
}
