---
name: fluvi-rust-builds
description: Measure slow Rust builds or Cargo artifact growth in FLUVI, compare build settings, or evaluate changes to the integration-test layout.
---

Read `docs/ca-lab/development.md` for cache policy and verification stages.
Read `.cargo/config.toml` and `Cargo.toml` for the current job count and
profiles. Use the section that matches the task.

## Select verification

1. Use the development guide and the affected code to identify each package
   and test target. During edits, run `cargo check --locked -p <package>`.
   Add `--tests` for test code. For changes that affect several packages, check
   each affected package or use `cargo dev edit` for the workspace.
2. For a behavior change, run
   `cargo nextest run --locked -p <package> --test <target>`. The `--test`
   option limits which executable Cargo builds. Add `-E 'test(case_name)'`
   only when a smaller set of cases gives sufficient coverage.
3. For delivery, use the stages and gates in the development guide. Launch
   expensive stages as separate background shell calls and wait for each
   completion notification before starting the next one. Use the runner's
   stage status and logs; for direct Cargo calls, use their exit status and
   output. Report the checks that passed and those that did not run.

## Compare build settings

1. Measure the checkout with `du -sh` and the filesystem with `df -h`. Use
   `cargo metadata --no-deps --locked --format-version 1` to locate the target
   directory if necessary. Record the source commit, toolchain, command,
   profile, and free disk space. A missing target directory is a valid
   result; report it before building anything.
2. Use an idle window. Reserve heavy Rust verification for one session and
   pause watchers that run Cargo. If several sessions need to queue builds on
   Linux, wrap their heavy commands with
   `flock "${XDG_RUNTIME_DIR:-$HOME/.cache}/fluvi-rust-build.lock"`,
   using the same lock across worktrees. A watcher outside the lock still
   competes for resources.
3. Create a disposable worktree at the recorded commit and use a fresh target
   directory for each setting on the same filesystem. Preserve the main
   checkout's target. Compare the current job count with one more job while
   holding incremental compilation fixed. At the chosen job count, compare
   incremental on and off for a short-lived worktree. Example on Linux, run
   from the disposable worktree, with `bench` set to its benchmark directory:

   ```sh
   CARGO_TARGET_DIR="$bench/j2-inc" CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=1 \
     /usr/bin/time -v cargo test --locked -p ca-app \
     --test map_interaction --no-run --timings
   ```

4. For each setting, record a cold build, a no-change repeat, and a rebuild
   after the same small source edit. Reuse that setting's target directory
   across its three runs. Record wall time, exit status, swap activity
   (`vmstat` on Linux), and allocated target space (`du -sh`). Save the Cargo
   timing reports. Repeat close results under comparable conditions.
5. Report the tradeoff for the main checkout and for short-lived worktrees.
   Use environment overrides for trials. Review the results with the user
   before changing shared defaults.

## Measure and group test binaries

1. If there is an existing build, measure its target directory before
   compiling more tests. To identify the current test executables for a
   package, run the following during the build window. Nextest can compile
   missing binaries even when it only lists tests.

   ```sh
   cargo nextest list --locked -p ca-app --list-type binaries-only \
     --message-format json
   ```

   Count and measure the listed executable paths once per file. Measure the
   full target directory separately. Use the same package, profile, and
   measurement method when comparing layouts.
2. If test executables account for a material share of the cost, trial one
   related group. For example, group `connection_draft`, `connection_overlays`,
   and `saved_connections` as modules below
   `crates/ca-app/tests/connections/main.rs`. Preserve cases, assertions,
   fixtures, and ignored status. Keep tests that require separate process
   state in separate targets. Update commands, Nextest filters, and docs that
   refer to the old target names.
3. Compare the full before and after inventories from
   `cargo nextest list --locked -p ca-app --message-format json`, accounting
   for the new module prefixes. Run the changed test target. Compare total
   executable size, build time, and time to rebuild after editing one test
   module. Keep the trial only if coverage and isolation are preserved and
   the user accepts the tradeoff. Use the existing delivery gates before
   shipping the layout change.
