"""Stage a static little-endian Linux ELF in a local OpenWrt SDK package tree."""
import argparse
import json
from pathlib import Path
import shutil
import struct

MACHINES = {183: ("aarch64", 2), 62: ("x86_64", 2), 40: ("arm", 1)}


def architecture(data):
    if data[:4] != b"\x7fELF" or len(data) < 64 or data[5] != 1:
        raise ValueError("expected little-endian ELF")
    machine = struct.unpack_from("<H", data, 18)[0]
    if machine not in MACHINES or data[4] != MACHINES[machine][1]:
        raise ValueError("unsupported machine or ELF class")
    is64 = data[4] == 2
    table = struct.unpack_from("<Q" if is64 else "<I", data, 32 if is64 else 28)[0]
    size, count = struct.unpack_from("<HH", data, 54 if is64 else 42)
    if not count or size < 4 or table + size * count > len(data):
        raise ValueError("invalid program headers")
    for pos in range(table, table + size * count, size):
        if struct.unpack_from("<I", data, pos)[0] == 3:
            raise ValueError("dynamic interpreter found")
    return MACHINES[machine][0]


def stage(binary, destination):
    root = Path(__file__).resolve().parents[1]
    arch = architecture(binary.read_bytes())
    if destination.exists():
        raise FileExistsError("choose a new SDK package directory")
    shutil.copytree(root / "openwrt/v2rayorbit", destination)
    folder = destination / "stage" / arch
    folder.mkdir(parents=True)
    shutil.copyfile(binary, folder / "v2rayorbit")
    config = json.loads((root / "examples/monitor.json").read_text())
    config["wan_file"] = "/var/run/v2rayorbit/wan"
    (folder.parent / "monitor.json").write_text(json.dumps(config, indent=2) + "\n")
    print("Staged", arch, "at", destination)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    parser.add_argument("destination", type=Path)
    args = parser.parse_args()
    stage(args.binary, args.destination)
