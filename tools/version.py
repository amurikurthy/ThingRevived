#!/usr/bin/env python3
"""The version, which stands in three files.

  version.py 0.4.0             writes it into all of them
  version.py --after 0.3.6 …   prints the number of the next release, after the ones that there are: the one that
                               app/Cargo.toml says if that is later than all of them, and else one more than the last
"""
import pathlib, re, sys

TOP = pathlib.Path(__file__).resolve().parent.parent
CARGO, LOCK, PHONE = TOP / "app/Cargo.toml", TOP / "app/Cargo.lock", TOP / "phone/AndroidManifest.xml"
IS = re.compile(r"(\d{1,3})\.(\d{1,3})\.(\d{1,3})")


def parts(v):
    m = IS.fullmatch(v.removeprefix("v"))
    if not m: raise SystemExit(f"{v} is not a version like 0.4.0")
    return tuple(map(int, m.groups()))


def put(file, pattern, text):
    s, n = re.subn(pattern, text, file.read_text(), count=1, flags=re.M)
    if n != 1: raise SystemExit(f"no version found in {file}")
    file.write_text(s)


if len(sys.argv) < 2 or (sys.argv[1] != "--after" and len(sys.argv) != 2): raise SystemExit(__doc__)
if sys.argv[1] == "--after":
    here = parts(re.search(r'^version = "(.*)"', CARGO.read_text(), re.M).group(1))
    last = max((parts(v) for v in sys.argv[2:]), default=(0, 0, 0))
    print("%d.%d.%d" % (here if here > last else (*last[:2], last[2] + 1)))
else:
    a, b, c = parts(sys.argv[1])
    put(CARGO, r'^version = ".*"', f'version = "{a}.{b}.{c}"')
    put(LOCK, r'^(name = "thingrevived"\nversion = ).*', rf'\g<1>"{a}.{b}.{c}"')
    # Android goes by the code. It has to grow with each version
    put(PHONE, r'versionCode="\d+" android:versionName="[^"]*"', f'versionCode="{a * 1000000 + b * 1000 + c}" android:versionName="{a}.{b}.{c}"')
