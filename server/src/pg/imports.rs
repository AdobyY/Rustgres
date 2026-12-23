//! Open imports by id, undone when nobody goes on with them.

use super::import::Import;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
    time::Duration,
};

type Entries = Mutex<HashMap<String, Arc<Import>>>;

/// An import that has ended stays for a while too, so that its result can be asked for again.
pub struct Imports {
    entries: Arc<Entries>,
}

impl Imports {
    /// `idle` is how long an import may wait for its next request. Must be called inside a Tokio
    /// runtime.
    pub fn new(idle: Duration) -> Imports {
        let entries = Arc::new(Entries::default());
        tokio::spawn(clean_up(Arc::downgrade(&entries), idle));
        Imports { entries }
    }

    /// Keeps the import, and returns its new id.
    pub fn add(&self, import: Import) -> Result<String, getrandom::Error> {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes)?;
        let id = format!("i{:032x}", u128::from_be_bytes(bytes));
        import.touch();
        lock(&self.entries).insert(id.clone(), Arc::new(import));
        Ok(id)
    }

    pub fn get(&self, id: &str) -> Option<Arc<Import>> {
        let entries = lock(&self.entries);
        let import = entries.get(id)?;
        // The clean-up looks at this under the same lock, so it cannot come in between.
        import.touch();
        Some(import.clone())
    }

    pub fn remove(&self, id: &str) -> Option<Arc<Import>> {
        lock(&self.entries).remove(id)
    }
}

fn lock(entries: &Entries) -> MutexGuard<'_, HashMap<String, Arc<Import>>> {
    entries.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs until the owner is dropped.
async fn clean_up(entries: Weak<Entries>, idle: Duration) {
    let mut timer = tokio::time::interval((idle / 4).min(Duration::from_secs(15)));
    loop {
        timer.tick().await;
        let Some(entries) = entries.upgrade() else { return };
        // Dropping an import closes its connection, so Postgres undoes what it did.
        lock(&entries).retain(|_, import| import.idle() < idle);
    }
}
