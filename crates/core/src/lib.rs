use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// The kind of resource a provider knows how to converge. New kinds are
/// added as providers are implemented; this stays a closed set rather than
/// a free-form string so an unknown kind fails fast at the API boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum ResourceKind {
    S3Bucket,
    DynamoTable,
    IamRole,
}

impl ResourceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ResourceKind::S3Bucket => "S3Bucket",
            ResourceKind::DynamoTable => "DynamoTable",
            ResourceKind::IamRole => "IamRole",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "S3Bucket" => Some(ResourceKind::S3Bucket),
            "DynamoTable" => Some(ResourceKind::DynamoTable),
            "IamRole" => Some(ResourceKind::IamRole),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConditionType {
    Ready,
    Progressing,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Condition {
    #[serde(rename = "type")]
    pub type_: ConditionType,
    pub status: bool,
    pub reason: String,
    pub message: String,
    pub last_transition: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ResourceStatus {
    #[serde(default)]
    pub conditions: Vec<Condition>,
    /// The generation of the spec this status was computed against. When
    /// this lags `metadata.generation` the resource still needs a reconcile.
    #[serde(default)]
    pub observed_generation: u64,
}

impl ResourceStatus {
    pub fn set_condition(&mut self, type_: ConditionType, status: bool, reason: &str, message: &str) {
        self.conditions.retain(|c| c.type_ != type_);
        self.conditions.push(Condition {
            type_,
            status,
            reason: reason.to_string(),
            message: message.to_string(),
            last_transition: Utc::now(),
        });
    }

    pub fn is_ready(&self) -> bool {
        self.conditions
            .iter()
            .any(|c| c.type_ == ConditionType::Ready && c.status)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceMeta {
    pub name: String,
    /// Bumped every time the spec changes; drives requeueing.
    pub generation: u64,
    /// Opaque version stamp returned to clients for optimistic concurrency.
    pub resource_version: String,
    pub created_at: DateTime<Utc>,
    /// Set when a delete is requested; the resource is only removed from
    /// the store once `finalize` has run and this is cleared by the caller.
    pub deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Resource {
    pub kind: ResourceKind,
    pub metadata: ResourceMeta,
    pub spec: serde_json::Value,
    #[serde(default)]
    pub status: ResourceStatus,
}

impl Resource {
    pub fn needs_reconcile(&self) -> bool {
        self.metadata.deleted_at.is_none() && self.status.observed_generation != self.metadata.generation
    }

    pub fn needs_finalize(&self) -> bool {
        self.metadata.deleted_at.is_some()
    }
}
