"""Compile once per baseline with the matching OpenWrt musl toolchain."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess as sp
import sys
import tempfile

from targets import TARGETS


def compiler(target, work):
    version = "25.12.1"
    suffix = "_eabi" if target.board.split("/")[0] in {"mxs", "bcm27xx", "gemini"} else ""
    board = target.board.replace("/", "-")
    archive = f"openwrt-toolchain-{version}-{board}_gcc-14.3.0_musl{suffix}.Linux-x86_64.tar.zst"
    url = f"https://downloads.openwrt.org/releases/{version}/targets/{target.board}/{archive}"
    path = work / archive
    sp.run(["curl", "-fsSL", "--retry", "4", url, "-o", path], check=True)
    if hashlib.sha256(path.read_bytes()).hexdigest() != target.sha256:
        raise ValueError(f"Bad toolchain checksum for {archive}")
    sp.run(["tar", "-xf", path, "-C", work], check=True)
    (cc,) = work.glob("*/toolchain-*/bin/*-openwrt-linux-musl*-gcc")
    os.environ["STAGING_DIR"] = str(cc.parents[2])
    return str(cc)


def rust_target(key, target, work):
    # Rust ships newer ISA defaults for these targets. Rebuild std as well
    # as the application for the older CPU and the toolchain's float ABI.
    if key not in {"armv4", "armeb", "mips", "mipsel", "mips64el"}:
        return target.rust
    spec = json.loads(sp.check_output(["rustc", "-Zunstable-options", "--print",
                                      "target-spec-json", "--target", target.rust]))
    if key in {"armv4", "armeb"}:
        isa = "armv4" if key == "armv4" else "armebv5te"
        spec.update({"env": "musl", "llvm-target": isa + "-unknown-linux-musleabi",
                     "features": "+soft-float,+strict-align", "max-atomic-width": 32})
    elif key == "mips64el":
        spec["features"] = "+mips64r2,+soft-float,+xgot"
    else:
        spec.update(cpu="mips32", features="+mips32,+soft-float")
    path = work / (target.rust.replace("gnueabi", "musleabi") + ".json")
    path.write_text(json.dumps(spec))
    return str(path)


def build(key):
    target = TARGETS[key]
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        cc = compiler(target, work)
        triple = rust_target(key, target, work)
        name = Path(triple).stem
        var = name.replace("-", "_")
        os.environ[f"CC_{var}"] = cc
        os.environ[f"AR_{var}"] = cc.removesuffix("gcc") + "ar"
        os.environ[f"CARGO_TARGET_{var.upper()}_LINKER"] = cc
        os.environ["RUSTFLAGS"] = ("-Ctarget-feature=+crt-static -Clink-self-contained=no "
                                   "-Crelocation-model=static -Clink-arg=-static")
        sp.run(["cargo", "build", "--release", "--locked", "--bin", "v2rayorbit",
                "--target", triple, "-Zbuild-std=std,panic_abort", "-Zjson-target-spec"],
               check=True)
        exe = Path("target") / name / "release/v2rayorbit"
        headers = sp.check_output(["readelf", "-lW", exe], text=True)
        if "INTERP" in headers or "DYNAMIC" in headers:
            raise ValueError("Expected a fully static executable")
        emulator = [] if key == "x64" else ["qemu-" + target.qemu]
        if key == "ppcspe":
            emulator.extend(["-cpu", "e500v2"])
        sp.run([*emulator, exe, "check", "examples/monitor.json"], timeout=45, check=True)
        Path("bin").mkdir(exist_ok=True)
        shutil.copyfile(exe, Path("bin") / key)


if __name__ == "__main__":
    build(sys.argv[1])
