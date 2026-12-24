//! Writing the engine's warnings as the host's own lines.

use tokio::sync::broadcast::{Receiver, error::RecvError};

/// Passes each warning to `write` until the engine ends. A reader that
/// fell behind by `n` lines gets one line saying so.
pub async fn write_warnings(mut warnings: Receiver<String>, mut write: impl FnMut(String)) {
    loop {
        match warnings.recv().await {
            Ok(warning) => write(warning),
            Err(RecvError::Lagged(lost)) => write(format!("{lost} engine warnings were lost")),
            Err(RecvError::Closed) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use tokio::sync::broadcast;

    use super::write_warnings;

    async fn written_after(sent: usize, kept: usize) -> Vec<String> {
        let (sender, receiver) = broadcast::channel(kept);
        for number in 0..sent {
            sender.send(format!("line {number}")).expect("a receiver");
        }
        drop(sender);
        let mut lines = Vec::new();
        write_warnings(receiver, |line| lines.push(line)).await;
        lines
    }

    #[tokio::test]
    async fn lines_that_fit_are_written_as_they_are() {
        let lines = written_after(2, 4).await;

        assert_eq!(lines, ["line 0", "line 1"]);
    }

    #[tokio::test]
    async fn lines_lost_before_the_first_read_are_written_as_one_line() {
        let lines = written_after(7, 4).await;

        assert_eq!(
            lines,
            [
                "3 engine warnings were lost",
                "line 3",
                "line 4",
                "line 5",
                "line 6"
            ]
        );
    }
}
