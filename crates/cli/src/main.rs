use clap::{Parser, Subcommand};
use serde::Deserialize;
use serde_json::Value;

#[derive(Parser)]
#[command(name = "rcctl", about = "Client for the crucible control-plane daemon")]
struct Cli {
    #[arg(long, default_value = "http://localhost:7878", global = true)]
    server: String,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Apply a resource spec from a YAML or JSON file.
    Apply {
        #[arg(short, long)]
        file: String,
    },
    /// Fetch one resource, or list every resource of a kind.
    Get {
        kind: String,
        name: Option<String>,
    },
    /// Mark a resource for deletion; the daemon finalizes it asynchronously.
    Delete {
        kind: String,
        name: String,
    },
}

/// The on-disk manifest shape, deliberately close to a Kubernetes manifest
/// so it reads familiar to anyone who has written a CRD spec before.
#[derive(Deserialize)]
struct Manifest {
    kind: String,
    metadata: ManifestMeta,
    spec: Value,
}

#[derive(Deserialize)]
struct ManifestMeta {
    name: String,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let client = reqwest::Client::new();

    match cli.command {
        Command::Apply { file } => {
            let contents = std::fs::read_to_string(&file)?;
            let manifest: Manifest = if file.ends_with(".json") {
                serde_json::from_str(&contents)?
            } else {
                serde_yaml::from_str(&contents)?
            };

            let url = format!("{}/resources/{}/{}", cli.server, manifest.kind, manifest.metadata.name);
            let resp = client.put(&url).json(&serde_json::json!({ "spec": manifest.spec })).send().await?;
            print_response(resp).await?;
        }
        Command::Get { kind, name } => {
            let url = match &name {
                Some(name) => format!("{}/resources/{}/{}", cli.server, kind, name),
                None => format!("{}/resources/{}", cli.server, kind),
            };
            let resp = client.get(&url).send().await?;
            print_response(resp).await?;
        }
        Command::Delete { kind, name } => {
            let url = format!("{}/resources/{}/{}", cli.server, kind, name);
            let resp = client.delete(&url).send().await?;
            println!("{}", resp.status());
        }
    }

    Ok(())
}

async fn print_response(resp: reqwest::Response) -> anyhow::Result<()> {
    let status = resp.status();
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    println!("{}", serde_json::to_string_pretty(&body)?);
    if !status.is_success() {
        std::process::exit(1);
    }
    Ok(())
}
