use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tuning {
    pub sample_every: Duration,
    /// A connection under this share of the median speed, in percent, for
    /// `slow_for` hands its range to a new connection.
    pub slow_percent: u64,
    pub slow_for: Duration,
    /// How much, in percent, an added connection must raise the total
    /// speed to be kept.
    pub gain_percent: u64,
    /// The share of the file left, in permille, when the slowest range is raced.
    pub endgame_permille: u64,
    pub hash_chunk: u64,
    /// The most a request asks for once the job's responses give content
    /// digests: a whole number of segment-map blocks, all lost when its
    /// response drops before its check.
    pub checked_piece: u64,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            sample_every: Duration::from_secs(1),
            slow_percent: 25,
            slow_for: Duration::from_secs(10),
            gain_percent: 5,
            endgame_permille: 20,
            hash_chunk: 4 * 1024 * 1024,
            checked_piece: 256 * bw_core::segment::BLOCK_SIZE,
        }
    }
}

impl Tuning {
    pub(crate) fn invalid(&self) -> Option<String> {
        let block = bw_core::segment::BLOCK_SIZE;
        let is_whole_blocks = self.checked_piece > 0 && self.checked_piece.is_multiple_of(block);
        let problem = format!(
            "tuning checked_piece {} is not a whole number of {block}-byte blocks",
            self.checked_piece
        );
        (!is_whole_blocks).then_some(problem)
    }
}
