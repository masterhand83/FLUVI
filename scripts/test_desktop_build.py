"""Check release orchestration without compiling or launching native apps."""

from contextlib import ExitStack
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import desktop_build


class DesktopBuild(unittest.TestCase):
    def test_windows_checks_launch_the_final_portable_exe_outside_checkout(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            packages = root / "packages"
            packages.mkdir()
            names = ["FLUVI-v1-1.0.0-windows-x64-portable.exe",
                     "FLUVI-v2-0.1.0-windows-x64-portable.exe"]
            for name in names:
                (packages / name).write_bytes(b"final portable bytes")
            with patch.object(desktop_build, "versions",
                              return_value={"v1": "1.0.0", "v2": "0.1.0"}), \
                    patch.object(desktop_build, "verify_architecture"), \
                    patch.object(desktop_build, "run_stage") as stages:
                def check_launch(name, command, diagnostics, *, cwd, timeout):
                    executable = Path(command[-1])
                    self.assertEqual(executable.parent, cwd)
                    self.assertNotEqual(cwd, packages)
                    self.assertEqual(executable.read_bytes(), b"final portable bytes")
                    if name == "v2-packaged-smoke":
                        self.assertEqual(Path(command[1]).name, "check_packaged_mcp.py")
                        self.assertEqual(command[2], cwd / names[1])
                stages.side_effect = check_launch
                desktop_build.check_packages("windows-x64", packages, root / "diagnostics")
                self.assertEqual([call.args[0] for call in stages.call_args_list],
                                 ["v2-packaged-smoke", "v1-packaged-smoke"])

    def run_build(self, target, *, package_error=None):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        root = Path(temporary.name)
        release = root / "apps/desktop/dist/release"
        release.mkdir(parents=True)
        # Independent sample package names; the release contract tests cover real names.
        (release / "v1-package").write_bytes(b"v1")
        host, arch = {
            "linux-x64": ("Linux", "x86_64"),
            "windows-x64": ("Windows", "AMD64"),
            "macos-arm64": ("Darwin", "arm64"),
            "macos-x64": ("Darwin", "x86_64"),
        }[target]
        with ExitStack() as stack:
            stack.enter_context(patch.object(desktop_build, "ROOT", root))
            stack.enter_context(patch.object(desktop_build.platform, "system", return_value=host))
            stack.enter_context(patch.object(desktop_build.platform, "machine", return_value=arch))
            stack.enter_context(patch.object(desktop_build, "versions",
                                            return_value={"v1": "1.0.0", "v2": "0.1.0"}))
            stack.enter_context(patch.object(desktop_build, "package_names",
                                            return_value=["v1-package", "v2-package"]))
            stack.enter_context(patch.object(desktop_build.subprocess, "check_output",
                                            return_value="a" * 40))
            stages = stack.enter_context(patch.object(desktop_build, "run_stage"))
            checks = stack.enter_context(patch.object(desktop_build, "check_packages",
                                                     side_effect=package_error))
            if package_error:
                with self.assertRaisesRegex(RuntimeError, "package launch failed"):
                    desktop_build.build(target)
            else:
                desktop_build.build(target)
        packages = root / "dist/desktop" / target
        checks.assert_called_once_with(target, packages, root / "dist/diagnostics" / target)
        return root, packages, stages

    def test_release_builds_only_packages_and_keeps_package_checks_on_every_target(self):
        for target in ["linux-x64", "windows-x64", "macos-arm64", "macos-x64"]:
            with self.subTest(target=target):
                _, packages, stages = self.run_build(target)
                self.assertEqual([call.args[0] for call in stages.call_args_list],
                                 ["v1-build", "v2-build", "v2-package"])
                self.assertEqual(stages.call_args_list[1].args[1],
                                 ["cargo", "build", "--release", "--locked", "-p", "ca-app"])
                self.assertEqual((packages / "v1-package").read_bytes(), b"v1")
                report = json.loads((packages / "build.json").read_text())
                self.assertEqual(report["checks"], "passed")
                self.assertIn("Release builds skip unit/browser suites, workspace checks, "
                              "formatting, and lint.", report["limits"])

    def test_failed_package_check_blocks_success_report_and_retains_diagnostics(self):
        root, packages, _ = self.run_build(
            "linux-x64", package_error=RuntimeError("package launch failed"))
        self.assertFalse((packages / "build.json").exists())
        self.assertTrue((packages / "v1-package").is_file())
        report = json.loads((root / "dist/diagnostics/linux-x64/result.json").read_text())
        self.assertEqual(report["checks"], "failed")


if __name__ == "__main__":
    unittest.main()
