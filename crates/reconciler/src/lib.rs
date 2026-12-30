use std::time::Duration;

use crucible_core::{ConditionType, ResourceKind};
use crucible_providers::Registry;
use crucible_store::Store;
use tracing::{error, info, warn};

/// Drives the control loop: every `resync_interval`, sweep every known
/// resource, finalize the ones marked for deletion, and reconcile the rest.
/// Running reconcile on already-converged resources (not just ones whose
/// generation changed) is what catches drift — someone deleting the bucket
/// by hand gets it recreated on the next sweep.
pub struct Loop {
    store: Store,
    registry: Registry,
    resync_interval: Duration,
}

impl Loop {
    pub fn new(store: Store, registry: Registry, resync_interval: Duration) -> Self {
        Self { store, registry, resync_interval }
    }

    pub async fn run(self) {
        let mut ticker = tokio::time::interval(self.resync_interval);
        loop {
            ticker.tick().await;
            if let Err(e) = self.sweep().await {
                error!(error = %e, "sweep failed");
            }
        }
    }

    async fn sweep(&self) -> anyhow::Result<()> {
        for resource in self.store.list_all()? {
            let kind = resource.kind;
            let name = resource.metadata.name.clone();

            let Some(provider) = self.registry.get(kind) else {
                warn!(kind = kind.as_str(), %name, "no provider registered for kind, skipping");
                continue;
            };

            if resource.needs_finalize() {
                match provider.finalize(&name, &resource.spec).await {
                    Ok(()) => {
                        self.store.remove(kind, &name)?;
                        info!(kind = kind.as_str(), %name, "finalized and removed");
                    }
                    Err(e) => warn!(kind = kind.as_str(), %name, error = %e, "finalize failed, will retry"),
                }
                continue;
            }

            match provider.reconcile(&name, &resource.spec).await {
                Ok(mut status) => {
                    status.observed_generation = resource.metadata.generation;
                    self.store.update_status(kind, &name, &status)?;
                    if status.is_ready() {
                        info!(kind = kind.as_str(), %name, "converged");
                    } else {
                        warn!(kind = kind.as_str(), %name, "reconcile did not reach Ready");
                    }
                }
                Err(e) => {
                    let mut status = resource.status.clone();
                    status.set_condition(ConditionType::Failed, true, "ReconcileError", &e.to_string());
                    self.store.update_status(kind, &name, &status)?;
                    error!(kind = kind.as_str(), %name, error = %e, "reconcile failed, will retry next sweep");
                }
            }
        }
        Ok(())
    }
}

pub fn default_registry_kinds() -> Vec<ResourceKind> {
    vec![ResourceKind::S3Bucket]
}
