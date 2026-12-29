//! Which assets are open right now, so [`crate::prune`] never removes one.
//!
//! A list made beforehand isn't enough: a song may be opened between making the list and
//! removing its files.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

type Counts = HashMap<(PathBuf, String), usize>;

static OPEN: Mutex<Option<Counts>> = Mutex::new(None);

fn counts() -> MutexGuard<'static, Option<Counts>> {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Keeps the files of one asset from being removed until it is dropped.
pub(crate) struct Reservation {
    key: (PathBuf, String),
}

impl Reservation {
    pub(crate) fn new(dir: &Path, id: &str) -> Self {
        let key = (dir.to_owned(), id.to_owned());
        *counts()
            .get_or_insert_default()
            .entry(key.clone())
            .or_default() += 1;
        Self { key }
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        let mut all = counts();
        let Some(all) = all.as_mut() else { return };
        if let Some(n) = all.get_mut(&self.key) {
            *n -= 1;
            if *n == 0 {
                all.remove(&self.key);
            }
        }
    }
}

/// Runs `remove` unless the asset is open. It can't be opened until `remove` is done.
pub(crate) fn unless_open<T>(dir: &Path, id: &str, remove: impl FnOnce() -> T) -> Option<T> {
    let all = counts();
    let open = all
        .as_ref()
        .is_some_and(|a| a.contains_key(&(dir.to_owned(), id.to_owned())));
    (!open).then(remove)
}
