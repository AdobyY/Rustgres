pub mod config;
pub mod error;
pub mod http;

use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<config::Config>,
}
