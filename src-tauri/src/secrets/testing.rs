use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use super::SecretError;
use super::entries::Entries;

/// [`Entries`] in memory, counting reads and able to refuse them (a user denying access) or writes.
#[derive(Default)]
pub struct MemoryEntries {
    accounts: Mutex<BTreeMap<String, String>>,
    reads: Mutex<HashMap<String, usize>>,
    refuse_reads: AtomicBool,
    refuse_writes: AtomicBool,
}

impl MemoryEntries {
    /// The accounts that exist, in order.
    pub fn accounts(&self) -> Vec<String> {
        self.accounts.lock().unwrap().keys().cloned().collect()
    }

    /// How many times `account` was read.
    pub fn reads_of(&self, account: &str) -> usize {
        self.reads
            .lock()
            .unwrap()
            .get(account)
            .copied()
            .unwrap_or(0)
    }

    /// How many reads there were, of any account.
    pub fn reads(&self) -> usize {
        self.reads.lock().unwrap().values().sum()
    }

    pub fn refuse_reads(&self, refuse: bool) {
        self.refuse_reads.store(refuse, Ordering::SeqCst);
    }

    pub fn refuse_writes(&self, refuse: bool) {
        self.refuse_writes.store(refuse, Ordering::SeqCst);
    }
}

impl Entries for MemoryEntries {
    fn read(&self, account: &str) -> Result<Option<String>, SecretError> {
        if self.refuse_reads.load(Ordering::SeqCst) {
            return Err(SecretError::Unavailable);
        }
        *self
            .reads
            .lock()
            .unwrap()
            .entry(account.to_owned())
            .or_default() += 1;
        Ok(self.accounts.lock().unwrap().get(account).cloned())
    }

    fn write(&self, account: &str, value: &str) -> Result<(), SecretError> {
        if self.refuse_writes.load(Ordering::SeqCst) {
            return Err(SecretError::Backend {
                operation: "store".into(),
            });
        }
        self.accounts
            .lock()
            .unwrap()
            .insert(account.to_owned(), value.to_owned());
        Ok(())
    }

    fn remove(&self, account: &str) -> Result<(), SecretError> {
        self.accounts.lock().unwrap().remove(account);
        Ok(())
    }
}

/// Lets a test keep the entries while a store borrows them.
impl Entries for &MemoryEntries {
    fn read(&self, account: &str) -> Result<Option<String>, SecretError> {
        (*self).read(account)
    }

    fn write(&self, account: &str, value: &str) -> Result<(), SecretError> {
        (*self).write(account, value)
    }

    fn remove(&self, account: &str) -> Result<(), SecretError> {
        (*self).remove(account)
    }
}
