## v1 navigation — read first

For work involving `apps/v1/`, read `docs/v1/application-map.md` **before searching or opening v1 source files**. Use its feature-to-file routes and line ranges to inspect only the relevant fragments; search beyond the map when a route is missing or stale. For large-file prioritization, see `docs/v1/largest-files.md`. Update the map when changing ownership, load order, public globals, or the documented ranges substantially.

## Testing

Never write tautological tests. Check required behavior with expected results that are independent of the implementation.

For web apps, run focused tests with `pnpm test`, filtering to the affected modules, files, or use cases rather than running the entire test suite by default.

`pnpm --filter v1 test` is the fast default: it runs unit checks plus the metrics, analyzer-localization, and camera browser specs. `pnpm --filter v1 test:fast` is an alias. Run the affected feature spec directly when changing that feature. Use `pnpm --filter v1 test:full` before shipping browser-sensitive changes; it runs the serial browser suite plus i18next status while excluding the flaky `export-timestamps` spec and Python analyzer compatibility check. Run those with `pnpm --filter v1 test:quarantine` when changing their features; the Python check needs pandas/matplotlib or `uv`.

## Implementation

- Deepen modules and simplify their interfaces. Keep complex logic inside modules, behind small, clear interfaces.
- Write clean, simple implementations. Use only the complexity needed to meet the requirements. Avoid overengineering.
- Prefer real-time visual updates for app drags, handles, and edits. Update the affected shape and controls during input, rather than only after commit. Use validated, cancellable previews when intermediate values must not change saved state. Reuse unchanged previews to keep input responsive.

## Communication

Use ASD-STE100 Simplified Technical English in all responses.

## CA Lab (v2) navigation — read first

For v2 work, including Rust crates, root Cargo configuration and CA Lab tooling:

1. Read `docs/ca-lab/application-map.md` before searching or opening source files.
2. Read only the linked feature sections for the task. Start with the listed
   files and symbols. Search more widely if a route is missing or stale.
3. Before building or testing, read the verification instructions listed in
   the map. For Rust edits, check the affected package, run the relevant tests
   and follow the delivery requirements.

Update the map when routes or guide ranges change.

Crate architecture rules are scoped in `crates/AGENTS.md`. Dependency versions
are authoritative in root `Cargo.toml`; avoid copying version lists into instructions.

- Reuse the main checkout's Cargo artifacts. Run one heavy CA Lab build at a
  time on the same machine. Use separate target directories for build trials.
- Use the `fluvi-rust-builds` skill to measure slow builds, investigate
  artifact growth, or change how Rust integration tests are grouped.
