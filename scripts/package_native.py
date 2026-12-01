"""Small native v2 package interface. Build first with Cargo --locked."""

import argparse
import json
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import tarfile
import tempfile
import zipfile

from desktop_release import ROOT, versions


ICON = ROOT / "apps/v1/src/assets/logos/favicon.png"


def verify_architecture(executable, target):
    with executable.open("rb") as stream:
        header = stream.read(4096)
    valid = False
    if target == "linux-x64":
        valid = header[:6] == b"\x7fELF\x02\x01" and header[18:20] == b"\x3e\x00"
    elif target == "windows-x64" and header[:2] == b"MZ":
        offset = int.from_bytes(header[60:64], "little")
        with executable.open("rb") as stream:
            stream.seek(offset)
            valid = stream.read(6) == b"PE\x00\x00\x64\x86"
    elif target.startswith("macos-"):
        cpu = {"macos-x64": 0x01000007, "macos-arm64": 0x0100000C}.get(target)
        valid = header[:4] == b"\xcf\xfa\xed\xfe" and int.from_bytes(header[4:8], "little") == cpu
    if not valid:
        raise ValueError(f"Executable architecture does not match {target}: {executable}")


def collect_licenses(destination):
    """Keep license expressions and shipped license/notice texts for locked dependencies."""
    destination.mkdir(parents=True)
    shutil.copy2(ROOT / "LICENSE", destination / "LICENSE")
    shutil.copy2(ROOT / "crates/ca-app/assets/fonts/OFL-Oxanium.txt", destination)
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1"], cwd=ROOT))
    notices = []
    for package in metadata["packages"]:
        notices.append({key: package.get(key) for key in ("name", "version", "license", "source")})
        directory = Path(package["manifest_path"]).parent
        files = set()
        for pattern in ("LICENSE*", "LICENCE*", "COPYING*", "NOTICE*"):
            files.update(path for path in directory.glob(pattern) if path.is_file())
        if package.get("license_file"):
            files.add(directory / package["license_file"])
        if files:
            output = destination / f"{package['name']}-{package['version']}"
            output.mkdir()
            for path in files:
                shutil.copy2(path, output / path.name)
    (destination / "dependencies.json").write_text(json.dumps(notices, indent=2) + "\n")


def package_native(executable, output, target, version, licenses):
    verify_architecture(executable, target)
    if not re.fullmatch(r"\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?", version):
        raise ValueError("Invalid package version")
    output.mkdir(parents=True, exist_ok=True)
    name = f"FLUVI-v2-{version}-{target}"
    if target == "windows-x64":
        portable = output / f"{name}-portable.exe"
        shutil.copy2(executable, portable)
        # PE loaders ignore the overlay. Keep notices in a ZIP overlay readable
        # with an archive tool, without a launcher or runtime extraction.
        # Authenticode signing must happen after this append, before checksums.
        with zipfile.ZipFile(portable, "a", zipfile.ZIP_DEFLATED,
                             strict_timestamps=False) as bundle:
            for path in sorted(licenses.rglob("*")):
                if path.is_file():
                    bundle.write(path, Path("licenses") / path.relative_to(licenses))
        return portable
    with tempfile.TemporaryDirectory(prefix="fluvi-package-") as temporary:
        root = Path(temporary)
        payload = root / name
        if target.startswith("macos-"):
            payload = root / "FLUVI v2.app/Contents"
            (payload / "MacOS").mkdir(parents=True)
            resources = payload / "Resources"
            resources.mkdir()
            binary = payload / "MacOS/ca-app"
            iconset = root / "fluvi.iconset"
            iconset.mkdir()
            for size in (16, 32, 128, 256, 512):
                for scale in (1, 2):
                    suffix = "@2x" if scale == 2 else ""
                    filename = iconset / f"icon_{size}x{size}{suffix}.png"
                    subprocess.run(["sips", "-z", str(size * scale), str(size * scale),
                                    str(ICON), "--out", str(filename)], check=True)
            subprocess.run(["iconutil", "-c", "icns", str(iconset),
                            "-o", str(resources / "fluvi.icns")], check=True)
            with (payload / "Info.plist").open("wb") as stream:
                plistlib.dump({
                    "CFBundleIdentifier": "org.fluvi.native",
                    "CFBundleName": "FLUVI v2", "CFBundleDisplayName": "FLUVI v2",
                    "CFBundleExecutable": "ca-app", "CFBundlePackageType": "APPL",
                    "CFBundleShortVersionString": version.split("-")[0],
                    "CFBundleVersion": version.split("-")[0],
                    "CFBundleIconFile": "fluvi.icns", "LSMinimumSystemVersion": "15.0",
                    "NSHighResolutionCapable": True,
                }, stream)
        else:
            payload.mkdir()
            resources = payload
            binary = payload / "ca-app"
            shutil.copy2(ICON, payload / "fluvi.png")
        shutil.copy2(executable, binary)
        binary.chmod(0o755)
        shutil.copytree(licenses, resources / "licenses")
        if target.startswith("macos-"):
            app = payload.parent
            subprocess.run(["codesign", "--force", "--sign", "-", str(app)], check=True)
            image = root / "image"
            image.mkdir()
            shutil.move(app, image / app.name)
            (image / "Applications").symlink_to("/Applications")
            archive = output / f"{name}.dmg"
            subprocess.run(["hdiutil", "create", "-volname", "FLUVI v2", "-srcfolder",
                            str(image), "-format", "UDZO", str(archive)], check=True)
        elif target == "linux-x64":
            archive = output / f"{name}.tar.gz"
            with tarfile.open(archive, "w:gz") as bundle:
                bundle.add(payload, arcname=name)
    return archive


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", choices=["windows-x64", "linux-x64", "macos-arm64", "macos-x64"])
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--output", type=Path, default=ROOT / "dist/native")
    args = parser.parse_args()
    executable = args.binary or ROOT / "target/release" / (
        "ca-app.exe" if args.target == "windows-x64" else "ca-app")
    with tempfile.TemporaryDirectory() as temporary:
        licenses = Path(temporary) / "licenses"
        collect_licenses(licenses)
        print(package_native(executable, args.output, args.target, versions()["v2"], licenses))


if __name__ == "__main__":
    main()
