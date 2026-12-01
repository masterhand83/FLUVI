# FLUVI release guide

**Start here:** prepare a commit, test packaging, push a release tag, test the
draft downloads, and publish manually.

You release **v1 and v2 together**. You keep a separate version for each app.
Allow about five minutes to start a workflow when your changes are ready.
Builds run in the background. Each native build job has a three-hour timeout;
this is a limit, not a measured build time. Set aside time for manual tests on
each target system before publication.

Release jobs skip test suites, workspace checks, formatting, and lint. Run the
affected tests before you start a release. The workflow still checks source
versions, package contents, executable architecture, and packaged-app startup.
CI and local Cargo builds use two workers by default.

## 1. Prepare the source commit

1. Review the changes you want to release. Run `git status --short` and leave
   unrelated local files out of the release commit.
2. Update the version of each changed app:
   - v1 desktop: `version` in `apps/desktop/package.json`.
   - v2 native: `version` under `[workspace.package]` in `Cargo.toml`.
3. Update the applicable lockfile if you changed a version or dependency.
   Commit the reviewed manifests, lockfiles, and app changes.
4. Push your branch to GitHub. For your configured upstream, use `git push`.
5. Copy the full commit SHA with `git rev-parse HEAD`. Use this same commit for
   the packaging test and release tag.

You do not need to change both app versions when only one app changed.
You do not need to match either app version to the release tag.

**Checkpoint:** you have a pushed source commit and its full SHA.

## 2. Test packaging without creating a release

1. Open **GitHub → Actions → Desktop releases → Run workflow**.
2. Select the branch or tag that points to your intended commit. Start the run.
3. Check the run's source commit against the SHA you recorded.
4. Wait for validation and all native builds to pass.
5. Download the platform artifacts from the run and inspect the packages.

You get artifacts for `windows-x64`, `linux-x64`, `macos-arm64`, and `macos-x64`.
You can inspect logs in the corresponding `diagnostics-<target>` artifacts.
Actions artifacts remain available for 14 days.

**A manual run never creates, updates, or publishes a GitHub Release.**
You can select an existing tag for a manual run without changing its release.

**Checkpoint:** you have a successful packaging test for the intended commit.

## 3. Push a release tag

Choose a valid calendar tag:

| Purpose | Pattern | Example |
| --- | --- | --- |
| Release | `desktop-YYYY.MM.DD` | `desktop-2026.11.30` |
| Release candidate | `desktop-YYYY.MM.DD-rc.N` | `desktop-2026.11.30-rc.1` |

Use a real date. Start candidate numbers at 1. Replace the example date and
commit placeholder below with your release values:

```sh
git tag desktop-2026.11.30 <full-commit-sha>
git push origin desktop-2026.11.30
```

Push only the intended tag. You do not need `git push --tags`.
Never move an existing release tag to a different commit.

After you push the tag, GitHub builds both apps from that commit. You receive
a draft only after every required build and automated check passes.
You do not need to create a release yourself to start these builds.

**Checkpoint:** you have a completed tag run and a draft release to inspect.

## 4. Test the draft downloads

Open **GitHub → Releases** and select the draft for your tag.
Download its actual release assets, rather than using the earlier manual-run
artifacts. A new tag starts new builds, even when you reuse the same commit.

### Check the complete set

| Target | v1 downloads | v2 download |
| --- | --- | --- |
| Windows x64 | Portable EXE | ZIP |
| Ubuntu 24.04 x64 | AppImage and DEB | TAR.GZ |
| macOS arm64 | DMG and ZIP | DMG |
| macOS x64 | DMG and ZIP | DMG |

Check for **11 packages**, **one `SHA256SUMS`**, and **one `release.json`**.
Check that filenames identify the app generation, app version, OS, and
architecture. Check the tag, commit, and app versions in `release.json`.

### Check the downloaded bytes

On Ubuntu, put all packages and the manifest in one directory and run:

```sh
sha256sum -c SHA256SUMS
```

On macOS, use:

```sh
shasum -a 256 -c SHA256SUMS
```

On Windows, calculate each package's hash and compare it with its manifest entry:

```powershell
Get-FileHash <package-file> -Algorithm SHA256
```

Verify all 11 package entries before publication. Stop if you find a missing
package, an unexpected release file, or a hash mismatch.

### Test on clean systems

1. Test each target on matching hardware with a standard-user account.
   Test both Ubuntu v1 formats and both macOS architectures.
2. For v1, complete the [platform acceptance checklists](docs/v1/desktop.md#windows-artifact-acceptance--release-gate).
3. For v2, check startup, visible frames, traffic ticks, pause/step, map import
   and export, native file dialogs, saved preferences, and shutdown.
4. Record the package name, SHA-256, OS version, architecture, tester, date, and
   result in your acceptance notes.
5. Record security warnings and runtime limits. Do not disable AppArmor,
   Gatekeeper, or other security controls to claim a pass.

Keep these limits in the release notes:

- v1 still needs its existing CDN services. Do not promise full offline use.
- The Ubuntu v2 archive needs system libraries. It is not a self-contained installer.
- Windows packages are unsigned in the initial workflow and can show security warnings.
- macOS packages are unsigned or ad-hoc signed and are not notarized.
  Do not describe them as publicly trusted until Developer ID signing and
  notarization have passed.
- Automated smoke checks do not replace physical GPU, native-dialog, or
  clean-system acceptance tests.

See the [detailed release procedure](docs/releases/desktop.md#runtime-requirements)
for runtime libraries and verification limits.

**Checkpoint:** you have recorded acceptance results for the actual draft assets.

## 5. Publish manually

1. Confirm that the workflow has finished. Never publish while uploads are active.
2. Review the release notes. Check the source SHA, both app versions, acceptance
   results, runtime requirements, and signing warnings.
3. Confirm that the draft still has the complete asset set you tested.
4. Click **Publish release** in GitHub.

You control public publication. The workflow never publishes automatically.
After publication, the workflow refuses to replace that release's assets.

## If a run fails

| Situation | Your next action |
| --- | --- |
| Runner, network, or check failure without a source change | Inspect the failed job and its diagnostics. Use GitHub's **Re-run failed jobs**. |
| Partial draft after an interrupted upload | Keep it in draft and rerun the failed jobs. The workflow replaces known same-name assets and keeps your notes. |
| Expired Actions artifacts | Rerun all jobs. |
| Source fix required | Commit and test the fix. Create a new release tag. Do not move the old tag. |
| Public release or unexpected draft assets | Stop and review. Use a new tag for a correction to a public release; review unexpected draft files manually. |

After a rerun replaces assets, download them again and repeat the checksum and
acceptance checks. Do not reuse results for older package bytes.

**Next release:** start again at step 1 with the next reviewed source commit.
