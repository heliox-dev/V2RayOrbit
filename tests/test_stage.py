"""Tests for the SDK staging boundary (Python standard library)."""
import importlib.util
import json
from pathlib import Path
import struct
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("stage", ROOT / "scripts/stage.py")
stage = importlib.util.module_from_spec(spec)
spec.loader.exec_module(stage)


def header(machine, width=2, interpreter=False):
    data = bytearray(128)
    data[:6] = b"\x7fELF" + bytes([width, 1])
    struct.pack_into("<H", data, 18, machine)
    if width == 2:
        struct.pack_into("<Q", data, 32, 64)
        struct.pack_into("<HH", data, 54, 56, 1)
    else:
        struct.pack_into("<I", data, 28, 64)
        struct.pack_into("<HH", data, 42, 32, 1)
    struct.pack_into("<I", data, 64, 3 if interpreter else 1)
    return data


class PackageTests(unittest.TestCase):
    def test_supported_machines(self):
        for machine, width, arch in [(183, 2, "aarch64"), (40, 1, "arm"), (62, 2, "x86_64")]:
            self.assertEqual(stage.architecture(header(machine, width)), arch)

    def test_reject_bad_inputs(self):
        for data in [b"MZ", header(183)[:70], header(183, 1), header(62, interpreter=True), header(8)]:
            with self.assertRaises(ValueError):
                stage.architecture(data)

    def test_stage_disabled_and_never_overwrite(self):
        with tempfile.TemporaryDirectory() as work:
            exe, package = Path(work) / "monitor", Path(work) / "pkg"
            exe.write_bytes(header(183))
            stage.stage(exe, package)
            self.assertIn("option enabled '0'", (package / "files/config").read_text())
            self.assertEqual((package / "stage/aarch64/v2rayorbit").read_bytes(), exe.read_bytes())
            data = json.loads((package / "stage/monitor.json").read_text())
            self.assertEqual(data["wan_file"], "/var/run/v2rayorbit/wan")
            with self.assertRaises(FileExistsError):
                stage.stage(exe, package)


if __name__ == "__main__":
    unittest.main()
