use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::drivers::Session;

/// The jobs running on a connection of their own (backups, restores, data searches), by the id their window
/// chose, so Stop can reach them.
#[derive(Default)]
pub struct RunningJobs {
    jobs: Mutex<HashMap<String, Arc<JobState>>>,
}

#[derive(Default)]
struct JobState {
    cancelled: AtomicBool,
    /// The connection the job runs on, once it has one: cancelling it stops the statement running.
    session: Mutex<Option<Arc<dyn Session>>>,
}

/// Holds a job's place in [`RunningJobs`]; dropping it, when the job ends, removes it.
pub struct RunningJob<'a> {
    jobs: &'a RunningJobs,
    id: String,
    state: Arc<JobState>,
}

impl RunningJobs {
    pub fn start(&self, id: &str) -> RunningJob<'_> {
        let state = Arc::new(JobState::default());
        self.lock().insert(id.to_owned(), Arc::clone(&state));
        RunningJob {
            jobs: self,
            id: id.to_owned(),
            state,
        }
    }

    /// Asks the job `id` to stop and returns its connection, for the caller to cancel the statement
    /// running on it. `None` when no such job runs or it has not connected yet (it stops before its first
    /// statement then).
    pub fn stop(&self, id: &str) -> Option<Arc<dyn Session>> {
        let state = self.lock().get(id).cloned()?;
        state.cancelled.store(true, Ordering::SeqCst);
        state
            .session
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// A panic while holding the lock leaves only a map of flags behind, still usable.
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Arc<JobState>>> {
        self.jobs.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl RunningJob<'_> {
    /// The flag the job checks; set by [`RunningJobs::stop`].
    pub fn cancelled(&self) -> &AtomicBool {
        &self.state.cancelled
    }

    /// Says which connection the job runs its statements on.
    pub fn attach(&self, session: Arc<dyn Session>) {
        *self
            .state
            .session
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(session);
    }
}

impl Drop for RunningJob<'_> {
    fn drop(&mut self) {
        let mut jobs = self.jobs.lock();
        if jobs
            .get(&self.id)
            .is_some_and(|state| Arc::ptr_eq(state, &self.state))
        {
            jobs.remove(&self.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drivers::fake::FakeSession;

    #[test]
    fn stopping_a_job_sets_its_flag_and_hands_back_its_connection() {
        let jobs = RunningJobs::default();
        let job = jobs.start("job-1");
        assert!(jobs.stop("job-1").is_none());
        assert!(job.cancelled().load(Ordering::SeqCst));

        job.attach(Arc::new(FakeSession::with_rows(0, 1)));

        assert!(jobs.stop("job-1").is_some());
    }

    #[test]
    fn a_finished_job_cannot_be_stopped() {
        let jobs = RunningJobs::default();
        drop(jobs.start("job-1"));

        assert!(jobs.stop("job-1").is_none());
    }
}
