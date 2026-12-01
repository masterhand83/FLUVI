# Desktop release procedure

## Start a run

Use one calendar release tag for both app generations:
`desktop-YYYY.MM.DD`, or `desktop-YYYY.MM.DD-rc.N` with `N >= 1`.
The date must be valid. For example, `desktop-2026.11.30-rc.1` is valid;
`v1.0.0`, `desktop-2026.02.30`, and `desktop-2026.11.30-rc.0` are not.
The workflow first checks the pattern. It does not start builds for an invalid tag.

1. Commit the release changes. Keep `pnpm-lock.yaml` and `Cargo.lock` current.
2. Use **Actions → Desktop releases → Run workflow** to test the selected branch
   or tag revision. A manual run makes Actions artifacts only. It never creates,
   changes, or publishes a release, even if you select an existing release tag.
3. After the manual run passes, create a tag on the intended commit:
   `git tag desktop-2026.11.30-rc.1 <commit>`.
4. Push that tag: `git push origin desktop-2026.11.30-rc.1`.
5. Wait for every job to pass. Review the draft and complete acceptance below.
   Publish through GitHub only after acceptance. Do not publish while a run is active.

Each automatic checkout uses the commit resolved during validation, not a moving
branch. The tag identifies the combined release. v1 reads
`apps/desktop/package.json`; v2 reads `[workspace.package].version` in
`Cargo.toml`. The versions need not match each other or the tag.
`release.json` and the initial notes record the tag, full commit, and both versions.

## Packages and build hosts

| Target | Explicit native runner | v1 | v2 |
| --- | --- | --- | --- |
| Windows x64 | `windows-2022` | portable EXE | portable EXE |
| Ubuntu 24.04 x64 | `ubuntu-24.04` | AppImage, DEB | TAR.GZ |
| macOS arm64 | `macos-15` | DMG, ZIP | application bundle in DMG |
| macOS x64 | `macos-15-intel` | DMG, ZIP | application bundle in DMG |

