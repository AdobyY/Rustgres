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
}
