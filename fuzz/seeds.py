"""Seed corpus and a dictionary for the `all` fuzz target, from the string and byte literals of the
workspace's sources (its tests' inputs): nothing from a mods folder, nothing committed.

Usage: python3 -I fuzz/seeds.py <repo root> <out dir>
Writes <out>/all/<sha1> seeds, each a family's seed behind its selector byte, and <out>/fuzz.dict.
"""

import gzip
import hashlib
import io
import re
import sys
import zipfile
from pathlib import Path

RAW = re.compile(rb'(b?)r(#*)"(.*?)"\2', re.S)
PLAIN = re.compile(rb'(b?)"((?:[^"\\\n]|\\.)*)"')
ESC = {b"n": b"\n", b"t": b"\t", b"r": b"\r", b"0": b"\0", b"\\": b"\\", b'"': b'"', b"'": b"'"}

# file names the scan tells formats by
NAMES = [
    "s21car.json", "shared/shared.json", "lncar.json", "cars.json", "car.txt", "lines.txt",
    "pack.txt", "opensix-lite.txt", "vicerpf-mod.json", "liste.txt", "package.json",
    "manifest.json", "workshop.json", "installer/car.json", "a.o6mod", "content/a.o6veh",
    "recipe.bin", "a.dat", "patches.txt", "ranges.json", "valet.ini", "valet_lights.txt",
    "valet_glow.txt", "tables/tables.json", "tables/entries.json", "vise.mod.json", "readme.txt",
    "a.delta", "a.vmpatch", "a.bikepack", "pack.json", "rpm.txt", "sound.json", "a.vehicle",
    "a.oasis", "a.s21reg", "a.s21diff", "a.s21psin", "a.s21patch", "a.ctex", "a.ttpf",
    "stream/a.yft", "register.s21reg", "mod.json", "vcs/cars.txt", "a.rpf/a.zmt.vcsadd",
    "rpf/data.rpf", "files/data/a.ttpf", "index.json", "a.glb",
]
MAGICS = [
    b"S21REG01", b"S21PSIN1", b"S21DIFF1", b"S21PTCH1", b"DFX2", b"CZTX", b"RDS5", b"ETPF",
    b"MVP1", b"VRV1", b"AUTOPAK1", b"RIFF", b"WAVE", b"fmt ", b"data", b"PSIN", b"PSO ",
    b"PSCH", b"PMAP", b"STRE", b"CHKS", b"9FPR", b"RSC8", b"RSC7", b"PK\x03\x04", b"MZ",
    b"PE\0\0", b"VCSDLL01", b"VCSCAR01", b"vcs1", b"VCSVIRT\0",
]


# the selector byte of each family: the order of `FAMILIES` in fuzz_targets/all.rs
FAMILIES = ["archive", "folder", "s21", "binary", "text", "audio", "pso", "rpf"]

JSON_EXTS = (".json", ".o6mod", ".o6veh", ".vehicle", ".oasis", ".vmpatch")


def some(x, choices, n):
    """`n` of `choices` for the literal `x`, the same each run."""
    choices = list(choices)
    h = int.from_bytes(hashlib.sha1(x).digest()[:8], "little")
    return {choices[(h >> (8 * i)) % len(choices)] for i in range(n)}


def unescape(b):
    out = bytearray()
    i = 0
    while i < len(b):
        c = b[i:i + 1]
        if c != b"\\":
            out += c
            i += 1
            continue
        n = b[i + 1:i + 2]
        if n in ESC:
            out += ESC[n]
            i += 2
        elif n == b"x":
            out.append(int(b[i + 2:i + 4], 16))
            i += 4
        elif n == b"u":
            end = b.index(b"}", i)
            out += chr(int(b[i + 3:end], 16)).encode()
            i = end + 1
        elif n == b"\n":
            i += 2
            while i < len(b) and b[i:i + 1] in b" \t\n":
                i += 1
        else:
            out += n
            i += 2
    return bytes(out)


def literals(root):
    found = set()
    for path in sorted((root / "crates").rglob("*.rs")):
        if "target" in path.parts:
            continue
        src = path.read_bytes()
        for m in RAW.finditer(src):
            found.add(m.group(3))
        for m in PLAIN.finditer(RAW.sub(b"", src)):
            try:
                found.add(unescape(m.group(2)))
            except (ValueError, IndexError):
                pass
    return sorted(x for x in found if 4 <= len(x) <= 8192)