The [runner image list](https://github.com/actions/runner-images#available-images)
was checked during implementation. Confirm these labels remain available for the
repository before a release. Runner access and billing can depend on repository
settings. The build checks the host and Node architecture. It does not cross-compile.
macOS packages are separate native builds, not universal binaries.

Every filename starts with `FLUVI-v1-<version>-` or `FLUVI-v2-<version>-`, followed
by `windows-x64`, `linux-x64`, `macos-arm64`, or `macos-x64`.
Both Windows filenames end in `-portable.exe`.
There are **11 user packages**, one `SHA256SUMS`, and one `release.json`.
Unpacked folders, per-target reports, and builder debug files are not release assets.
The final job checks the exact package set before it writes the checksum manifest.

Build tools are Node.js 24, pnpm 11.23.0, Rust 1.99.1, and Python 3.12.
Release jobs install the minimal Rust toolchain without Clippy, rustfmt, or
cargo-nextest. Rust is fixed for this workflow; local
`rust-toolchain.toml` remains unchanged. Both dependency graphs are locked.
CI and local Cargo builds use two workers by default through `.cargo/config.toml`.
The existing pnpm dependency-script policy is unchanged. Electron-builder always
uses `--publish never`. Actions are pinned to commit revisions for checkout,
tool setup, caching, and artifact transfer. Review upstream changes before
updating these pins.

Git keeps the generated locale resources and the byte-checked vendored i18next
file as LF through `.gitattributes`, including on Windows. Do not regenerate
catalogs in CI to hide a failed freshness check. The desktop tests use a
Windows-style Git checkout to check this contract and still reject stale files.

Local native packaging after `cargo build --release --locked -p ca-app`:

```sh
python3 scripts/package_native.py linux-x64
# On matching native hosts, use windows-x64, macos-arm64, or macos-x64.
```

The v2 interface uses Cargo's release binary. It checks the actual ELF, PE, or
Mach-O architecture. It includes the project license, dependency license
expressions and available license/notice files, the Oxanium license, and an icon.
macOS also has an `Info.plist` and ad-hoc signature. The runtime audit found
embedded fonts, artwork, locale/help JSON, themes, campus data, and shaders.
Files read after launch are user-selected maps, images, metrics, themes/fonts,
linked images, or saved preferences. No checkout resource directory is required.

## Automated gates and diagnostics

Each native job builds both apps and saves final packages before verification.
Completed files remain in Actions artifacts if a later check or another target
fails. A failed job cannot enter the release-upload job. The macOS matrix has
fail-fast disabled. Each build has a three-hour limit.

Release jobs skip unit and browser suites, release tooling tests, workspace type
checking, formatting, and Clippy. Run the affected tests separately before a
release. Tag, source, and version validation remain required, as do the final-package
checks below. The Ubuntu job uses Xvfb, a D-Bus session, and Mesa software graphics
for packaged-app launch checks. Check the saved adapter logs; a software renderer
is not physical GPU acceptance. GPU or window startup failure fails the job; it
is not silently counted as a pass.

Final-package checks inspect the v1 macOS DMG and ZIP, the v2 archives/bundle,
and their executable architecture. Windows also checks the packaged x64 Electron
runtime. Checks launch the actual portable Windows package, copied macOS app, or
installed Ubuntu DEB outside the checkout. v2 runs its native `--smoke-frames 180`
interface from an extracted final package outside the checkout.
The v1 check uses test-only remote debugging for readiness and controls. It does
not add `--no-sandbox` or change release security settings. Ubuntu installs the
DEB normally, including its root-owned Chromium sandbox helper.

Per-stage logs and `result.json` are retained as `diagnostics-<target>` for 14 days.
Packages and successful `build.json` reports are retained as `<target>`.
The completed release set is also retained as `release-assets`.
Setup failures remain in the Actions job log even if no package exists yet.
The native dialogs and other manual checks below are not automated passes.
The v1 quarantined timestamp/Python tests remain separate; run them when their
features change and record their result. They are not part of `test:full`.

## Draft updates and recovery

Only the final tag-run job has `contents: write`. Build jobs are read-only and
checkout does not retain credentials. Manual runs never enter the upload job.
Runs for the same event and source ref are serialized, without cancelling builds.

After all gates pass, the upload job checks package completeness, source reports,
and checksums. It creates a **draft**, or replaces same-name assets in the matching
draft. It never changes an existing release body, so maintainer notes survive.
It refuses public releases and unexpected draft assets. Review unexpected files
manually rather than deleting them automatically.

If a runner, network request, or upload fails, rerun the failed jobs in GitHub.
Successful platform artifacts remain available within their retention period.
If artifacts have expired, rerun all jobs. An upload interruption can leave a
partial **draft**, never an automatically published release. Rerunning replaces
the known assets and restores the exact set, without duplicate names.
Never move a release tag to a different commit. Use a new tag for changed source.
Do not publish a draft while the workflow runs: the API has no atomic
“replace only if still draft” operation, so a manual publication can race an upload.

## Runtime requirements

- **Ubuntu v2:** Ubuntu 24.04 x64, glibc 2.39 or later; install
  `libfontconfig1 libx11-6 libxcursor1 libxrandr2 libxi6 libxkbcommon0 libxkbcommon-x11-0
  libwayland-client0 libegl1 libvulkan1` plus a working graphics driver.
  Native file dialogs need `xdg-desktop-portal` and a desktop portal backend,
  such as `xdg-desktop-portal-gtk`. Plot exports use system fonts. The archive is
  not a self-contained installer. Extract it before running `./ca-app`.
- **Ubuntu v1:** AppImage mounting needs `libfuse2t64`. AppArmor and sandbox policy
  remain in force. Test the AppImage under stock policy; do not disable AppArmor,
  run as root, or add `--no-sandbox`. DEB installation needs administrator approval.
- **Windows:** v1 uses Electron's Windows 10-or-later baseline. v2 needs a working
  graphics driver; record the tested Windows edition/build. Run the v2 portable
  EXE directly; no installer or extraction is needed. Its license notices are
  embedded in a ZIP overlay, readable with an archive tool such as 7-Zip.
  Sign the final EXE only after embedding notices and before computing checksums.
  Neither app needs user-installed Node.js or Python.
- **macOS:** native builds use macOS 15 as the initial tested system baseline.
  Use matching arm64 or Intel hardware. Both app generations are unsigned or
  ad-hoc signed and not notarized in this workflow.
- **Network and security:** v1 retains its PixiJS, JSZip, Pyodide, and scientific
  Python CDN dependencies. v2 needs network access for user-linked images.
  Windows security warnings and Gatekeeper blocks must be recorded.
  Do not disable security controls or remove quarantine to claim acceptance.

No signing account or credentials are provisioned here. No secrets are needed
for the unsigned draft workflow. Before adding trusted signing, store credentials
only in GitHub secrets and restrict their use to approved release jobs.
Add and test signing/notarization/stapling **before** final checksums. Do not call
macOS downloads publicly trusted until Developer ID signing and notarization pass.

## Manual acceptance before publication

Download the actual draft assets onto clean standard-user systems. Do not use a
development checkout or a package from a different run. Recompute SHA-256 from
each downloaded package and compare it with `SHA256SUMS`:

```sh
sha256sum -c SHA256SUMS                       # Ubuntu
shasum -a 256 -c SHA256SUMS                  # macOS
```

On Windows, use `Get-FileHash <package> -Algorithm SHA256` and compare the
corresponding manifest entry. Verify all 11 entries and reject missing, extra,
or mismatched files before publication.

1. For v1, complete every applicable
   [platform acceptance check](../v1/desktop.md#windows-artifact-acceptance--release-gate):
   simulation controls, JSON exchange, image imports, exports, native dialogs,
   persistence, single instance, port conflicts, and shutdown.
2. For v2, check startup and visible simulation frames. Confirm ticks and vehicles
   advance. Pause and step. Import, edit, export, and reopen a map. Test native open
   and save dialogs, cancellation, saved preferences, and shutdown.
3. Test both Ubuntu v1 formats under normal FUSE/AppArmor policy. Test DEB install,
   desktop launch, and removal. Confirm v2 runtime libraries on a clean system.
4. Test each macOS architecture on matching hardware. Mount/eject each DMG, copy
   the app, test v1 ZIP extraction, and record downloaded-app Gatekeeper behavior.
   Record Windows signing warnings separately.
5. Record the acceptance results in the release notes. Review source/version
   metadata, package names, limitations, and signing claims. Publish manually only
   when the required results are complete and the workflow has stopped.

Use one record per package and system:

| Package | SHA-256 | OS version | Architecture | Tester | Date | Result and limits |
| --- | --- | --- | --- | --- | --- | --- |
| | | | | | | |
