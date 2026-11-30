"""Release-output contract tests. Expected names are independent spec examples."""

import hashlib
import json
from pathlib import Path
import tempfile
import unittest

from desktop_release import assemble, publish, validate_tag


COMMIT = "a" * 40
PACKAGES = {
    "windows-x64": [
        "FLUVI-v1-1.0.0-windows-x64-portable.exe",
        "FLUVI-v2-0.1.0-windows-x64.zip",
    ],
    "linux-x64": [
        "FLUVI-v1-1.0.0-linux-x64.AppImage",
        "FLUVI-v1-1.0.0-linux-x64.deb",
        "FLUVI-v2-0.1.0-linux-x64.tar.gz",
    ],
    "macos-arm64": [
        "FLUVI-v1-1.0.0-macos-arm64.dmg",
        "FLUVI-v1-1.0.0-macos-arm64.zip",
        "FLUVI-v2-0.1.0-macos-arm64.dmg",
    ],
    "macos-x64": [
        "FLUVI-v1-1.0.0-macos-x64.dmg",
        "FLUVI-v1-1.0.0-macos-x64.zip",
        "FLUVI-v2-0.1.0-macos-x64.dmg",
    ],
}


class ReleaseOutputs(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.inputs = self.root / "inputs"
        for target, names in PACKAGES.items():
            directory = self.inputs / target
            directory.mkdir(parents=True)
            for name in names:
                (directory / name).write_bytes(b"final signed bytes: " + name.encode())
            (directory / "build.json").write_text(json.dumps({
                "target": target, "commit": COMMIT, "tag": "desktop-2026.11.30",
                "versions": {"v1": "1.0.0", "v2": "0.1.0"}, "checks": "passed",
                "limits": ["Native dialogs require manual acceptance."],
            }))

    def assemble(self):
        return assemble(self.inputs, self.root / "output", "desktop-2026.11.30",
                        COMMIT, {"v1": "1.0.0", "v2": "0.1.0"})

    def test_tag_is_a_shared_calendar_identifier_not_an_app_version(self):
        validate_tag("desktop-2026.11.30")
        validate_tag("desktop-2026.11.30-rc.1")
        for tag in ["v1.0.0", "desktop-2026.02.30", "desktop-26.11.30",
                    "desktop-2026.11.30/evil", "desktop-2026.11.30-rc.0"]:
            with self.subTest(tag=tag), self.assertRaises(ValueError):
                validate_tag(tag)

    def test_complete_assets_and_independent_checksums(self):
        output = self.assemble()
        expected = {name for names in PACKAGES.values() for name in names}
        self.assertEqual({p.name for p in output.iterdir()},
                         expected | {"SHA256SUMS", "release.json"})
        entries = (output / "SHA256SUMS").read_text().splitlines()
        self.assertEqual(len(entries), 11)
        for entry in entries:
            digest, name = entry.split("  ")
            self.assertIn(name, expected)
            self.assertEqual(digest, hashlib.sha256((output / name).read_bytes()).hexdigest())
        metadata = json.loads((output / "release.json").read_text())
        self.assertEqual(metadata["commit"], COMMIT)
        self.assertEqual(metadata["versions"], {"v1": "1.0.0", "v2": "0.1.0"})

    def test_incomplete_failed_foreign_or_extra_inputs_never_produce_release_assets(self):
        changes = [
            ("windows-x64/build.json", "checks", "failed"),
            ("macos-arm64/build.json", "commit", "b" * 40),
            ("linux-x64/build.json", "tag", "desktop-2026.11.29"),
            ("macos-x64/build.json", "versions", {"v1": "9.0.0", "v2": "0.1.0"}),
        ]
        for filename, field, value in changes:
            path = self.inputs / filename
            original = path.read_text()
            data = json.loads(original)
            data[field] = value
            path.write_text(json.dumps(data))
            with self.subTest(field=field), self.assertRaises(ValueError):
                self.assemble()
            path.write_text(original)
            self.assertFalse((self.root / "output").exists())
        extra = self.inputs / "linux-x64/debug.yml"
        extra.write_text("debug")
        with self.assertRaises(ValueError):
            self.assemble()
        extra.unlink()
        (self.inputs / "windows-x64" / PACKAGES["windows-x64"][0]).unlink()
        with self.assertRaises(ValueError):
            self.assemble()

    def test_draft_create_rerun_and_public_or_manual_guards(self):
        output = self.assemble()
        github = GitHubReleaseService()
        publish(output, "desktop-2026.11.30", COMMIT, event="workflow_dispatch", github=github)
        self.assertIsNone(github.release)
        publish(output, "desktop-2026.11.30", COMMIT, event="push", github=github)
        self.assertTrue(github.release["draft"])
        self.assertEqual(len(github.assets), 13)
        self.assertIn(COMMIT, github.release["body"])
        github.release["body"] = "Maintainer's own acceptance notes"
        publish(output, "desktop-2026.11.30", COMMIT, event="push", github=github)
        self.assertEqual(github.release["body"], "Maintainer's own acceptance notes")
        self.assertEqual(len(github.assets), 13)
        self.assertEqual(github.assets["SHA256SUMS"], (output / "SHA256SUMS").read_bytes())
        github.release["draft"] = False
        previous = dict(github.assets)
        with self.assertRaisesRegex(ValueError, "public"):
            publish(output, "desktop-2026.11.30", COMMIT, event="push", github=github)
        self.assertEqual(github.assets, previous)

    def test_corrupt_final_bytes_refuse_release_mutation(self):
        output = self.assemble()
        (output / PACKAGES["windows-x64"][0]).write_bytes(b"changed after hashing")
        github = GitHubReleaseService()
        with self.assertRaisesRegex(ValueError, "checksum"):
            publish(output, "desktop-2026.11.30", COMMIT, event="push", github=github)
        self.assertIsNone(github.release)

    def test_interrupted_upload_recovers_without_duplicate_assets_or_lost_notes(self):
        output = self.assemble()
        github = GitHubReleaseService()
        github.fail_upload = PACKAGES["windows-x64"][0]
        with self.assertRaisesRegex(OSError, "network"):
            publish(output, "desktop-2026.11.30", COMMIT, event="push", github=github)
        self.assertTrue(github.release["draft"])
        self.assertLess(len(github.assets), 13)
        github.release["body"] = "Keep these review notes"
        publish(output, "desktop-2026.11.30", COMMIT, event="push", github=github)
        self.assertEqual(len(github.assets), 13)
        self.assertEqual(github.release["body"], "Keep these review notes")

    def test_unexpected_draft_assets_are_not_deleted(self):
        output = self.assemble()
        github = GitHubReleaseService()
        publish(output, "desktop-2026.11.30", COMMIT, event="push", github=github)
        github.assets["maintainer.txt"] = b"keep me"
        previous = dict(github.assets)
        with self.assertRaisesRegex(ValueError, "unexpected"):
            publish(output, "desktop-2026.11.30", COMMIT, event="push", github=github)
        self.assertEqual(github.assets, previous)


class GitHubReleaseService:
    """In-memory external service: inspect release state and downloaded asset bytes."""

    def __init__(self):
        self.release = None
        self.assets = {}
        self.fail_upload = None

    def find(self, tag):
        return self.release

    def create(self, data):
        self.release = dict(data, id=1, upload_url="unused")
        return self.release

    def list_assets(self, release):
        return [{"id": name, "name": name} for name in self.assets]

    def delete_asset(self, asset):
        del self.assets[asset["id"]]

    def upload(self, release, path):
        if self.fail_upload == path.name:
            self.fail_upload = None
            raise OSError("network interruption")
        if path.name in self.assets:
            raise ValueError("Duplicate asset")
        self.assets[path.name] = path.read_bytes()


if __name__ == "__main__":
    unittest.main()
