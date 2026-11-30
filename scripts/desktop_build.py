"""Native release build and check driver; retain packages and per-stage diagnostics."""

import argparse
import json
import os
from pathlib import Path
import platform
import plistlib
import shutil
import subprocess
import tarfile
import tempfile
import time
import zipfile

from desktop_release import ROOT, package_names, versions
from package_native import verify_architecture


def run_stage(name, command, diagnostics, *, cwd=ROOT, timeout=3600):
    command = [str(value) for value in command]
    command[0] = shutil.which(command[0]) or command[0]
    print(f"START {name}: {' '.join(command)}", flush=True)
    started = time.monotonic()
    with (diagnostics / f"{name}.log").open("wb") as log:
        try:
            result = subprocess.run(command, cwd=cwd, stdout=log, stderr=subprocess.STDOUT,
                                    timeout=timeout, check=False)
            code = result.returncode
        except (OSError, subprocess.TimeoutExpired) as error:
            log.write(str(error).encode())
            code = 1
    print(f"{'PASS' if code == 0 else 'FAIL'} {name}: {time.monotonic() - started:.1f}s", flush=True)
    if code:
        print((diagnostics / f"{name}.log").read_text(errors="replace")[-12000:], flush=True)
        raise RuntimeError(f"{name} failed; see diagnostics/{name}.log")


def copy_dmg(image, destination):
    """Read the final disk image and copy the app before unmounting it."""
    with tempfile.TemporaryDirectory(prefix="fluvi-mount-") as temporary:
        mount = Path(temporary) / "volume"
        mount.mkdir()
        subprocess.run(["hdiutil", "attach", "-readonly", "-nobrowse", "-mountpoint",
                        str(mount), str(image)], check=True)
        try:
            apps = list(mount.glob("*.app"))
            if len(apps) != 1:
                raise ValueError("Disk image must contain one app")
            app = destination / apps[0].name
            subprocess.run(["ditto", str(apps[0]), str(app)], check=True)
            return app
        finally:
            subprocess.run(["hdiutil", "detach", str(mount)], check=True)


def check_packages(target, packages, diagnostics):
    """Inspect and launch final package contents in a temporary directory."""
    names = package_names(target, versions())
    for name in names:
        path = packages / name
        if not path.is_file() or path.stat().st_size == 0:
            raise ValueError(f"Missing package: {name}")
    with tempfile.TemporaryDirectory(prefix="fluvi-acceptance-") as temporary:
        outside = Path(temporary)
        native = packages / names[-1]
        if target == "linux-x64":
            verify_architecture(packages / names[0], target)  # AppImage runtime
            with tarfile.open(native) as archive:
                archive.extractall(outside, filter="data")
            v2 = outside / native.name.removesuffix(".tar.gz") / "ca-app"
            # Install the actual DEB. Keep the normal root-owned Chromium sandbox.
            run_stage("v1-deb-install", ["sudo", "apt-get", "install", "-y",
                                       packages / names[1]], diagnostics)
            v1 = Path("/opt/FLUVI/FLUVI")
        elif target == "windows-x64":
            with zipfile.ZipFile(native) as archive:
                archive.extractall(outside)
            v2 = outside / native.stem / "ca-app.exe"
            v1 = outside / names[0]
            shutil.copy2(packages / names[0], v1)
            verify_architecture(ROOT / "apps/desktop/dist/release/win-unpacked/FLUVI.exe", target)
        else:
            v2_app = copy_dmg(native, outside)
            v2 = v2_app / "Contents/MacOS/ca-app"
            info = plistlib.loads((v2_app / "Contents/Info.plist").read_bytes())
            if info["CFBundleIdentifier"] != "org.fluvi.native":
                raise ValueError("Invalid native bundle metadata")
            v1_app = copy_dmg(packages / names[0], outside)
            v1 = v1_app / "Contents/MacOS/FLUVI"
            # Inspect ZIP independently; ditto retains bundle modes and symlinks.
            extracted = outside / "zip"
            subprocess.run(["ditto", "-x", "-k", str(packages / names[1]),
                            str(extracted)], check=True)
            verify_architecture(extracted / "FLUVI.app/Contents/MacOS/FLUVI", target)
        verify_architecture(v2, target)
        if target != "windows-x64":
            verify_architecture(v1, target)
        run_stage("v2-packaged-smoke", [v2, "--smoke-frames", "180"], diagnostics,
                  cwd=outside, timeout=180)
        run_stage("v1-packaged-smoke", ["node", ROOT / "apps/desktop/tests/packaged-launch.mjs", v1],
                  diagnostics, cwd=outside, timeout=180)


