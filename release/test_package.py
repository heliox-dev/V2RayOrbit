import io
import json
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch

import package as pkg


class ReleaseTests(unittest.TestCase):
    def test_versions(self):
        self.assertEqual(pkg.versions("2.0.0"), ("2.0.0-1", "2.0.0-r1"))
        self.assertEqual(pkg.versions("2.0.0-rc.3"), ("2.0.0~rc3-1", "2.0.0_rc3-r1"))
        with self.assertRaises(ValueError):
            pkg.versions("latest")

    def test_no_overlapping_architectures(self):
        self.assertEqual(len(pkg.ARCHES), sum(len(t.arches.split()) for t in pkg.TARGETS.values()))
        self.assertFalse(pkg.UNAVAILABLE.intersection(pkg.ARCHES))
        for t in pkg.TARGETS.values():
            self.assertRegex(t.sha256, "^[0-9a-f]{64}$")

    @patch("package.subprocess.check_output")
    def test_feeds(self, read):
        branches = "17.01 18.06 19.07 21.02 22.03 23.05 24.10 25.12 26.10".split()
        index = "".join(f'href="packages-{b}/"' for b in branches)
        read.side_effect = [index] + ['href="../" href="x86_64/"'] * 10
        feeds = pkg.feeds()
        self.assertEqual(feeds["24.10"], ("ipk", ["x86_64"]))
        for branch in ("25.12", "26.10", "snapshot"):
            self.assertEqual(feeds[branch], ("apk", ["x86_64"]))
        read.side_effect = [index, 'href="x86_64/" href="newcpu/"']
        with self.assertRaisesRegex(ValueError, "newcpu"):
            pkg.feeds()

    def test_apk_scripts(self):
        scripts = pkg.apk_scripts()
        self.assertEqual(set(scripts), {"post-install", "post-upgrade", "pre-deinstall", "post-deinstall"})
        self.assertIn("PKG_UPGRADE=1", scripts["post-upgrade"])
        self.assertNotIn("PKG_UPGRADE", scripts["post-install"])

    def test_ipk(self):
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / "monitor.ipk"
            pkg.ipk(path, "i386_pentium4", "1.2.3-1", pkg.payload(b"binary"))
            with tarfile.open(path) as outer:
                self.assertEqual(outer.extractfile("./debian-binary").read(), b"2.0\n")
                def archive(name):
                    return tarfile.open(fileobj=io.BytesIO(outer.extractfile("./" + name).read()))
                with archive("control.tar.gz") as ctl:
                    self.assertIn(b"Architecture: i386_pentium4", ctl.extractfile("./control").read())
                    self.assertIn(b"sse2", ctl.extractfile("./preinst").read())
                    self.assertEqual(ctl.extractfile("./conffiles").read().decode(), pkg.CONFIGS)
                    self.assertIn(b"default_postinst", ctl.extractfile("./postinst").read())
                    self.assertIn(b"rpcd reload", ctl.extractfile("./postinst-pkg").read())
                    self.assertEqual(ctl.getmember("./prerm").mode, 0o755)
                with archive("data.tar.gz") as data:
                    names = data.getnames()
                    for file in filter(tarfile.TarInfo.isfile, data.getmembers()):
                        parent = file.name.rpartition("/")[0]
                        self.assertLess(names.index(parent), names.index(file.name))
                    self.assertEqual(data.extractfile("./usr/bin/v2rayorbit").read(), b"binary")
                    self.assertEqual(data.getmember("./etc/init.d/v2rayorbit").mode, 0o755)
                    self.assertIn(b"enabled '0'", data.extractfile("./etc/config/v2rayorbit").read())
                    config = json.load(data.extractfile("./etc/v2rayorbit.json"))
                    self.assertEqual(config["wan_file"], "/var/run/v2rayorbit/wan")
