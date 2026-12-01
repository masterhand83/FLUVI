"""Inspect native user archives without using packaging code to derive expectations."""

from pathlib import Path
import os
import tarfile
import tempfile
import unittest
import zipfile

from package_native import package_native


class NativePackages(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.licenses = self.root / "licenses"
        self.licenses.mkdir()
        (self.licenses / "LICENSE").write_text("test license")

    @unittest.skipIf(os.name == "nt", "Unix executable modes require a native Unix host")
    def test_ubuntu_archive_has_executable_icon_and_licenses(self):
        executable = self.root / "ca-app"
        # Independent ELF64 x86-64 header fixture.
        executable.write_bytes(b"\x7fELF\x02\x01" + bytes(12) + b"\x3e\x00" + bytes(44))
        executable.chmod(0o755)
        archive = package_native(executable, self.root / "out", "linux-x64", "0.1.0", self.licenses)
        self.assertEqual(archive.name, "FLUVI-v2-0.1.0-linux-x64.tar.gz")
        with tarfile.open(archive) as source:
            names = set(source.getnames())
            prefix = "FLUVI-v2-0.1.0-linux-x64"
            self.assertIn(f"{prefix}/ca-app", names)
            self.assertIn(f"{prefix}/licenses/LICENSE", names)
            self.assertIn(f"{prefix}/fluvi.png", names)
            self.assertEqual(source.extractfile(f"{prefix}/ca-app").read(), executable.read_bytes())
            self.assertTrue(source.getmember(f"{prefix}/ca-app").mode & 0o111)

    def test_windows_portable_exe_retains_native_code_and_embedded_licenses(self):
        executable = self.root / "ca-app.exe"
        header = bytearray(256)
        header[:2] = b"MZ"
        header[60:64] = (128).to_bytes(4, "little")
        header[128:134] = b"PE\x00\x00\x64\x86"
        executable.write_bytes(header)
        # Cargo registry license files can retain epoch timestamps after copy2.
        os.utime(executable, (0, 0))
        os.utime(self.licenses / "LICENSE", (0, 0))
        archive = package_native(executable, self.root / "out", "windows-x64", "0.1.0", self.licenses)
        self.assertEqual(archive.name, "FLUVI-v2-0.1.0-windows-x64-portable.exe")
        self.assertEqual(list((self.root / "out").iterdir()), [archive])
        self.assertEqual(archive.read_bytes()[:len(header)], executable.read_bytes())
        with zipfile.ZipFile(archive) as source:
            names = set(source.namelist())
            self.assertEqual(names, {"licenses/LICENSE"})
            self.assertEqual(source.read("licenses/LICENSE"), b"test license")
            self.assertEqual(source.getinfo("licenses/LICENSE").date_time,
                             (1980, 1, 1, 0, 0, 0))

    def test_wrong_executable_architecture_is_rejected(self):
        executable = self.root / "ca-app"
        executable.write_bytes(b"\x7fELF\x02\x01" + bytes(12) + b"\xb7\x00" + bytes(44))
        with self.assertRaisesRegex(ValueError, "architecture"):
            package_native(executable, self.root / "out", "linux-x64", "0.1.0", self.licenses)


if __name__ == "__main__":
    unittest.main()