def build(target):
    host_os = {"Windows": "windows", "Linux": "linux", "Darwin": "macos"}[platform.system()]
    host_arch = {"AMD64": "x64", "x86_64": "x64", "arm64": "arm64", "aarch64": "arm64"}[platform.machine()]
    if target != f"{host_os}-{host_arch}":
        raise ValueError(f"Native runner required: selected {target}, got {host_os}-{host_arch}")
    packages = ROOT / "dist/desktop" / target
    diagnostics = ROOT / "dist/diagnostics" / target
    # Refuse stale local outputs instead of adding them to a release.
    packages.mkdir(parents=True, exist_ok=False)
    diagnostics.mkdir(parents=True, exist_ok=True)
    report = {
        "target": target, "commit": subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip(),
        "tag": os.environ.get("RELEASE_TAG", ""), "versions": versions(), "checks": "failed",
        "runner": platform.platform(), "rust": os.environ.get("RUSTUP_TOOLCHAIN", ""),
        "limits": [
            "Native file dialogs and clean-system acceptance are manual.",
            "CI display/GPU adapters do not prove physical GPU compatibility.",
            "Signing and downloaded-app security checks are manual; unsigned/ad-hoc, not notarized.",
            "AppImage FUSE/AppArmor and DEB desktop integration require stock Ubuntu acceptance.",
            "v1 test:full runs on Linux only; quarantine checks are excluded.",
        ],
    }
    try:
        run_stage("v1-build", ["pnpm", "--filter", "@fluvi/desktop",
                              {"windows": "package:win", "linux": "package:linux", "macos": "package:mac"}[host_os]],
                  diagnostics)
        for name in package_names(target, report["versions"])[:-1]:
            shutil.copy2(ROOT / "apps/desktop/dist/release" / name, packages / name)
        run_stage("v2-build", ["cargo", "build", "--release", "--locked", "-p", "ca-app"], diagnostics)
        run_stage("v2-package", ["python", ROOT / "scripts/package_native.py", target,
                                "--output", packages], diagnostics)
        run_stage("release-tooling", ["python", "-m", "unittest", "discover", "-s", "scripts", "-p", "test_*.py"],
                  diagnostics)
        run_stage("v1-desktop-tests", ["pnpm", "--filter", "@fluvi/desktop", "test"], diagnostics)
        run_stage("v2-check", ["cargo", "check", "--locked", "--workspace", "--all-targets"], diagnostics)
        run_stage("v2-fmt", ["cargo", "fmt", "--all", "--", "--check"], diagnostics)
        run_stage("v2-lint", ["cargo", "clippy", "--locked", "--workspace", "--all-targets",
                              "--", "-D", "warnings"], diagnostics)
        run_stage("v2-tests", ["cargo", "nextest", "run", "--locked", "--workspace",
                              "--profile", "ci"], diagnostics)
        if target == "linux-x64":
            run_stage("v1-full", ["pnpm", "--filter", "v1", "test:full"], diagnostics)
            run_stage("v1-readiness", ["pnpm", "--filter", "@fluvi/desktop", "test:startup"], diagnostics)
        check_packages(target, packages, diagnostics)
        report["checks"] = "passed"
        (packages / "build.json").write_text(json.dumps(report, indent=2) + "\n")
    finally:
        (diagnostics / "result.json").write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", choices=["windows-x64", "linux-x64", "macos-arm64", "macos-x64"])
    build(parser.parse_args().target)
