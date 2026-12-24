#!/usr/bin/env python3
"""Keeps Spotify app IDs and tokens out of everything public.

  check_ids.py                every file git tracks or has staged
  check_ids.py --history      every version of every file ever committed
  check_ids.py --zip FILE     a flashable ZIP: its Client ID must be blank
  check_ids.py --release FILE a ZIP about to be published: also refuses personal builds and
                              files that are not ours to publish

Prints where the problem is, never the value. Exit status 1 stops the commit, push or build.
"""
import re, subprocess, sys, zipfile

RULES = [
    # Spotify IDs and secrets are exactly 32 hex characters; hashes in lock files are longer
    ("a Spotify app ID or secret (32 hex characters)", re.compile(rb"(?<![0-9A-Za-z])[0-9a-fA-F]{32}(?![0-9A-Za-z])")),
    ("a Spotify token", re.compile(rb"(?<![\w-])(?:AQ|BQ)[A-Za-z0-9_-]{80,}")),
]
PROPRIETARY = {"superbird-boot.bin": "Amlogic's first-stage loader and a signature bundle from Spotify's firmware"}


def scan(name, data):
    bad = []
    for what, rule in RULES:
        for m in rule.finditer(data):
            if len(set(m.group().lower())) < 4: continue  # 0000…, a placeholder
            bad.append(f"{name}:{data.count(b'\n', 0, m.start()) + 1}: {what}")
    return bad


def git(*a, **k): return subprocess.run(["git", *a], check=True, capture_output=True, **k).stdout


def tracked():
    bad = []
    for line in git("ls-files", "-s", "-z").split(b"\0"):
        if not line: continue
        meta, name = line.split(b"\t", 1)
        if meta.startswith(b"160000"): continue
        bad += scan(name.decode(), git("cat-file", "blob", meta.split()[1].decode()))
        if name.endswith((b".zip", b".hcd")) or name.endswith(b"superbird-boot.bin"): bad.append(f"{name.decode()}: this file must not be in the repository")
    return bad


def history():
    bad = []
    for line in git("rev-list", "--objects", "--all").decode().splitlines():
        sha, _, name = line.partition(" ")
        if name and git("cat-file", "-t", sha).strip() == b"blob": bad += scan(f"{sha[:10]} {name}", git("cat-file", "blob", sha))
    return bad


def archive(path, release):
    bad = []
    with zipfile.ZipFile(path) as z:
        cfg = z.read("config.img")
        m = re.search(rb"client_id=(.{32})\n", cfg, re.S)
        if not m: bad.append("config.img: the place for the Client ID is missing")
        elif m.group(1).strip(): bad.append("config.img: holds a Client ID, so this is a personal build")
        for n in z.namelist():
            with z.open(n) as f:
                tail = b""
                while block := f.read(8 << 20):
                    if re.search(rb"client_id=[0-9a-fA-F]{32}", tail + block): bad.append(f"{n}: holds a filled-in Client ID"); break
                    tail = block[-64:]
            if release and n in PROPRIETARY: bad.append(f"{n}: holds {PROPRIETARY[n]}; it is not ours to publish")
        if release and any(n.endswith("thingrevived.img") for n in z.namelist()): bad.append("thingrevived.img: holds Broadcom's radio firmware (BCM20703A2.hcd); it is not ours to publish")
    if "PERSONAL" in str(path).upper(): bad.append("the file name says it is a personal build")
    return bad


if __name__ == "__main__":
    a = sys.argv[1:]
    bad = archive(a[1], a[0] == "--release") if a and a[0] in ("--zip", "--release") else history() if a == ["--history"] else tracked()
    for b in bad: print("STOP", b, file=sys.stderr)
    if not bad: print("no Spotify IDs or tokens found")
    sys.exit(bool(bad))
