//! The Lecturo Cloud relay: device-id authentication, a daily quota, and a
//! pass-through to the one configured upstream model.

pub mod app;
pub mod config;
pub mod error;
pub mod quota;
pub mod quota_store;
pub mod stream;
pub mod upstream;

pub use app::{build_app, AppState};
pub use config::RelayConfig;

use std::io;

use tokio::net::TcpListener;

/// Bind and serve the relay until the process is stopped.
pub async fn serve(config: RelayConfig) -> io::Result<()> {
    let port = config.port;
    let model = config.model.clone();
    let state = AppState::new(config);
    let app = build_app(state);
    let listener = TcpListener::bind(("0.0.0.0", port)).await?;
    println!("Lecturo relay on :{port} — one model, {model}");
    axum::serve(listener, app).await
}