def is_json(x):
    s = x.lstrip()
    return s[:1] in (b"{", b"[")


def is_ini(x):
    return b"\n" in x and (b"=" in x or x.lstrip()[:1] == b"[")


def one_file(name, body):
    """VI Car Studio's one-file mod (`ModExport.cs`) of one entry: a loader stand-in, the gzipped
    `vcs1` entries, the `.so` trailer."""
    entries = b"vcs1" + len(name).to_bytes(4, "little") + name + bytes(8)
    entries += len(body).to_bytes(8, "little") + body + bytes(4)
    stream = gzip.compress(entries, mtime=0)
    head = b"\x7fELF"
    tail = b"VCSCAR01" + len(head).to_bytes(8, "little") + len(stream).to_bytes(8, "little")
    return head + stream + tail


def main():
    root, out = Path(sys.argv[1]), Path(sys.argv[2])
    lits = literals(root)
    json = [x for x in lits if is_json(x)]
    ini = [x for x in lits if is_ini(x) and not is_json(x)]
    binary = [x for x in lits if any(x.startswith(m) for m in MAGICS)]
    seeds = {t: set() for t in FAMILIES}
    for x in json:
        for pick in some(x, range(16), 3):
            seeds["text"].add(bytes([pick]) + x)
        for pick in (7, 8):
            seeds["s21"].add(bytes([pick]) + x)
        seeds["pso"].add(bytes([6]) + x)
    for x in ini:
        for pick in some(x, (0, 1, 7, 10, 12, 13, 14), 2):
            seeds["text"].add(bytes([pick]) + x)
    for x in binary:
        for pick in some(x, range(9), 3):
            seeds["s21"].add(bytes([pick]) + x)
        for pick in some(x, range(10), 3):
            seeds["binary"].add(bytes([pick]) + x)
        for pick in some(x, range(8), 3):
            seeds["pso"].add(bytes([pick]) + x)
        seeds["audio"].add(len(x).to_bytes(2, "little") + x + x)
    for m in MAGICS:
        for pick in range(10):
            seeds["binary"].add(bytes([pick]) + m + bytes(60))
        for pick in range(9):
            seeds["s21"].add(bytes([pick]) + m + bytes(60))
        for pick in range(8):
            seeds["pso"].add(bytes([pick]) + m + bytes(60))
    # an RPF9 header: a TOC of just the header, then empty
    head = bytearray(0x40)
    head[:4] = b"9FPR"
    head[4:8] = (0x40).to_bytes(4, "little")
    head[8:12] = (0x40).to_bytes(4, "little")
    seeds["rpf"].add(bytes(head))
    seeds["audio"].add(bytes(2))
    # folders: each text file under each name it may be read as, one file a seed
    json_names = [n for n in NAMES if n.endswith(JSON_EXTS)]
    other_names = [n for n in NAMES if not n.endswith(JSON_EXTS)]
    for x in json + ini + binary:
        names = json_names if is_json(x) else other_names
        for name in some(x, names, 2):
            seeds["folder"].add(name.encode() + b"\n" + x)
    # archives: a folder seed as a stored and a deflated zip
    for i, s in enumerate(sorted(seeds["folder"])):
        if i % 4:
            continue
        name, _, body = s.partition(b"\n")
        for method in (zipfile.ZIP_STORED, zipfile.ZIP_DEFLATED):
            buf = io.BytesIO()
            with zipfile.ZipFile(buf, "w", method) as z:
                z.writestr("car/" + name.decode(), body)
            seeds["archive"].add(buf.getvalue())
        seeds["archive"].add(one_file(b"mod/" + name, body))
    d = out / "all"
    d.mkdir(parents=True, exist_ok=True)
    for family, items in seeds.items():
        pick = bytes([FAMILIES.index(family)])
        for s in items:
            (d / hashlib.sha1(pick + s).hexdigest()).write_bytes(pick + s)
    words = set(MAGICS) | {n.encode().rsplit(b"/", 1)[-1] for n in NAMES}
    for x in json:
        words |= set(re.findall(rb'"([A-Za-z_][A-Za-z0-9_]{1,30})"\s*:', x))
    with open(out / "fuzz.dict", "w") as f:
        for w in sorted(words):
            f.write('"' + "".join(f"\\x{b:02x}" for b in w) + '"\n')
    for family, items in seeds.items():
        print(family, len(items))


main()
