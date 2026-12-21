//! Open sessions by tab id, closed when their browser stops answering.

use super::{
    connect::ConnConfig,
    event::{FailKind, PgFail, Tx},
    session::Session,
};
use std::{
    collections::{HashMap, HashSet},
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

#[derive(Default)]
struct Tabs {
    entries: HashMap<String, Entry>,
    /// Tabs whose open transaction was rolled back because their browser went quiet.
    timed_out: HashSet<String>,
}

type Entries = Mutex<Tabs>;

/// What a tab's next statement should use.
enum Next {
    Session(Arc<Session>),
    /// Open a session. `reopened` is true when the tab lost an earlier one.
    Open {
        reopened: bool,
    },
}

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
    ///
    /// Fails once when an open transaction was lost, so that its loss cannot go unnoticed.
    pub async fn get_or_open(
        &self,
        tab: &str,
        config: &ConnConfig,
    ) -> Result<Arc<Session>, PgFail> {
        let reopened = match self.next(tab, config)? {
            Next::Session(session) => return Ok(session),
            Next::Open { reopened } => reopened,
        };
        let opened = Arc::new(Session::open(config).await?);
        opened.set_reopened(reopened);
        // Another request may have opened one meanwhile. Keep the first.
        if let Next::Session(session) = self.next(tab, config)? {
            return Ok(session);
        }
        let entry =
            Entry { config: config.clone(), session: opened.clone(), last_seen: Instant::now() };
        lock(&self.entries).entries.insert(tab.to_owned(), entry);
        Ok(opened)
    }

    fn next(&self, tab: &str, config: &ConnConfig) -> Result<Next, PgFail> {
        let mut tabs = lock(&self.entries);
        if tabs.timed_out.remove(tab) {
            let message = "This tab was out of contact for too long, so its connection was closed.";
            return Err(PgFail::new(FailKind::Connection, message));
        }
        let Some(entry) = tabs.entries.get_mut(tab) else {
            return Ok(Next::Open { reopened: false });
        };
        entry.last_seen = Instant::now();
        if entry.config != *config {
            return Ok(Next::Open { reopened: false });
        }
        if !entry.session.is_lost() {
            return Ok(Next::Session(entry.session.clone()));
        }
        let lost_transaction = entry.session.lost_transaction();
        tabs.entries.remove(tab);
        match lost_transaction {
            Some(reason) => Err(reason),
            None => Ok(Next::Open { reopened: true }),
        }
    }

    pub fn get(&self, tab: &str) -> Option<Arc<Session>> {
        let mut tabs = lock(&self.entries);
        let entry = tabs.entries.get_mut(tab)?;
        entry.last_seen = Instant::now();
        Some(entry.session.clone())
    }

    pub fn ping(&self, tabs: &[String]) {
        let mut open = lock(&self.entries);
        for tab in tabs {
            if let Some(entry) = open.entries.get_mut(tab) {
                entry.last_seen = Instant::now();
            }
        }
    }

    /// Ends the tab's session. Postgres rolls back any open transaction.
    pub async fn close(&self, tab: &str) {
        let entry = {
            let mut tabs = lock(&self.entries);
            tabs.timed_out.remove(tab);
            tabs.entries.remove(tab)
        };
        if let Some(entry) = entry {
            let _ = entry.session.cancel().await;
        }
    }
}

fn lock(entries: &Entries) -> MutexGuard<'_, Tabs> {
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
            let mut tabs = lock(&entries);
            let Tabs { entries, timed_out } = &mut *tabs;
            entries.retain(|tab, entry| {
                let keep =
                    entry.last_seen.elapsed() < limits.session_idle || entry.session.is_busy();
                if !keep && entry.session.tx() != Tx::Auto {
                    timed_out.insert(tab.clone());
                }
                keep
            });
            entries.values().map(|entry| entry.session.clone()).collect()
        };
        for session in sessions {
            session.close_idle_cursor(limits.cursor_idle).await;
        }
    }
}
