set positional-arguments := true

# Use v1-setup to install dependencies. Do not update the lockfile on run or exec.

pnpm_run := "pnpm --config.verify-deps-before-run=false"
v1 := pnpm_run + " --filter v1"
desktop := pnpm_run + " --filter @fluvi/desktop"
python := if os() == "windows" { "python" } else { "python3" }

# List the available commands.
default:
    @just --list --unsorted

# FLUVI v1 web

# Install JavaScript dependencies from the lockfile.
v1-setup:
    pnpm install --frozen-lockfile

# Start the local Vite server.
v1-dev *args:
    {{ v1 }} run dev "$@"

# Build the static site in apps/v1/dist.
v1-build:
    {{ v1 }} run build

# Run the fast test suite.
v1-test *filters:
    {{ v1 }} run test "$@"

# Run selected Vitest specs, including specs outside the fast suite.
v1-spec +args:
    {{ v1 }} exec vitest run "$@"

# Run the full test suite, with the quarantine suite separate.
v1-test-full:
    {{ v1 }} run test:full

# Run the quarantined timestamp and Python analyzer checks.
v1-test-quarantine:
    {{ v1 }} run test:quarantine

# Run the browser smoke tests.
v1-smoke:
    {{ v1 }} run test:smoke

# Check JavaScript with Biome.
v1-lint:
    {{ v1 }} run lint

# Apply Biome lint fixes.
v1-lint-fix:
    {{ v1 }} run lint:fix

# Rebuild the browser locale bundle.
v1-locales-build:
    {{ v1 }} run locales:build

# Extract locale keys with i18next.
v1-locales-extract:
    {{ v1 }} run locales:extract

# Check the locale catalogs and generated bundle.
v1-locales-status:
    {{ v1 }} run locales:status

# Regenerate the simulation test baseline.
v1-baseline-record:
    {{ v1 }} run test:baseline:record

# Run the road-surface benchmark.
v1-bench:
    {{ v1 }} run bench:road-surface

# Start the Alchemy development environment.
v1-cloud-dev:
    {{ pnpm_run }} run dev

# Deploy the v1 site to production.
v1-deploy:
    {{ pnpm_run }} run deploy

# FLUVI v1 desktop

# Run a desktop script such as dev, test, or test:smoke.
v1-desktop script *args:
    {{ desktop }} run "$@"

# Build a v1 desktop package on the matching host (win, linux, or mac).
v1-package platform:
    {{ desktop }} run "package:$1"

# FLUVI v2 Rust

# Install Cargo tools for testing and watch mode.
v2-setup:
    cargo install --locked cargo-nextest bacon

# Download locked Rust dependencies for offline use.
v2-fetch:
    cargo fetch --locked

# Start the native app. Pass any app options after the recipe name.
v2-run *args:
    cargo run -p ca-app -- "$@"

# Build the native app in debug mode.
v2-build:
    cargo build -p ca-app

# Check all workspace targets.
v2-check:
    cargo dev edit

# Watch the workspace for compiler errors.
v2-watch:
    bacon check

# Apply Rust formatting.
v2-fmt:
    cargo fmt --all

# Run strict Clippy checks.
v2-lint:
    cargo dev lint

# Run workspace tests with nextest.
v2-test:
    cargo dev test

# Run selected Cargo tests, for example -p ca-core --test camera.
v2-spec +args:
    cargo test "$@"

# Run the format check, tooling tests, Clippy, and nextest.
v2-ci:
    cargo ci

# Run the native smoke test with a real window.
v2-smoke:
    cargo dev smoke

# Run CI and the native smoke test.
v2-delivery:
    cargo dev delivery

# Build the release workspace.
v2-release:
    cargo dev release

# Show the latest verification results and log paths.
v2-status:
    cargo dev status

# Build and package v2 on the matching host (see docs/releases/desktop.md).
v2-package target:
    cargo build --release --locked -p ca-app
    {{ python }} scripts/package_native.py "$1"

# Build and check both desktop packages for a native release target.
desktop-release target:
    {{ python }} scripts/desktop_build.py "$1"
