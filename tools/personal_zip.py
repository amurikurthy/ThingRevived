#!/usr/bin/env python3
"""Puts your own Spotify Client ID into a copy of the ZIP, on your computer.

  python3 personal_zip.py ThingRevived-0.1.0-terbium.zip

It asks for the ID and writes ThingRevived-PERSONAL-….zip next to the original. Git ignores that
file, and the release check refuses it. Keep it to yourself. Nothing is sent anywhere.
"""
import pathlib, re, sys, zipfile


def main():
    src = pathlib.Path(sys.argv[1])
    cid = (sys.argv[2] if len(sys.argv) > 2 else input("Client ID from developer.spotify.com/dashboard: ")).strip().lower()
    if not re.fullmatch(r"[0-9a-f]{32}", cid): sys.exit("That is not a Client ID: it has 32 letters and digits, 0-9 and a-f.")
    out = src.with_name(src.name.replace("ThingRevived-", "ThingRevived-PERSONAL-", 1))
    if out == src or "PERSONAL" not in out.name: out = src.with_name("ThingRevived-PERSONAL-" + src.name)
    with zipfile.ZipFile(src) as a, zipfile.ZipFile(out, "w") as b:
        for i in a.infolist():
            n = zipfile.ZipInfo(i.filename, i.date_time); n.compress_type = zipfile.ZIP_DEFLATED; n.external_attr = i.external_attr; n.file_size = i.file_size
            if i.filename == "config.img":
                d = a.read(i)
                d, k = re.subn(rb"client_id=[ 0-9a-f]{32}\n", b"client_id=" + cid.encode() + b"\n", d)
                if k != 1: sys.exit("This ZIP has no place for a Client ID.")
                b.writestr(n, d)
                continue
            with a.open(i) as f, b.open(n, "w") as o:
                while x := f.read(4 << 20): o.write(x)
    print(f"Wrote {out.name}. Flash this one, and do not share it.")


main()
