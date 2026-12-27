use std::sync::{Mutex, MutexGuard};

/// Acquires a mutex lock, recovering the inner data if another thread previously panicked
/// while holding the lock, rather than aborting the entire browser process.
pub fn lock_or_recover<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
