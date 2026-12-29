//! The memory every buffered editor result may use together, so a Fetch All over tens of millions of rows
//! pauses instead of growing the app until the system kills it (and takes unsaved edits with it).
//!
//! Each run charges what it buffers to one [`BufferCharge`]; the charge gives its bytes back to the shared
//! [`MemoryBudget`] when the last holder (the stored result, the run's sink) drops it, which is when those
//! rows are freed.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// The bytes of rows all buffered results may hold together. A row cap alone does not bound memory: 10,000
/// rows of wide text or blobs can weigh more than millions of narrow ones, and Fetch All lifts the cap. 1 GiB
/// leaves room for the rest of the app and the system on an ordinary machine while still holding millions
/// of typical rows.
pub const RESULT_MEMORY_BUDGET: u64 = 1 << 30;

/// The bytes buffered results use, against the limit they share.
#[derive(Debug)]
pub struct MemoryBudget {
    limit: u64,
    used: AtomicU64,
}

impl MemoryBudget {
    pub fn new(limit: u64) -> Self {
        Self {
            limit,
            used: AtomicU64::new(0),
        }
    }

    pub fn used(&self) -> u64 {
        self.used.load(Ordering::Acquire)
    }

    /// Takes `bytes` when they fit under the limit; false (taking nothing) when they do not.
    fn try_take(&self, bytes: u64) -> bool {
        let mut used = self.used.load(Ordering::Acquire);
        loop {
            let Some(next) = used.checked_add(bytes).filter(|next| *next <= self.limit) else {
                return false;
            };
            match self
                .used
                .compare_exchange_weak(used, next, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => return true,
                Err(current) => used = current,
            }
        }
    }

    /// Takes `bytes` even past the limit.
    fn force_take(&self, bytes: u64) {
        self.used.fetch_add(bytes, Ordering::AcqRel);
    }

    /// Gives back what [`Self::try_take`] or [`Self::force_take`] took, never more.
    fn give_back(&self, bytes: u64) {
        self.used.fetch_sub(bytes, Ordering::AcqRel);
    }
}

impl Default for MemoryBudget {
    fn default() -> Self {
        Self::new(RESULT_MEMORY_BUDGET)
    }
}

/// What one result has taken from the budget. Dropping the last handle gives it all back.
#[derive(Debug)]
pub struct BufferCharge {
    budget: Arc<MemoryBudget>,
    bytes: AtomicU64,
}

impl BufferCharge {
    pub fn new(budget: Arc<MemoryBudget>) -> Arc<Self> {
        Arc::new(Self {
            budget,
            bytes: AtomicU64::new(0),
        })
    }

    /// Charges `bytes` when the budget has room for them; false when it has not.
    pub fn try_add(&self, bytes: u64) -> bool {
        if !self.budget.try_take(bytes) {
            return false;
        }
        self.bytes.fetch_add(bytes, Ordering::AcqRel);
        true
    }

    /// Charges `bytes` whether or not they fit, for rows kept in any case (the first page).
    pub fn force_add(&self, bytes: u64) {
        self.budget.force_take(bytes);
        self.bytes.fetch_add(bytes, Ordering::AcqRel);
    }

    /// The bytes charged so far.
    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Acquire)
    }
}

impl Drop for BufferCharge {
    fn drop(&mut self) {
        self.budget.give_back(*self.bytes.get_mut());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_charge_fits_up_to_the_limit_and_no_further() {
        let budget = Arc::new(MemoryBudget::new(100));
        let charge = BufferCharge::new(Arc::clone(&budget));

        assert!(charge.try_add(60));
        assert!(charge.try_add(40));
        assert!(!charge.try_add(1));

        assert_eq!(charge.bytes(), 100);
        assert_eq!(budget.used(), 100);
    }

    #[test]
    fn two_charges_share_one_budget() {
        let budget = Arc::new(MemoryBudget::new(100));
        let first = BufferCharge::new(Arc::clone(&budget));
        let second = BufferCharge::new(Arc::clone(&budget));

        assert!(first.try_add(70));

        assert!(!second.try_add(40), "only 30 bytes are left");
        assert!(second.try_add(30));
    }

    #[test]
    fn dropping_a_charge_gives_its_bytes_back() {
        let budget = Arc::new(MemoryBudget::new(100));
        let first = BufferCharge::new(Arc::clone(&budget));
        assert!(first.try_add(100));
        let second = BufferCharge::new(Arc::clone(&budget));

        drop(first);

        assert_eq!(budget.used(), 0);
        assert!(second.try_add(100));
    }

    #[test]
    fn a_forced_charge_may_pass_the_limit_and_is_given_back_too() {
        let budget = Arc::new(MemoryBudget::new(10));
        let charge = BufferCharge::new(Arc::clone(&budget));

        charge.force_add(25);

        assert_eq!(budget.used(), 25);
        assert!(!charge.try_add(1));
        drop(charge);
        assert_eq!(budget.used(), 0);
    }
}
