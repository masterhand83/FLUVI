"""Validate release inputs, assemble final assets, and update only a matching draft."""

import argparse
from datetime import date
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tomllib
from urllib.parse import quote
from urllib.request import Request, urlopen


ROOT = Path(__file__).resolve().parent.parent
TARGETS = ("windows-x64", "linux-x64", "macos-arm64", "macos-x64")


def validate_tag(tag):
    match = re.fullmatch(r"desktop-(\d{4})\.(\d{2})\.(\d{2})(?:-rc\.[1-9]\d*)?", tag)
    if not match:
        raise ValueError("Use desktop-YYYY.MM.DD or desktop-YYYY.MM.DD-rc.N (N >= 1)")
    date(*(int(value) for value in match.groups()))
    return tag


def versions():
    v1 = json.loads((ROOT / "apps/desktop/package.json").read_text())["version"]
    v2 = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]["package"]["version"]
    for value in (v1, v2):
        if not re.fullmatch(r"\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?", value):
            raise ValueError(f"Unsafe manifest version: {value}")
    return {"v1": v1, "v2": v2}


def package_names(target, app_versions):
    v1 = f"FLUVI-v1-{app_versions['v1']}-{target}"
    v2 = f"FLUVI-v2-{app_versions['v2']}-{target}"
    if target == "windows-x64":
        return [f"{v1}-portable.exe", f"{v2}-portable.exe"]
    if target == "linux-x64":
        return [f"{v1}.AppImage", f"{v1}.deb", f"{v2}.tar.gz"]
    if target in ("macos-arm64", "macos-x64"):
        return [f"{v1}.dmg", f"{v1}.zip", f"{v2}.dmg"]
    raise ValueError(f"Unsupported target: {target}")


def assemble(inputs, output, tag, commit, app_versions):
    validate_tag(tag)
    if not re.fullmatch(r"[0-9a-f]{40}", commit):
        raise ValueError("Expected a full source commit")
    if {p.name for p in inputs.iterdir()} != set(TARGETS):
        raise ValueError("Missing or unexpected target directories")
    packages = []
    builds = []
    for target in TARGETS:
        directory = inputs / target
        names = package_names(target, app_versions)
        if {p.name for p in directory.iterdir()} != set(names) | {"build.json"}:
            raise ValueError(f"Missing or unexpected files for {target}")
        build = json.loads((directory / "build.json").read_text())
        for key, expected in {"target": target, "tag": tag, "commit": commit,
                              "versions": app_versions, "checks": "passed"}.items():
            if build.get(key) != expected:
                raise ValueError(f"{target}: invalid {key}")
        builds.append(build)
        for name in names:
            path = directory / name
            if path.is_symlink() or not path.is_file() or path.stat().st_size == 0:
                raise ValueError(f"Not a non-empty package: {path}")
            packages.append(path)
    # No output is written before the full set and all check reports pass.
    output.mkdir(parents=True, exist_ok=False)
    lines = []
    for path in sorted(packages):
        shutil.copy2(path, output / path.name)
        with path.open("rb") as stream:
            lines.append(f"{hashlib.file_digest(stream, 'sha256').hexdigest()}  {path.name}\n")
    (output / "SHA256SUMS").write_text("".join(lines), encoding="utf-8")
    (output / "release.json").write_text(json.dumps({
        "tag": tag, "commit": commit, "versions": app_versions, "builds": builds,
        "signing": "Unsigned/ad-hoc; not notarized. Manual acceptance is required.",
    }, indent=2) + "\n", encoding="utf-8")
    return output


class GitHub:
    def __init__(self):
        repository = os.environ["GITHUB_REPOSITORY"]
        if not re.fullmatch(r"[\w.-]+/[\w.-]+", repository):
            raise ValueError("Invalid repository")
        self.base = f"https://api.github.com/repos/{repository}"
        self.token = os.environ["GH_TOKEN"]

    def request(self, method, url, data=None, binary=False):
        if data is not None and not binary:
            data = json.dumps(data).encode()
        request = Request(url, data=data, method=method, headers={
            "Authorization": f"Bearer {self.token}",
            "Accept": "application/vnd.github+json",
            "X-GitHub-Api-Version": "2022-11-28",
            "Content-Type": "application/octet-stream" if binary else "application/json",
        })
        with urlopen(request, timeout=300) as response:
            body = response.read()
        return json.loads(body) if body else None

    def find(self, tag):
        # The tag endpoint finds published releases. Authenticated listing also
        # includes drafts, including drafts left by an interrupted upload.
        matches = []
        page = 1
        while True:
            batch = self.request("GET", f"{self.base}/releases?per_page=100&page={page}")
            matches.extend(release for release in batch if release["tag_name"] == tag)
            if len(batch) < 100:
                break
            page += 1
        if len(matches) > 1:
            raise ValueError("Multiple releases match this tag; review them before rerunning")
        return matches[0] if matches else None

    def create(self, data):
        return self.request("POST", f"{self.base}/releases", data)

    def get(self, release_id):
        return self.request("GET", f"{self.base}/releases/{release_id}")

    def list_assets(self, release):
        assets = []
        page = 1
        while True:
            batch = self.request("GET", f"{self.base}/releases/{release['id']}/assets?per_page=100&page={page}")
            assets.extend(batch)
            if len(batch) < 100:
                return assets
            page += 1

    def delete_asset(self, asset):
        self.request("DELETE", f"{self.base}/releases/assets/{asset['id']}")

    def upload(self, release, path):
        url = release["upload_url"].split("{")[0]
        if not url.startswith("https://uploads.github.com/"):
            raise ValueError("Unexpected GitHub upload host")
        self.request("POST", f"{url}?name={quote(path.name)}", path.read_bytes(), binary=True)


