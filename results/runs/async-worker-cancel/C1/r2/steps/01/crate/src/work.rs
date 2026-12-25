//! Job definitions and the digest computation (provided; do not modify).

/// A unit of work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    /// Caller-assigned identifier.
    pub id: u64,
    /// Starting state for the digest.
    pub seed: u64,
    /// Number of rounds to run.
    pub rounds: u32,
}

/// The outcome of processing a batch of jobs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// `(job id, digest)` for every completed job.
    pub completed: Vec<(u64, u64)>,
    /// Ids of jobs that were not completed because of cancellation.
    pub cancelled: Vec<u64>,
}

/// Incremental digest state.
#[derive(Debug, Clone)]
pub struct DigestState {
    state: u64,
}

impl DigestState {
    /// Starts a digest from `seed`.
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed ^ 0x9E37_79B9_7F4A_7C15,
        }
    }

    /// Runs one round: a few microseconds of CPU work.
    pub fn round(&mut self) {
        let mut x = self.state;
        for _ in 0..2_000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x = x.wrapping_mul(0x2545_F491_4F6C_DD1D);
        }
        self.state = std::hint::black_box(x);
    }

    /// Returns the digest.
    pub fn finish(self) -> u64 {
        self.state
    }
}

/// Computes a job's digest synchronously. Useful for checking results.
pub fn digest(job: &Job) -> u64 {
    let mut state = DigestState::new(job.seed);
    for _ in 0..job.rounds {
        state.round();
    }
    state.finish()
}
