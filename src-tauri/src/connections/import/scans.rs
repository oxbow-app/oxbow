use std::sync::{Mutex, PoisonError};

use crate::connections::import::FoundConnection;

/// The connections the last scan found, secrets included, until the user imports some of them. Managed
/// Tauri state: the window gets the scan without the secrets and names the connections to import by key.
#[derive(Debug, Default)]
pub struct ImportScans {
    last: Mutex<Vec<FoundConnection>>,
}

impl ImportScans {
    pub fn replace(&self, found: Vec<FoundConnection>) {
        *self.lock() = found;
    }

    /// The connections of the last scan with one of `keys`, in the scan's order, and forgets the scan: its
    /// secrets are not kept longer than needed.
    pub fn take(&self, keys: &[String]) -> Vec<FoundConnection> {
        std::mem::take(&mut *self.lock())
            .into_iter()
            .filter(|found| keys.contains(&found.key))
            .collect()
    }

    /// The scan holds no invariant across a panic, so a poisoned lock is safe to take.
    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<FoundConnection>> {
        self.last.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
