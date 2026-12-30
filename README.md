# crucible-rs

A mini reconciliation control plane written in Rust — bring a declarative
resource spec, converge real AWS resources to match it, and keep converging
as drift happens. Runs entirely as a local binary; no hosting required.

Think "Crossplane/Terraform, in miniature, from first principles": you
`PUT` a resource spec, a reconcile loop periodically diffs desired vs.
actual state and calls the AWS SDK to converge it, and status conditions
(`Ready` / `Progressing` / `Failed`) tell you what happened — the same
shape as a Kubernetes operator, without Kubernetes.

## Architecture

- **`crucible-core`** — the `Resource` / `ResourceStatus` / `Condition`
  types shared by everything else.
- **`crucible-store`** — SQLite-backed desired-state store (spec + status
  per resource, keyed by kind + name).
- **`crucible-providers`** — the `Reconciler` trait or any resource kind
  implements, plus the first provider (`S3BucketProvider`).
- **`crucible-reconciler`** — the sweep loop: every `resync_interval`, it
  finalizes deleted resources and reconciles the rest, which is also how
  drift gets caught (delete the bucket by hand, it comes back).
- **`crucible-daemon`** (binary `rcd`) — an axum API server that owns the
  store and runs the reconcile loop in the same process.
- **`crucible-cli`** (binary `rcctl`) — a thin HTTP client with a
  Kubernetes-manifest-flavored `apply` command.

## Running it

```
cargo run --bin rcd
```

In another terminal, with AWS credentials in your environment:

```
cargo run --bin rcctl -- apply -f examples/bucket.yaml
cargo run --bin rcctl -- get S3Bucket my-crucible-demo-bucket
cargo run --bin rcctl -- delete S3Bucket my-crucible-demo-bucket
```

## Status

MVP: one provider (`S3Bucket`), no auth, no plugin loading — the goal so
far was a real working control loop end to end. See open issues/PRs for
what's next (more providers, drift-resync backoff, a status dashboard).

## License

MIT
