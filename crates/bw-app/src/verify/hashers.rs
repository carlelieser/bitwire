//! Hashers from the verifiers, fed on the blocking pool so hashing never
//! holds up the async runtime (ARCHITECTURE §7.6).

use std::sync::Arc;

use bw_core::checksum::{Algorithm, Digest};
use bw_core::job::JobErrorKind;
use bw_core::ports::{AdapterFailure, Hasher, Retry, VerifyError, VerifyPort};
use bytes::Bytes;

use crate::actor::Halt;

/// A verifier that computes `algorithm` made no hasher for it.
#[derive(Debug)]
pub(crate) struct HasherFailure {
    pub algorithm: Algorithm,
    pub error: VerifyError,
}

impl HasherFailure {
    /// Fails the job: a checksum that cannot be computed is not skipped.
    pub fn halt(self) -> Halt {
        let message = format!("could not hash the file with {}: {}", self.algorithm, self.error);
        Halt::from(AdapterFailure::new(
            JobErrorKind::PluginFault,
            Retry::Fatal,
            message,
        ))
    }
}

/// One hasher per algorithm, fed the same bytes in order.
pub(crate) struct Hashers(Vec<(Algorithm, Box<dyn Hasher>)>);

impl Hashers {
    /// A hasher for each of `algorithms` some verifier computes; the others
    /// are left out. A verifier that lists an algorithm and then makes no
    /// hasher for it is a failure.
    pub async fn new(
        verifiers: &[Arc<dyn VerifyPort>],
        algorithms: Vec<Algorithm>,
    ) -> Result<Self, HasherFailure> {
        let mut hashers: Vec<(Algorithm, Box<dyn Hasher>)> = Vec::new();
        for algorithm in algorithms {
            let Some(verifier) = computing(verifiers, &algorithm) else {
                continue;
            };
            match verifier.hasher(&algorithm).await {
                Ok(hasher) => hashers.push((algorithm, hasher)),
                Err(error) => return Err(HasherFailure { algorithm, error }),
            }
        }
        Ok(Self(hashers))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn computes(&self, algorithm: &Algorithm) -> bool {
        self.0.iter().any(|(hashed, _)| hashed == algorithm)
    }

    /// Feeds `chunks`, in order, to every hasher on the blocking pool.
    pub async fn update(&mut self, chunks: Vec<Bytes>) {
        let mut hashers = std::mem::take(&mut self.0);
        let hashing = tokio::task::spawn_blocking(move || {
            for (_, hasher) in &mut hashers {
                for chunk in &chunks {
                    hasher.update(chunk);
                }
            }
            hashers
        });
        self.0 = hashing
            .await
            .unwrap_or_else(|error| std::panic::resume_unwind(error.into_panic()));
    }

    pub fn finish(self) -> Vec<(Algorithm, Digest)> {
        self.0
            .into_iter()
            .map(|(algorithm, hasher)| (algorithm, hasher.finish()))
            .collect()
    }
}

/// The first verifier that computes `algorithm`.
pub(crate) fn computing<'a>(
    verifiers: &'a [Arc<dyn VerifyPort>],
    algorithm: &Algorithm,
) -> Option<&'a Arc<dyn VerifyPort>> {
    verifiers
        .iter()
        .find(|verifier| verifier.algorithms().contains(algorithm))
}
