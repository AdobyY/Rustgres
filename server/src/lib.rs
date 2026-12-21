pub mod config;
pub mod error;
pub mod http;
pub mod pg;
pub mod sql;
pub mod store;

use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<config::Config>,
    pub store: Arc<store::Store>,
    pub sessions: Arc<pg::registry::Registry>,
    pub auth: Arc<http::auth::Auth>,
}

impl AppState {
    /// Must be called inside a Tokio runtime.
    pub fn new(config: config::Config, store: store::Store) -> AppState {
        AppState {
            auth: Arc::new(http::auth::Auth::new(&config)),
            sessions: Arc::new(pg::registry::Registry::new(Default::default())),
            config: Arc::new(config),
            store: Arc::new(store),
        }
    }
}
