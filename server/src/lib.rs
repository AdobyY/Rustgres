pub mod config;
pub mod error;
pub mod http;
pub mod sql;

use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<config::Config>,
}
