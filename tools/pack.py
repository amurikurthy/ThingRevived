#!/usr/bin/env python3
"""pack.py STAGE OUT VERSION: writes meta.json and the ZIP that Terbium opens."""
import json, pathlib, sys, zipfile
stage, out, version = pathlib.Path(sys.argv[1]), sys.argv[2], sys.argv[3]
meta = {
    "$schema": "https://terbium.app/schema/meta/v1.json",
    "metadataVersion": 2,
    "name": "ThingRevived",
    "version": version,
    "description": "A fast music screen for the Car Thing, with an Android app that connects by itself.",
    "steps": [
        {"type": "bulkcmd", "value": "amlmmc key"},
        {"type": "writeBootPartition", "value": {"hwpart": 1, "data": {"filePath": "superbird-boot.bin"}}},
        {"type": "writeBootPartition", "value": {"hwpart": 2, "data": {"filePath": "superbird-boot.bin"}}},
        {"type": "writeUserArea", "value": {"lba": 0, "data": {"filePath": "thingrevived.img"}, "sparse": True}},
    ],
}
(stage / "meta.json").write_text(json.dumps(meta, indent=2))
with zipfile.ZipFile(out, "w") as z:
    for n in ["meta.json", "superbird-boot.bin", "thingrevived.img"]:
        i = zipfile.ZipInfo(n, (2026, 1, 1, 0, 0, 0)); i.compress_type = zipfile.ZIP_DEFLATED; i.external_attr = 0o644 << 16
        i.file_size = (stage / n).stat().st_size
        with open(stage / n, "rb") as f, z.open(i, "w") as o:
            while b := f.read(4 << 20): o.write(b)
