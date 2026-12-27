#!/usr/bin/env python3
"""Makes the update that the phone app brings to the Car Thing. app/src/update.rs says what is in it.

  update.py --rootfs DIR --boot DIR --version V --key update.pem --out DIR [--base LIST.gz]...

It also writes update-base.list.gz: what this version and all of those have in common. That one list is enough as the
--base of the next version.

Run it as root on the folders that 50-rootfs.sh and 60-image.sh made. --base is the list of an earlier version
(car-V.list.gz, written here each time): files that all of them have already are named but not packed. An
update works on any version whose list was given, and on later ones. With no --base everything is packed.
"""
import argparse, gzip, hashlib, json, os, pathlib, stat, struct, subprocess, tempfile

LAYOUT = 3
SKIP = {"lost+found"}


def walk(top, plain):
    top = pathlib.Path(top)
    out = []
    def go(d):
        for e in sorted(os.scandir(d), key=lambda e: e.name):
            p = os.path.relpath(e.path, top)
            if p in SKIP: continue
            s = e.stat(follow_symlinks=False)
            i = {"p": p, "m": 0 if plain else stat.S_IMODE(s.st_mode), "o": [0, 0] if plain else [s.st_uid, s.st_gid]}
            if e.is_symlink(): out.append({**i, "t": "l", "m": 0, "to": os.readlink(e.path)})
            elif e.is_dir(follow_symlinks=False): out.append({**i, "t": "d"}); go(e.path)
            elif e.is_file(follow_symlinks=False):
                i |= {"t": "f", "s": s.st_size, "h": hashlib.sha256(pathlib.Path(e.path).read_bytes()).hexdigest()}
                if "security.capability" in os.listxattr(e.path): i["c"] = os.getxattr(e.path, "security.capability").hex()
                out.append(i)
            else: raise SystemExit(f"{p}: neither a file, a folder nor a link")
    go(top)
    return out


a = argparse.ArgumentParser()
for n in ("rootfs", "boot", "version", "key", "out"): a.add_argument("--" + n, required=True)
a.add_argument("--base", action="append", default=[])
a = a.parse_args()
out = pathlib.Path(a.out); out.mkdir(parents=True, exist_ok=True)
root, boot = walk(os.path.realpath(a.rootfs), False), walk(a.boot, True)
(out / f"car-{a.version}.list.gz").write_bytes(gzip.compress(json.dumps({"version": a.version, "root": root, "boot": boot}, separators=(",", ":")).encode(), 9, mtime=0))

# what every earlier version holds at the same place needs no packing
have = {"root": None, "boot": None}
for b in a.base:
    old = json.loads(gzip.decompress(pathlib.Path(b).read_bytes()))
    for part in have:
        s = {(e["p"], e.get("h"), e.get("c")) for e in old[part] if e["t"] == "f"}
        have[part] = s if have[part] is None else have[part] & s
at, packed, names = 0, {}, []
with tempfile.TemporaryFile() as body:
    for part, top, entries in (("root", os.path.realpath(a.rootfs), root), ("boot", a.boot, boot)):
        for e in entries:
            if e["t"] != "f" or (have[part] and (e["p"], e["h"], e.get("c")) in have[part]): continue
            if e["h"] not in packed:
                z = gzip.compress(pathlib.Path(top, e["p"]).read_bytes(), 9, mtime=0)
                body.write(z); packed[e["h"]] = (at, len(z)); at += len(z); names.append((len(z), part + "/" + e["p"]))
            e["at"], e["z"] = packed[e["h"]]
    files = gzip.compress(json.dumps({"version": a.version, "layout": LAYOUT, "size": at, "root": root, "boot": boot}, separators=(",", ":")).encode(), 9, mtime=0)
    with tempfile.NamedTemporaryFile() as f:
        f.write(files); f.flush()
        sign = subprocess.run(["openssl", "pkeyutl", "-sign", "-rawin", "-inkey", a.key, "-in", f.name], check=True, capture_output=True).stdout
    pub = subprocess.run(["openssl", "pkey", "-in", a.key, "-pubout", "-outform", "DER"], check=True, capture_output=True).stdout[-32:].hex()
    if pub != (pathlib.Path(__file__).parent.parent / "os/update-key.pub").read_text().strip(): raise SystemExit("this is not the key that Car Things trust")
    with open(out / "car.update", "wb") as f:
        f.write(b"TRUPDATE1\n" + struct.pack("<I", len(files)) + sign + files)
        body.seek(0)
        while b := body.read(4 << 20): f.write(b)
size = (out / "car.update").stat().st_size
(out / "car.json").write_text(json.dumps({"version": a.version, "layout": LAYOUT, "size": size}))
for n, p in sorted(names, reverse=True)[:12]: print(f"{n / 1e6:8.2f} MB  {p}")
common = {part: [{k: e[k] for k in ("p", "t", "h", "c") if k in e} for e in entries if e["t"] == "f" and (have[part] is None or (e["p"], e["h"], e.get("c")) in have[part])] for part, entries in (("root", root), ("boot", boot))}
(out / "update-base.list.gz").write_bytes(gzip.compress(json.dumps({"version": f"up to {a.version}", **common}, separators=(",", ":")).encode(), 9, mtime=0))
print(f"{len(names)} files packed, {size / 1e6:.1f} MB in all")
