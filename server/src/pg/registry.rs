//! Open sessions by tab id, closed when their browser stops answering.

use super::{connect::ConnConfig, event::PgFail, session::Session};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// How long an unused result may hold its cursor.
    pub cursor_idle: Duration,
    /// How long a session lives after its browser was last heard from.
    pub session_idle: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            cursor_idle: Duration::from_secs(5 * 60),
            session_idle: Duration::from_secs(10 * 60),
        }
    }
}

struct Entry {
    config: ConnConfig,
    session: Arc<Session>,
    last_seen: Instant,
}

type Entries = Mutex<HashMap<String, Entry>>;

pub struct Registry {
    entries: Arc<Entries>,
}

impl Registry {
    /// Must be called inside a Tokio runtime.
    pub fn new(limits: Limits) -> Registry {
        let entries = Arc::new(Entries::default());
        tokio::spawn(clean_up(Arc::downgrade(&entries), limits));
        Registry { entries }
    }

    /// Returns the tab's session, opening one when it has none, lost it, or changed connection.
    pub async fn get_or_open(
        &self,
        tab: &str,
        config: &ConnConfig,
    ) -> Result<Arc<Session>, PgFail> {
        if let Some(session) = self.usable(tab, config) {
            return Ok(session);
        }
        let opened = Arc::new(Session::open(config).await?);
        // Another request may have opened one meanwhile. Keep the first.
        if let Some(session) = self.usable(tab, config) {
            return Ok(session);
        }
        let entry =
            Entry { config: config.clone(), session: opened.clone(), last_seen: Instant::now() };
        lock(&self.entries).insert(tab.to_owned(), entry);
        Ok(opened)
    }

    fn usable(&self, tab: &str, config: &ConnConfig) -> Option<Arc<Session>> {
        let mut entries = lock(&self.entries);
        let entry = entries.get_mut(tab)?;
        entry.last_seen = Instant::now();
        (entry.config == *config && !entry.session.is_lost()).then(|| entry.session.clone())
    }

    pub fn get(&self, tab: &str) -> Option<Arc<Session>> {
        let mut entries = lock(&self.entries);
        let entry = entries.get_mut(tab)?;
        entry.last_seen = Instant::now();
        Some(entry.session.clone())
    }

    pub fn ping(&self, tabs: &[String]) {
        let mut entries = lock(&self.entries);
        for tab in tabs {
            if let Some(entry) = entries.get_mut(tab) {
                entry.last_seen = Instant::now();
            }
        }
    }

    /// Ends the tab's session. Postgres rolls back any open transaction.
    pub async fn close(&self, tab: &str) {
        let entry = lock(&self.entries).remove(tab);
        if let Some(entry) = entry {
            let _ = entry.session.cancel().await;
        }
    }
}

fn lock(entries: &Entries) -> MutexGuard<'_, HashMap<String, Entry>> {
    entries.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs until the registry is dropped.
async fn clean_up(entries: Weak<Entries>, limits: Limits) {
    let shortest = limits.cursor_idle.min(limits.session_idle);
    let mut timer = tokio::time::interval((shortest / 4).min(Duration::from_secs(15)));
    loop {
        timer.tick().await;
        let Some(entries) = entries.upgrade() else { return };
        let sessions: Vec<Arc<Session>> = {
            let mut entries = lock(&entries);
            entries.retain(|_, entry| {
                entry.last_seen.elapsed() < limits.session_idle || entry.session.is_busy()
            });
            entries.values().map(|entry| entry.session.clone()).collect()
        };
        for session in sessions {
            session.close_idle_cursor(limits.cursor_idle).await;
        }
    }
}
