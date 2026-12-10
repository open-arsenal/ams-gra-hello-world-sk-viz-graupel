# Contributing to Graupel

## Prerequisites

Install the following tools for container and version-control operations:

- [Podman](https://podman.io/getting-started/installation) (or Docker)
- [podman-compose](https://github.com/containers/podman-compose) (`pip install podman-compose`)
- Git
- GNU Make

For default native host execution (`CONTAINER=0`), also install:

- Rust toolchain matching [`rust-toolchain.toml`](rust-toolchain.toml) (with `rustfmt` and `clippy`)
- Python 3 (used by `make check-fast` and `scripts/verify_czml.py`, with `websockets` installed for end-to-end Cesium Language (CZML) verification)
- `cargo-audit` and `cargo-deny` (used by `make audit`)
- `cargo-about` (used by `make licenses` to generate `THIRD_PARTY_LICENSES.html`)

For containerized execution (`CONTAINER=1`) and continuous integration, `make build-builder-image` builds `graupel-dev:latest` from [`Containerfile`](Containerfile). That image includes the pinned AlmaLinux base image, the Rust toolchain from [`rust-toolchain.toml`](rust-toolchain.toml) (`rustfmt` and `clippy`), `cargo-audit`, `cargo-deny`, and `cargo-about`.

## Building and testing locally

Graupel uses the Unified Makefile Contract (`CONTAINER ?= 0`). By default, Make targets run directly on the host. If you set `CONTAINER=1`, Make runs commands inside the `graupel-dev:latest` Podman container with the repository mounted at `/workspace`.

Target prerequisites resolve the Sleet workspace dependency automatically. If `sleet/sleet-client` or `sleet/tests` is absent, `ensure-sleet` copies `sleet` crates and test fixtures from `/build/sleet` (inside the builder container) or clones `SLEET_REPO` at `SLEET_VERSION` into `sleet/`. Container builds (`podman build -f Containerfile .`) fetch `SLEET_REPO` at `SLEET_REF` directly inside `Containerfile`.

```bash
# Run the full verification gate (check, test, and audit) before opening a Merge Request (MR)
make gate

# Run the fast verification gate (check-fast and test-fast) during iteration
make gate-fast

# Compile the workspace in debug mode (cargo build --locked --workspace)
make build

# Check formatting and lints (cargo fmt --all -- --check and cargo clippy -D warnings)
make check-fast

# Check formatting, lints, and rustdoc generation
make check

# Run library and binary tests only (skips integration and doc tests)
make test-fast

# Build the workspace and run the full test suite (unit, binary, integration, and doc tests)
make test

# Format all workspace Rust code
make fmt

# Verify root governance files and run cargo-audit and cargo-deny checks
make audit

# Generate THIRD_PARTY_LICENSES.html with cargo-about
make licenses

# Build workspace rustdoc HTML into docs/html
make doc

# Remove build outputs, generated documentation, license reports, and SBOM files
make clean
```

| Target | Command / behavior |
|---|---|
| `make gate` | Runs `check`, `test`, and `audit`. Run this target before opening an MR. |
| `make gate-fast` | Runs `check-fast` and `test-fast` for fast local feedback. |
| `make build` | Runs `ensure-sleet` and compiles the workspace (`cargo build --locked --workspace`). |
| `make check-fast` | Runs `ensure-sleet`, `cargo fmt --all -- --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings`, and `python3 -m py_compile scripts/verify_czml.py`. |
| `make check` | Runs `check-fast` and `cargo doc --locked --workspace --no-deps --document-private-items`. |
| `make test-fast` | Runs `ensure-sleet` and executes library and binary unit tests (`cargo test --locked --workspace --lib --bins`). |
| `make test` | Runs `ensure-sleet`, compiles the workspace, and executes all unit, binary, integration, and documentation tests (`cargo test --locked --workspace`). |
| `make fmt` | Runs `ensure-sleet` and formats the workspace (`cargo fmt --all`). |
| `make audit` | Verifies that `LICENSE` (or `LICENSE.md`), `INTENT.md`, and `CONTRIBUTING.md` exist at the repository root, then runs `cargo audit` and `cargo deny check --config .cargo/deny.toml` when installed or when `CONTAINER=1`. |
| `make licenses` | Generates `THIRD_PARTY_LICENSES.html` (`cargo about generate --config .cargo/about.toml .cargo/about.hbs > THIRD_PARTY_LICENSES.html`) when `cargo-about` is installed or when `CONTAINER=1`. |
| `make doc` | Runs `ensure-sleet`, builds workspace rustdoc, and copies the generated HTML to `docs/html`. |
| `make clean` | Removes `target`, `dist`, `build`, `.cache`, `tmp`, `docs/html`, `scripts/__pycache__`, `THIRD_PARTY_LICENSES.html`, and `sbom-*.cdx.json`. |
| `make verify-czml-shape` | Runs `python3 scripts/verify_czml.py` to verify live CZML packet shape against running `localhost/supercell:latest` and `localhost/graupel:latest` containers. |
| `make verify-stale-delete` | Runs `python3 scripts/verify_czml.py --stale-delete` to verify live CZML packet shape and stale-entity delete packet emission after stopping Supercell. |

### Containerized execution and image builds

To run verification targets inside the development container or build container images locally:

```bash
# Build the builder and development container images (graupel-builder:latest and graupel-dev:latest)
make build-builder-image

# Run verification gates inside graupel-dev:latest
make gate-fast CONTAINER=1
make gate CONTAINER=1

# Build the production runtime container image (graupel:latest)
make build-runtime-image
make image

# Run end-to-end container CZML shape and stale-delete verification
# (requires localhost/supercell:latest, localhost/graupel:latest, and ../supercell/examples)
make verify-czml-shape      # python3 scripts/verify_czml.py
make verify-stale-delete    # python3 scripts/verify_czml.py --stale-delete
```

### Running the service locally

Use the Compose targets to run Graupel and the local monitoring stack:

```bash
# Start the configured runtime image (podman-compose up)
make compose-up

# Build the runtime image from local source and start the service
# (podman-compose -f compose.yaml -f compose.build.yaml up --build)
make compose-build-up

# Start or stop the development Compose overlay (compose.yaml and compose.dev.yaml)
make compose-dev-up
make compose-dev-down

# Start or stop the Prometheus and Grafana metrics stack (compose.metrics.yaml)
make compose-metrics-up
make compose-metrics-down
```

To run Graupel directly on the host with a local Rust toolchain:

```bash
cargo run -- --config config/graupel.toml
```

## Code style and testing guidelines

### Code style and linting

- Format all Rust source files with `rustfmt` (`make fmt`, configured with `edition = "2024"` in [`rustfmt.toml`](rustfmt.toml)).
- Resolve all compiler and Clippy warnings (`cargo clippy --locked --workspace --all-targets -- -D warnings`). [`Cargo.toml`](Cargo.toml) denies the `all`, `pedantic`, `nursery`, and `cargo` lint groups, and [`clippy.toml`](clippy.toml) configures allowed documentation identifiers (`DIS`, `PDU`, `PDUs`, `CZML`, `ECEF`, `WebSocket`, `WebSockets`) and `too-many-arguments-threshold = 8`.
- Document crate items so `cargo doc --locked --workspace --no-deps --document-private-items` succeeds without warnings. [`Cargo.toml`](Cargo.toml) enforces `missing_docs = "deny"` and `unsafe_code = "forbid"`.
- Keep `Cargo.lock` synchronized with [`Cargo.toml`](Cargo.toml). All build, test, lint, and documentation commands pass `--locked`.

### Testing guidelines

- Test observable behavior, edge cases, and error paths rather than internal implementation details.
- Prefer inline fixtures, such as inline Tom's Obvious, Minimal Language (TOML) configuration strings or constructed Distributed Interactive Simulation (DIS) and Universal Command and Control Interface (UCI) protocol values, over external fixture files.
- Do not grep source code, logs, or command output as test assertions.
- Do not test file existence or repository directory structure in unit or integration tests.
- Cover one logical concept per test with a descriptive name.
- Use mocks or test doubles, such as the shared Open Mission Systems (OMS) WebSocket Protocol (OWP) test server from `sleet/tests`, for isolated unit and protocol tests. Exercise real interfaces in integration tests under `tests/`.

## Merge request guidelines

Before opening an MR, verify the following requirements:

1. **Full gate passes:** Run `make gate` (`make gate-fast` during iteration). Confirm that all checks, tests, and audits succeed.
2. **Code is formatted and warning-free:** Run `make fmt` and `make check`. Confirm that `rustfmt`, Clippy (`-D warnings`), and `rustdoc` report zero warnings.
3. **Tests cover the change:** Add or update behavioral unit or integration tests for new logic and failure paths.
4. **Documentation is updated:** When changing configuration, interfaces, or runtime behavior, update [`README.md`](README.md) and affected files under `docs/` ([`docs/architecture.md`](docs/architecture.md), [`docs/configuration.md`](docs/configuration.md), [`docs/contracts.md`](docs/contracts.md), [`docs/decisions.md`](docs/decisions.md), [`docs/troubleshooting.md`](docs/troubleshooting.md), and `docs/compliance/`).
5. **Commit messages are clear:** Describe what changed and why.

On merge requests and `main`, the CI pipeline ([`.gitlab-ci.yml`](.gitlab-ci.yml) via `ci-components/hwsk-service`) runs the following stages:

- Clones `infra/sleet` at `SLEET_VERSION` into `sleet/` and builds `amd64` and `arm64` builder images (`build-builder-amd64` and `build-builder-arm64`).
- Runs `make gate` inside the builder images in the `validate` stage (`validate-amd64` and `validate-arm64`).
- Builds `amd64` and `arm64` runtime images (`build-runtime-amd64` and `build-runtime-arm64`).
- Runs container scanning, secret detection, Static Application Security Testing (SAST), and Infrastructure as Code (IaC) SAST in the `security` stage.
- Assembles multi-architecture builder and runtime image manifests (`manifest-builder` and `manifest-runtime`).
- Generates CycloneDX Software Bill of Materials (SBOM) artifacts (`sbom-amd64` and `sbom-arm64`).

All required CI jobs must pass before merge.

## Licensing

Graupel is licensed under the Apache License 2.0. See [`LICENSE`](LICENSE) and [`INTENT.md`](INTENT.md).

Third-party Rust crate dependencies are audited by `cargo deny` ([`.cargo/deny.toml`](.cargo/deny.toml)) and `cargo audit`, and `cargo-about` generates `THIRD_PARTY_LICENSES.html` ([`.cargo/about.toml`](.cargo/about.toml) and [`.cargo/about.hbs`](.cargo/about.hbs)).

When adding a non-crate dependency, record its license text in `LICENSES/<name>/LICENSE` and create `LICENSES/<name>/README.md` with YAML Ain't Markup Language (YAML) front matter that sets `LICENSE:` (Software Package Data Exchange (SPDX) identifier) and `SOURCE:` (upstream URL).
