use async_trait::async_trait;
use aws_sdk_s3::error::SdkError;
use aws_sdk_s3::operation::head_bucket::HeadBucketError;
use aws_sdk_s3::Client;
use crucible_core::{ConditionType, ResourceStatus};
use serde::Deserialize;

use crate::Reconciler;

#[derive(Debug, Deserialize)]
struct S3BucketSpec {
    /// Defaults to the resource name when omitted, same as the bucket
    /// usually being named after the thing that owns it.
    bucket_name: Option<String>,
    #[serde(default)]
    region: Option<String>,
}

pub struct S3BucketProvider {
    client: Client,
}

impl S3BucketProvider {
    pub async fn new() -> Self {
        let config = aws_config::load_defaults(aws_config::BehaviorVersion::latest()).await;
        Self { client: Client::new(&config) }
    }
}

#[async_trait]
impl Reconciler for S3BucketProvider {
    async fn reconcile(&self, name: &str, spec: &serde_json::Value) -> anyhow::Result<ResourceStatus> {
        let spec: S3BucketSpec = serde_json::from_value(spec.clone())?;
        let bucket = spec.bucket_name.unwrap_or_else(|| name.to_string());

        let mut status = ResourceStatus::default();

        match self.client.head_bucket().bucket(&bucket).send().await {
            Ok(_) => {
                status.set_condition(ConditionType::Ready, true, "BucketExists", "Bucket already converged");
            }
            Err(SdkError::ServiceError(e)) if matches!(e.err(), HeadBucketError::NotFound(_)) => {
                let mut create = self.client.create_bucket().bucket(&bucket);
                if let Some(region) = spec.region.filter(|r| r != "us-east-1") {
                    let constraint = aws_sdk_s3::types::BucketLocationConstraint::from(region.as_str());
                    create = create.create_bucket_configuration(
                        aws_sdk_s3::types::CreateBucketConfiguration::builder()
                            .location_constraint(constraint)
                            .build(),
                    );
                }
                create.send().await.map_err(|e| anyhow::anyhow!("creating bucket {bucket}: {e}"))?;
                status.set_condition(ConditionType::Ready, true, "BucketCreated", "Bucket created");
            }
            Err(e) => {
                status.set_condition(ConditionType::Failed, true, "HeadBucketFailed", &e.to_string());
                return Ok(status);
            }
        }

        Ok(status)
    }

    async fn finalize(&self, name: &str, spec: &serde_json::Value) -> anyhow::Result<()> {
        let spec: S3BucketSpec = serde_json::from_value(spec.clone())?;
        let bucket = spec.bucket_name.unwrap_or_else(|| name.to_string());

        match self.client.delete_bucket().bucket(&bucket).send().await {
            Ok(_) => Ok(()),
            Err(SdkError::ServiceError(e)) if e.raw().status().as_u16() == 404 => Ok(()),
            Err(e) => Err(anyhow::anyhow!("deleting bucket {bucket}: {e}")),
        }
    }
}
