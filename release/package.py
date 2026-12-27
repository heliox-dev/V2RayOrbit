"""Package the verified binaries. Run from the repository root with Python 3.11+."""
import hashlib
import io
import json
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import zipfile

from targets import ARCHES, TARGETS, UNAVAILABLE, WINDOWS

NAME = "v2rayorbit"
FILES = Path("openwrt/v2rayorbit/files")
CONFIGS = "/etc/config/v2rayorbit\n/etc/v2rayorbit.json\n"
DEPS = "xray-core rpcd jsonfilter"
DESCRIPTION = "Read-only Xray route health monitor"
# Match the scripts that the OpenWrt SDK generates for the recipe in openwrt/v2rayorbit.
SETUP = """[ "${IPKG_NO_SCRIPT}" = "1" ] && exit 0
[ -s ${IPKG_INSTROOT}/lib/functions.sh ] || exit 0
. ${IPKG_INSTROOT}/lib/functions.sh
"""
RPCD = '[ -n "${IPKG_INSTROOT}" ] || /etc/init.d/rpcd reload || :\n'
DIST = Path("dist")
BIN = Path("bin")


def version():
    return tomllib.loads(Path("Cargo.toml").read_text())["package"]["version"]


def versions(v):
    # Both package managers sort prereleases before the final release.
    match = re.fullmatch(r"(\d+\.\d+\.\d+)(?:-(alpha|beta|rc)\.?(\d*))?", v)
    if not match:
        raise ValueError(f"Unmapped package version {v}")
    base, phase, seq = match.groups()
    suffix = (phase or "") + (seq or "")
    return (base + ("~" + suffix if phase else "") + "-1",
            base + ("_" + suffix if phase else "") + "-r1")


def directories(path):
    html = subprocess.check_output(["curl", "--retry", "4", "-fsSL",
                                    "https://downloads.openwrt.org/" + path], text=True)
    return set(re.findall(r'href="([a-z0-9][a-z0-9_.+-]*)/"', html))


def feeds():
    branches = sorted(d.removeprefix("packages-") for d in directories("releases/")
                      if re.fullmatch(r"packages-\d+\.\d+", d))
    if not {"17.01", "18.06", "19.07", "21.02", "22.03", "23.05", "24.10", "25.12"} <= set(branches):
        raise ValueError("Incomplete OpenWrt release index")
    result = {}
    for branch in [*branches, "snapshot"]:
        snapshot = branch == "snapshot"
        path = "snapshots/packages/" if snapshot else f"releases/packages-{branch}/"
        fmt = "apk" if snapshot or tuple(map(int, branch.split("."))) >= (25, 12) else "ipk"
        arches = directories(path)
        if "x86_64" not in arches or arches - ARCHES.keys() - UNAVAILABLE:
            raise ValueError(f"Check {branch} feed, unmapped: {arches - ARCHES.keys() - UNAVAILABLE}")
        result[branch] = (fmt, sorted(arches))
    return result


def payload(binary):
    config = json.loads(Path("examples/monitor.json").read_text())
    config["wan_file"] = "/var/run/v2rayorbit/wan"
    return {
        "usr/bin/v2rayorbit": (binary, 0o755),
        "etc/init.d/v2rayorbit": ((FILES / "init").read_bytes(), 0o755),
        "etc/config/v2rayorbit": ((FILES / "config").read_bytes(), 0o644),
        "etc/v2rayorbit.json": ((json.dumps(config, indent=2) + "\n").encode(), 0o644),
        "etc/hotplug.d/iface/96-v2rayorbit": ((FILES / "iface").read_bytes(), 0o644),
        "usr/libexec/rpcd/v2rayorbit": ((FILES / "rpc").read_bytes(), 0o755),
    }


def ipk_scripts():
    return {"postinst": "#!/bin/sh\n" + SETUP + "default_postinst $0 $@\n",
            "postinst-pkg": "#!/bin/sh\n" + RPCD,
            "prerm": "#!/bin/sh\n" + SETUP + "default_prerm $0 $@\n",
            "postrm": "#!/bin/sh\n" + RPCD}


def apk_scripts():
    setup = SETUP + f'export root="${{IPKG_INSTROOT}}"\nexport pkgname="{NAME}"\n'
    install = setup + "default_postinst\n" + RPCD
    return {"post-install": "#!/bin/sh\n" + install,
            "post-upgrade": "#!/bin/sh\nexport PKG_UPGRADE=1\n" + install,
            "pre-deinstall": "#!/bin/sh\n" + setup + "default_prerm\n",
            "post-deinstall": "#!/bin/sh\n" + RPCD}


def tar(files):
    stream = io.BytesIO()
    with tarfile.open(fileobj=stream, mode="w:gz", format=tarfile.GNU_FORMAT) as archive:
        # opkg does not create a missing parent directory without its own entry.
        parents = {str(p) for name in files for p in PurePosixPath(name).parents} - {"."}
        for name in sorted(parents):
            entry = tarfile.TarInfo(f"./{name}/")
            entry.mode, entry.type = 0o755, tarfile.DIRTYPE
            archive.addfile(entry)
        for name, (data, mode) in files.items():
            entry = tarfile.TarInfo("./" + name)
            entry.mode, entry.size = mode, len(data)
            archive.addfile(entry, io.BytesIO(data))
    return stream.getvalue()