def publish(output, tag, commit, *, event=None, github=None):
    # Dispatch is deliberately a no-op, even if called by mistake.
    if (event or os.environ.get("GITHUB_EVENT_NAME")) != "push":
        return
    validate_tag(tag)
    metadata = json.loads((output / "release.json").read_text())
    if metadata["tag"] != tag or metadata["commit"] != commit:
        raise ValueError("Release source mismatch")
    expected = {name for target in TARGETS for name in package_names(target, metadata["versions"])}
    if {p.name for p in output.iterdir()} != expected | {"SHA256SUMS", "release.json"}:
        raise ValueError("Unexpected release files")
    entries = {}
    for line in (output / "SHA256SUMS").read_text().splitlines():
        digest, name = line.split("  ")
        if name in entries or name not in expected:
            raise ValueError("Invalid checksum entry")
        entries[name] = digest
    if set(entries) != expected:
        raise ValueError("Incomplete checksum manifest")
    for name, digest in entries.items():
        with (output / name).open("rb") as stream:
            if hashlib.file_digest(stream, "sha256").hexdigest() != digest:
                raise ValueError(f"Invalid checksum: {name}")
    github = github or GitHub()

    def draft(release_id=None):
        release = github.find(tag) if release_id is None else github.get(release_id)
        if release is not None and (not release["draft"] or release["tag_name"] != tag):
            raise ValueError("Refusing to change a public or mismatched release")
        return release

    release = draft()
    if release is None:
        notes = (ROOT / "docs/releases/notes-template.md").read_text(encoding="utf-8")
        release = github.create({
            "tag_name": tag, "target_commitish": commit, "name": f"FLUVI {tag}",
            "body": f"Tag: `{tag}`\nCommit: `{commit}`\n\n"
                    f"v1: {metadata['versions']['v1']} · v2: {metadata['versions']['v2']}\n\n{notes}",
            "draft": True, "prerelease": "-rc." in tag,
        })
    files = {p.name: p for p in output.iterdir()}
    assets = github.list_assets(release)
    if any(asset["name"] not in files for asset in assets):
        raise ValueError("Draft has unexpected assets; review them before rerunning")
    # Do not PATCH the release: this retains all maintainer-written notes.
    for asset in assets:
        if draft(release["id"]) is None:
            raise ValueError("Draft disappeared")
        github.delete_asset(asset)
    for path in sorted(files.values()):
        current = draft(release["id"])
        if current is None:
            raise ValueError("Draft disappeared")
        github.upload(current, path)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["validate", "assemble", "publish"])
    parser.add_argument("--tag", default=os.environ.get("RELEASE_TAG", ""))
    parser.add_argument("--commit", default=os.environ.get("SOURCE_COMMIT", ""))
    parser.add_argument("--inputs", type=Path, default=ROOT / "release-inputs")
    parser.add_argument("--output", type=Path, default=ROOT / "release-assets")
    args = parser.parse_args()
    if args.command == "validate":
        if os.environ.get("GITHUB_EVENT_NAME") == "push":
            validate_tag(args.tag)
        commit = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
        if args.commit and commit != args.commit:
            raise ValueError("Checkout does not match the selected source commit")
        app_versions = versions()
        if os.environ.get("GITHUB_OUTPUT"):
            with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
                output.write(f"commit={commit}\nv1={app_versions['v1']}\nv2={app_versions['v2']}\n")
    elif args.command == "assemble":
        assemble(args.inputs, args.output, args.tag, args.commit, versions())
    else:
        publish(args.output, args.tag, args.commit)


if __name__ == "__main__":
    main()
