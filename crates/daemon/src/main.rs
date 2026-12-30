mod routes;

use std::sync::Arc;
use std::time::Duration;

use clap::Parser;
use crucible_providers::{Registry, S3BucketProvider};
use crucible_reconciler::Loop as ReconcileLoop;
use crucible_store::Store;

/// rcd: the crucible control-plane daemon. Serves the resource API and
/// runs the reconcile loop in the same process — this is meant to run on
/// your laptop, not behind a load balancer.
#[derive(Parser)]
struct Args {
    #[arg(long, default_value = "crucible.db")]
    db_path: String,

    #[arg(long, default_value_t = 7878)]
    port: u16,

    #[arg(long, default_value_t = 10)]
    resync_seconds: u64,
}

pub struct AppState {
    pub store: Store,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();
    let args = Args::parse();

    let store = Store::open(&args.db_path)?;

    let registry = Registry::new().register(
        crucible_core::ResourceKind::S3Bucket,
        Box::new(S3BucketProvider::new().await),
    );

    let reconcile_loop = ReconcileLoop::new(store.clone(), registry, Duration::from_secs(args.resync_seconds));
    tokio::spawn(reconcile_loop.run());

    let state = Arc::new(AppState { store });
    let app = routes::router(state);

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", args.port)).await?;
    tracing::info!(port = args.port, "crucible daemon listening");
    axum::serve(listener, app).await?;

    Ok(())
}