def ipk(path, arch, v, files):
    control = (f"Package: {NAME}\nVersion: {v}\nArchitecture: {arch}\n"
               f"Depends: {', '.join(DEPS.split())}\nSection: net\nPriority: optional\n"
               f"Installed-Size: {sum(len(data) for data, _ in files.values())}\n"
               f"Maintainer: V2RayOrbit contributors\nLicense: Apache-2.0\nDescription: {DESCRIPTION}\n")
    scripts = {"control": (control.encode(), 0o644), "conffiles": (CONFIGS.encode(), 0o644)}
    scripts |= {name: (text.encode(), 0o755) for name, text in ipk_scripts().items()}
    if arch.startswith("i386_"):
        scripts["preinst"] = (Path("release/sse2").read_bytes(), 0o755)
    path.write_bytes(tar({"debian-binary": (b"2.0\n", 0o644),
                          "control.tar.gz": (tar(scripts), 0o644),
                          "data.tar.gz": (tar(files), 0o644)}))


def apk(path, arch, v, files):
    with tempfile.TemporaryDirectory() as tmp, tempfile.TemporaryDirectory() as hooks:
        root = Path(tmp)
        for name, (content, mode) in files.items():
            file = root / name
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_bytes(content)
            file.chmod(mode)
        conf = root / "lib/apk/packages/v2rayorbit.conffiles"
        conf.parent.mkdir(parents=True)
        conf.write_text(CONFIGS)
        # OpenWrt's default scripts find the init script through this list.
        conf.with_suffix(".list").write_text("".join(f"/{name}\n" for name in sorted(files)))
        conf.with_suffix(".conffiles_static").write_text("".join(
            f"{name} {hashlib.sha256(files[name[1:]][0]).hexdigest()}\n"
            for name in CONFIGS.splitlines()))
        args = ["apk", "mkpkg", "--info", f"name:{NAME}", "--info", f"version:{v}",
                "--info", f"arch:{arch}", "--info", f"description:{DESCRIPTION}",
                "--info", "license:Apache-2.0", "--info", f"depends:{DEPS}",
                "--files", tmp, "--output", str(path)]
        for name, text in apk_scripts().items():
            script = Path(hooks) / name
            script.write_text(text)
            script.chmod(0o755)
            args.extend(["--script", f"{name}:{script}"])
        if arch.startswith("i386_"):
            args.extend(["--script", "pre-install:release/sse2", "--script", "pre-upgrade:release/sse2"])
        subprocess.run(args, check=True)
        subprocess.run(["apk", "--allow-untrusted", "verify", path], check=True)


def windows(v):
    machines = {"x64": 0x8664, "x86": 0x14c, "arm64": 0xaa64}
    for arch in WINDOWS:
        exe = (BIN / f"windows-{arch}.exe").read_bytes()
        offset = int.from_bytes(exe[60:64], "little")
        if exe[:2] != b"MZ" or exe[offset:offset+6] != b"PE\0\0" + machines[arch].to_bytes(2, "little"):
            raise ValueError(f"Wrong Windows machine type for {arch}")
        with zipfile.ZipFile(DIST / f"V2RayOrbit-{v}-windows-{arch}.zip", "w", zipfile.ZIP_DEFLATED) as z:
            z.writestr("v2rayorbit.exe", exe)
            for name in ("examples/monitor.json", "README.md", "LICENSE", "SECURITY.md",
                         "docs/openwrt.md", "docs/releases.md", "docs/verification.md"):
                z.write(name)


def package():
    v = version()
    ipk_v, apk_v = versions(v)
    # Build from the reviewed snapshot. feeds() remains the explicit refresh path.
    index = json.loads(Path("release/feeds.json").read_text())
    DIST.mkdir()
    windows(v)
    built = {}
    rows = ["# OpenWrt packages", "",
            "Match the package architecture exactly. All i386 packages require SSE2.",
            "These are unsigned packages. Verify SHA256SUMS before local installation.",
            "Requires Xray, rpcd and jsonfilter. Physical devices have not been verified.", "",
            "| Branch | Architecture | File or limitation |", "|---|---|---|"]
    for branch, (fmt, arches) in index.items():
        for arch in arches:
            if arch in UNAVAILABLE:
                result = "Unavailable (no Rust Linux target for ARC)"
            else:
                key = (arch, fmt)
                if key not in built:
                    data = (BIN / ARCHES[arch]).read_bytes()
                    if not data.startswith(b"\x7fELF"):
                        raise ValueError(f"Missing ELF for {arch}")
                    if fmt == "ipk":
                        path = DIST / f"{NAME}_{ipk_v.replace('~', '-')}_{arch}.ipk"
                        ipk(path, arch, ipk_v, payload(data))
                    else:
                        path = DIST / f"{NAME}-{arch}-{apk_v}.apk"
                        apk(path, arch, apk_v, payload(data))
                    built[key] = path.name
                result = built[key]
            rows.append(f"| {branch} | {arch} | {result} |")
    if set(ARCHES.values()) != set(TARGETS) or {a for a, _ in built} != set(ARCHES):
        raise ValueError("Feed coverage changed. Review the CPU matrix.")
    (DIST / "OpenWrt.md").write_text("\n".join(rows) + "\n")
    sums = "".join(f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n"
                   for p in sorted(DIST.iterdir()))
    (DIST / "SHA256SUMS.txt").write_text(sums)
    print(f"Built {len(built)} packages across {len(index)} feeds and {len(WINDOWS)} Windows ZIPs")


if __name__ == "__main__":
    if len(sys.argv) > 1:
        versions(version())
        if sys.argv[1] not in {version(), "v" + version()}:
            sys.exit("Tag must match Cargo.toml, optionally prefixed with v")
    else:
        package()
