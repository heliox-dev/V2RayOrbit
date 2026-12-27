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
    if key not in {"armv4", "armeb", "mips", "mipsel", "mips64el", "ppcspe"}:
        return target.rust
    spec = json.loads(sp.check_output(["rustc", "-Zunstable-options", "--print",
                                      "target-spec-json", "--target", target.rust]))
    if key in {"armv4", "armeb"}:
        isa = "armv4" if key == "armv4" else "armebv5te"
        spec.update({"env": "musl", "llvm-target": isa + "-unknown-linux-musleabi",
                     "features": "+soft-float,+strict-align", "max-atomic-width": 32})
        if key == "armv4":
            spec["has-thumb-interworking"] = False
    elif key == "ppcspe":
        # LLVM emits the e500 SPE instructions. GCC 14 dropped -mspe.
        # The OpenWrt linker driver uses the board's default soft-float libs.
        spec["pre-link-args"] = {"gnu-cc": ["-m32"]}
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
        if key == "armeb":
            # GCC on big-endian ARM doesn't advertise its 32-bit data model.
            os.environ[f"CFLAGS_{var}"] = "-D__ILP32__=1"
        if key == "armv4":
            # ring runtime-dispatches this one assembly file on NEON only.
            # Keep the actual baseline (including the C fallback) at ARMv4.
            wrapper = work / "arm-linux-gcc"
            wrapper.write_text(f"""#!/bin/sh
case "$*" in
    *x25519-asm-arm.S*) exec "{cc}" "$@" -march=armv7-a ;;
    *) exec "{cc}" "$@" ;;
esac
""")
            wrapper.chmod(0o755)
            os.environ[f"CC_{var}"] = str(wrapper)
        os.environ[f"AR_{var}"] = cc.removesuffix("gcc") + "ar"
        os.environ[f"CARGO_TARGET_{var.upper()}_LINKER"] = cc
        # Rust's static musl target asks for -lunwind. OpenWrt GCC provides
        # the same unwinder ABI in libgcc_eh instead of LLVM libunwind.
        for lib, source in [("unwind", "gcc_eh"), ("c", "c")]:
            archive = sp.check_output([cc, f"-print-file-name=lib{source}.a"], text=True)
            (work / f"lib{lib}.a").symlink_to(Path(archive.strip()).resolve(strict=True))
        # MIPS abicalls need PIC even in a static, non-PIE executable.
        relocation = "pic" if key.startswith("mips") or key == "armeb" else "static"
        flags = (f"-Lnative={work} -Ctarget-feature=+crt-static "
                 f"-Clink-self-contained=no -Crelocation-model={relocation} "
                 "-Clink-arg=-static -Clink-arg=-no-pie -Clink-arg=-Wl,-Bstatic "
                 "-Clink-arg=-lgcc -Clink-arg=-lgcc_eh -Clink-arg=-lc -Clink-arg=-lgcc")
        if key == "armv4":
            flags += " -Clink-arg=-Wl,--fix-v4bx"
            # FA526 lacks Thumb. LLVM cannot assemble the unconditional BX
            # returns in Rust's EABI helpers in ARMv4 mode. Use ARM returns
            # for this build only, then restore the pinned rust-src file.
            sysroot = Path(sp.check_output(["rustc", "--print", "sysroot"], text=True).strip())
            source = sysroot / "lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins/src/arm.rs"
            original = source.read_bytes()
            if b'"bx lr"' not in original:
                raise ValueError("Check compiler-builtins ARMv4 support")
            source.write_bytes(original.replace(b'"bx lr"', b'"mov pc, lr"'))
        if key == "armv4":
            # The ARM vDSO supplied by QEMU assumes a newer instruction set.
            # Use musl's normal clock syscall fallback on the FA526.
            shim = work / "legacy-clock.o"
            sp.run([cc, "-c", "-x", "c", "-", "-o", shim], check=True, text=True,
                   input="void *__wrap___vdsosym(const char *v, const char *n) { return 0; }")
            flags += f" -Clink-arg=-Wl,--wrap=__vdsosym -Clink-arg={shim}"
        if key in {"armv4", "armeb"}:
            flags += " --cfg=libc_unstable_musl_v1_2"
            os.environ["CARGO_PROFILE_RELEASE_LTO"] = "off"
            os.environ["CARGO_PROFILE_RELEASE_OPT_LEVEL"] = "2"
        if key == "armeb":
            flags += " -Ctarget-cpu=xscale"
        # Retain function names for emulator diagnostics until the check passes.
        os.environ["CARGO_PROFILE_RELEASE_STRIP"] = "none"
        os.environ["RUSTFLAGS"] = flags
        try:
            sp.run(["cargo", "build", "--release", "--locked", "--bin", "v2rayorbit",
                    "--target", triple, "-Zbuild-std=std,panic_abort", "-Zjson-target-spec"],
                   check=True)
        finally:
            if key == "armv4":
                source.write_bytes(original)
        exe = Path("target") / name / "release/v2rayorbit"
        headers = sp.check_output(["readelf", "-lW", exe], text=True)
        if "INTERP" in headers or "DYNAMIC" in headers:
            raise ValueError("Expected a fully static executable")
        emulator = [] if key == "x64" else ["qemu-" + target.qemu]
        if key == "ppcspe":
            emulator.extend(["-cpu", "e500v2"])
        if key == "armv4":
            emulator.extend(["-cpu", "sa1100"])
        if key == "armeb":
            emulator.extend(["-cpu", "pxa270"])
        if key.startswith("mips64"):
            emulator.extend(["-cpu", "MIPS64R2-generic"])
        args = [exe, "check", "examples/monitor.json"]
        result = sp.run([*emulator, *args], timeout=45)
        if result.returncode and emulator:
            trace = work / "instructions"
            sp.run([*emulator, "-d", "in_asm,exec,strace,nochain", "-D", trace, *args], timeout=45)
            if trace.is_file():
                lines = []
                with trace.open(errors="replace") as log:
                    for line in log:
                        lines.append(line.strip())
                        if "--- SIG" in line:
                            break
                calls = [line.rsplit("]", 1)[-1].strip() for line in lines if line.startswith("Trace")]
                maps = [line for line in lines if "mmap" in line or "mprotect" in line]
                print("Emulated calls: mappings", " / ".join(maps[-6:])[-590:], flush=True)
                print("Emulated calls:", " / ".join(calls[-14:])[-590:], flush=True)
                print("Last instructions:", " ".join(lines[-15:])[-590:], flush=True)
        result.check_returncode()
        sp.run([cc.removesuffix("gcc") + "strip", exe], check=True)
        sp.run([*emulator, *args], timeout=45, check=True)
        Path("bin").mkdir(exist_ok=True)
        shutil.copyfile(exe, Path("bin") / key)


if __name__ == "__main__":
    build(sys.argv[1])
