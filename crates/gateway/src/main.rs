mod registry;
mod routes;

use anyhow::Result;
use axum::Router;
use std::net::SocketAddr;
use std::sync::Arc;

use crate::registry::SegmentRegistry;
use crate::routes::{AppState, build_router};

const SEGMENTS_PATH: &str = "config/segments.json";
const PROFILE_PATH: &str = "sample_data/user_profile.json";

#[tokio::main]
async fn main() -> Result<()> {
    let registry = SegmentRegistry::from_path(SEGMENTS_PATH)?;
    let state = AppState::new(Arc::new(registry), PROFILE_PATH);

    let app: Router = build_router(state);
    let addr: SocketAddr = "0.0.0.0:3000".parse()?;
    let listener = tokio::net::TcpListener::bind(addr).await?;

    axum::serve(listener, app).await?;
    Ok(())
}
