"""One static executable per CPU baseline. Never infer an ABI from a new feed name."""
from typing import NamedTuple


class Target(NamedTuple):
    rust: str
    board: str
    sha256: str
    qemu: str
    arches: str


TARGETS = {
    "x64": Target("x86_64-unknown-linux-musl", "x86/64",
        "5800b76aba34f017217ccf133a0c5b94234314b39071e2f9a187cce4481a4e20",
        "x86_64", "x86_64"),
    "x86": Target("i686-unknown-linux-musl", "x86/generic",
        "a67bbf6c81a5d7bf4e347ea651b45b351973b3925206d5daa633b58d2c5c0a81",
        "i386", "i386_pentium4 i386_pentium-mmx i386_pentium i386_geode i386_i486"),
    "arm64": Target("aarch64-unknown-linux-musl", "armsr/armv8",
        "e4271328a15dff8faffc0953c4727148181fd8a64c4248324fccd757065d6090",
        "aarch64", "aarch64_armv8-a aarch64_generic aarch64_cortex-a53 "
        "aarch64_cortex-a72 aarch64_cortex-a76"),
    "armhf": Target("arm-unknown-linux-musleabihf", "bcm27xx/bcm2708",
        "8d8199bd784d1e0aa02d943a92797dac121aee2756d048fb6d1a2610e740b76d",
        "arm", "arm_arm1176jzf-s_vfp arm_mpcore_vfp arm_cortex-a5_neon-vfpv4 "
        "arm_cortex-a5_vfpv4 arm_cortex-a7_neon-vfpv4 arm_cortex-a7_vfpv4 "
        "arm_cortex-a8_neon arm_cortex-a8_vfpv3 arm_cortex-a9_neon "
        "arm_cortex-a9_vfpv3 arm_cortex-a9_vfpv3-d16 arm_cortex-a15_neon-vfpv4 "
        "arm_cortex-a53_neon-vfpv4"),
    "armv5": Target("armv5te-unknown-linux-musleabi", "mxs/generic",
        "0553d83b1d106da642d6c35293bd1692abbca568cbf0821c30b0d3db9778fbef",
        "arm", "arm_arm926ej-s arm_xscale arm_mpcore arm_cortex-a5 arm_cortex-a7 arm_cortex-a9"),
    "armv4": Target("armv4t-unknown-linux-gnueabi", "gemini/generic",
        "5ddf2405b35b649bbbb9ddd933926420d3759d64409ea8ac614e2ddb1bed1466",
        "arm", "arm_fa526"),
    "armeb": Target("armeb-unknown-linux-gnueabi", "ixp4xx/generic",
        "75d25c72266369d0e51ddf3e7510438aa1d36c7c3935b335e89a4d03dcb15c8d",
        "armeb", "armeb_xscale"),
    "mips": Target("mips-unknown-linux-musl", "bmips/bcm6328",
        "be512fd0640a7b9009430a197cccf13bd21a760dddd806707b58092ae0b49b50",
        "mips", "mips_mips32 mips_24kc mips_4kec"),
    "mipsel": Target("mipsel-unknown-linux-musl", "bcm47xx/legacy",
        "8be977d1923850f4345efee0c81cb68ba9bf81bf35da732c4fb98525d8379781",
        "mipsel", "mipsel_mips32 mipsel_24kc mipsel_24kc_24kf mipsel_74kc"),
    "mips64": Target("mips64-openwrt-linux-musl", "malta/be64",
        "c73353571f55d639bff6ca5fd027ac4e7d482dd31ed3cefc1c3b6f4063f30013",
        "mips64", "mips64_mips64r2 mips64_octeon mips64_octeonplus"),
    "mips64el": Target("mips64el-unknown-linux-muslabi64", "malta/le64",
        "b62912a01ac3ec59b4bcd518a9af817bcd65492544e730c9273a7482fce8690f",
        "mips64el", "mips64el_mips64r2"),
    "ppc": Target("powerpc-unknown-linux-musl", "apm821xx/nand",
        "a7825277d6f564c8878db7e15ffb44ccf8e91b33d92aed76d7b2786f0a7d821b",
        "ppc", "powerpc_464fp"),
    "ppcspe": Target("powerpc-unknown-linux-muslspe", "mpc85xx/p1010",
        "47e12f6299725e18ba399651a09d07755a6cf4cfb2c0a045a88dbe1b83222345",
        "ppc", "powerpc_8540 powerpc_8548"),
    "ppc64": Target("powerpc64-unknown-linux-musl", "qoriq/generic",
        "3c6d9348f80392d4412d2118d96f1e9ae4410de30f57e10414438ecda4eebf5b",
        "ppc64", "powerpc64_e5500"),
    "riscv64": Target("riscv64gc-unknown-linux-musl", "d1/generic",
        "60958d915142d9b6fe2107ae958a95c8de2ef3cf58ff2e86fd5edd319c942276",
        "riscv64", "riscv64_generic riscv64_riscv64"),
    "loong64": Target("loongarch64-unknown-linux-musl", "loongarch64/generic",
        "470e6f84b3450222aa246ebc63a29f2ec73829f9e908543ae3144ce0d2c5607c",
        "loongarch64", "loongarch64_generic"),
}
ARCHES = {arch: key for key, t in TARGETS.items() for arch in t.arches.split()}
UNAVAILABLE = {"arc_arc700", "arc_archs"}  # No Rust Linux target for ARC.
WINDOWS = {"x64": "x86_64", "x86": "i686", "arm64": "aarch64"}
