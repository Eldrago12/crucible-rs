mod s3_bucket;

use std::collections::HashMap;

use async_trait::async_trait;
use crucible_core::{ResourceKind, ResourceStatus};

pub use s3_bucket::S3BucketProvider;

/// What a provider does to converge one resource kind toward its desired
/// spec. Every kind's controller logic lives behind this trait so the
/// reconcile loop never needs to know what cloud API is on the other end.
#[async_trait]
pub trait Reconciler: Send + Sync {
    /// Converge the real resource to match `spec`, returning the status to
    /// persist. Must be idempotent: called again with the same spec and an
    /// already-converged resource, it should be a no-op that still reports Ready.
    async fn reconcile(&self, name: &str, spec: &serde_json::Value) -> anyhow::Result<ResourceStatus>;

    /// Tear down the real resource. Called once before a delete is allowed
    /// to complete; must tolerate being called on a resource that was never
    /// fully reconciled (e.g. it failed before anything was created).
    async fn finalize(&self, name: &str, spec: &serde_json::Value) -> anyhow::Result<()>;
}

/// Looks up the right `Reconciler` for a resource's kind.
#[derive(Default)]
pub struct Registry {
    providers: HashMap<&'static str, Box<dyn Reconciler>>,
}

impl Registry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(mut self, kind: ResourceKind, provider: Box<dyn Reconciler>) -> Self {
        self.providers.insert(kind.as_str(), provider);
        self
    }

    pub fn get(&self, kind: ResourceKind) -> Option<&dyn Reconciler> {
        self.providers.get(kind.as_str()).map(|p| p.as_ref())
    }
}
