"""Exercise apk-tools v3 inside the packaging container."""
from pathlib import Path
import tempfile

import package


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        for arch in ("i386_pentium-mmx", "arm_arm1176jzf-s_vfp", "x86_64"):
            package.apk(Path(work) / f"{arch}.apk", arch, package.versions(package.version())[1],
                        package.payload(b"packaging test fixture"))
