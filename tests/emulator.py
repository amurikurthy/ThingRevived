#!/usr/bin/env python3
"""Starts the flashed disk in QEMU, with the same kernel and files the Car Thing gets, and takes pictures.

  emulator.py FLASHED.img OUT_DIR [--seconds 60] [--env NAME=VALUE ...] [--serial SOCKET] [--script FILE]

The panel, the Mali graphics chip and the radio are not there: QEMU gives a plain ARM board, and this
program does what the boot loader would. Drawing falls back to the processor, so nothing here says anything about speed.
"""
import argparse, json, os, pathlib, re, socket, subprocess, sys, time
from PIL import Image

p = argparse.ArgumentParser()
p.add_argument("disk"); p.add_argument("out")
p.add_argument("--seconds", type=int, default=60)
p.add_argument("--env", action="append", default=[])
p.add_argument("--serial", help="socket of a radio stand-in")
p.add_argument("--script", help="lines of: wait N | shot NAME | key NAME [ms] | touch X Y | drag X Y X Y | until TEXT N")
p.add_argument("--keep", action="store_true", help="write to the disk file itself, so that a later start finds what this one saved")
p.add_argument("--extra", default="", help="more words for the kernel command line")
a = p.parse_args()
out = pathlib.Path(a.out); out.mkdir(parents=True, exist_ok=True)

def partitions():
    """name: first byte, from the partition table"""
    with open(a.disk, "rb") as f: f.seek(1024); t = f.read(128 * 128)
    return {t[i + 56:i + 128].decode("utf-16-le").rstrip("\0"): int.from_bytes(t[i + 32:i + 40], "little") * 512 for i in range(0, len(t), 128) if any(t[i:i + 16])}
def choose():
    """Which half to start, as `ab_boot` in the Car Thing's U-Boot decides it, with its counting of tries."""
    disk, file = f"{a.disk}@@{partitions()['env']}", out / "uboot.env"
    subprocess.run(["mcopy", "-n", "-o", "-i", disk, "::uboot.env", str(file)], check=True)
    v = dict(x.split("=", 1) for x in file.read_bytes()[4:].split(b"\0\0")[0].decode().split("\0"))
    while True:
        slot = "b" if v.get("slot_active") == "b" else "a"
        n = int(v.get(f"slot_{slot}_tries", 3))
        if n > 0: break
        other = "a" if slot == "b" else "b"
        print(f"        boot loader: {slot} did not work, going to {other}")
        v["slot_active"] = other; v[f"slot_{other}_tries"] = "3"
    v[f"slot_{slot}_tries"], v["slot"] = str(n - 1), slot
    txt = out / "uboot.txt"; txt.write_text("".join(f"{k}={x}\n" for k, x in v.items()))
    subprocess.run(["mkenvimage", "-s", "0x10000", "-o", str(file), str(txt)], check=True)
    if a.keep: subprocess.run(["mcopy", "-n", "-o", "-i", disk, str(file), "::uboot.env"], check=True)
    return slot
qmp = out / "qmp.sock"
start = time.time()
(out / "console.log").write_text("")
vm = s = f = None
def begin():
    global vm, s, f
    slot = choose()
    # the kernel and its command line come from the boot partition, as the boot loader would take them
    for n in ("Image", "extlinux.conf"): subprocess.run(["mcopy", "-n", "-o", "-i", f"{a.disk}@@{partitions()['boot_' + slot]}", f"::extlinux/{n}", str(out / n)], check=True)
    line = re.search(r"^\s*APPEND (.*)$", (out / "extlinux.conf").read_text(), re.M).group(1).replace("${slot}", slot)
    line = line.replace("console=ttyAML0,115200n8", "console=ttyAMA0") + " systemd.journald.forward_to_console=1 systemd.log_level=info " + " ".join(f"systemd.setenv={e}" for e in a.env) + " " + a.extra
    if qmp.exists(): qmp.unlink()
    cmd = ["qemu-system-aarch64", "-M", "virt", "-cpu", "cortex-a53", "-smp", "4", "-m", "512", "-accel", "tcg,thread=multi", "-display", "none", "-no-reboot", "-kernel", str(out / "Image"), "-append", line,
           "-drive", f"file={a.disk},format=raw,if=none,id=d,snapshot={'off' if a.keep else 'on'}", "-device", "virtio-blk-device,drive=d",
           "-global", "virtio-mmio.force-legacy=false", "-device", "virtio-gpu-device,xres=480,yres=800", "-device", "virtio-keyboard-device", "-device", "virtio-multitouch-device",
           "-netdev", "user,id=n", "-device", "virtio-net-device,netdev=n", "-serial", "stdio", "-qmp", f"unix:{qmp},server=on,wait=off"]
    if a.serial: cmd += ["-chardev", f"socket,id=bt,path={a.serial}", "-device", "virtio-serial-device", "-device", "virtconsole,chardev=bt"]
    print(f"{time.time() - start:6.1f}s  starts from {slot}")
    vm = subprocess.Popen(cmd, stdin=subprocess.DEVNULL, stdout=open(out / "console.log", "a"), stderr=subprocess.STDOUT)
    while not qmp.exists():
        if vm.poll() is not None: sys.exit((out / "console.log").read_text())
        time.sleep(0.1)
    s = socket.socket(socket.AF_UNIX); s.connect(str(qmp)); f = s.makefile("rw")
    f.readline(); ask("qmp_capabilities")
def ask(cmd, **args):
    f.write(json.dumps({"execute": cmd, "arguments": args}) + "\n"); f.flush()
    while True:
        r = json.loads(f.readline())
        if "return" in r or "error" in r: return r
def still_on():
    """A machine that restarted itself starts again, if it runs on a disk that it can write to."""
    if vm.poll() is None: return True
    if a.keep: begin()
    return a.keep
begin()


def shot(name):
    t = out / f"{name}.ppm"
    r = ask("screendump", filename=str(t))
    if "error" in r: print("no picture:", r["error"]["desc"]); return
    time.sleep(0.3)
    im = Image.open(t); im.load()
    if im.size == (480, 800): im = im.rotate(90, expand=True)  # back the way a person sees the panel
    im.save(out / f"{name}.png"); print(f"{time.time() - start:6.1f}s  picture {name} {im.size}")
def key(k, ms=60):
    ev = lambda d: [{"type": "key", "data": {"down": d, "key": {"type": "qcode", "data": k}}}]
    ask("input-send-event", events=ev(True)); time.sleep(ms / 1000); ask("input-send-event", events=ev(False))
def touch(x, y, x2=None, y2=None, seconds=0.3):
    # screen place (800x480 as seen) to the panel's own axes: the panel is turned a quarter clockwise
    ab = lambda axis, v, size: {"type": "mtt", "data": {"type": "data", "slot": 0, "tracking-id": 1, "axis": axis, "value": int(v * 0x7fff / size)}}
    mark = lambda kind, i: {"type": "mtt", "data": {"type": kind, "slot": 0, "tracking-id": i, "axis": "x", "value": 0}}
    place = lambda x, y: [ab("x", 479 - y, 480), ab("y", x, 800)]
    ask("input-send-event", events=[mark("begin", 1)] + place(x, y))
    if x2 is None: time.sleep(0.12)
    else:
        n = int(seconds * 60)
        for i in range(1, n + 1): ask("input-send-event", events=place(x + (x2 - x) * i / n, y + (y2 - y) * i / n)); time.sleep(1 / 60)
    time.sleep(0.15 if x2 is not None else 0)  # held still, so the page does not fly on
    ask("input-send-event", events=[mark("end", -1)])


ok, seen = True, 0
steps = pathlib.Path(a.script).read_text().splitlines() if a.script else [f"wait {a.seconds}", "shot screen"]
for st in steps:
    w = st.split()
    if not w or w[0].startswith("#"): continue
    if not still_on(): print("the machine stopped"); ok = False; break
    if w[0] == "wait":
        end = time.time() + float(w[1])
        while time.time() < end and still_on(): time.sleep(min(0.5, max(0, end - time.time())))
    elif w[0] == "shot": shot(w[1])
    elif w[0] == "key": key(w[1], int(w[2]) if len(w) > 2 else 60)
    elif w[0] == "touch": touch(int(w[1]), int(w[2]))
    elif w[0] == "drag": touch(*map(int, w[1:5]))
    elif w[0] == "until":
        # looks behind what the last one found
        text, limit, hit = " ".join(w[1:-1]), time.time() + float(w[-1]), -1
        while hit < 0 and time.time() < limit and still_on():
            hit = (out / "console.log").read_bytes().find(text.encode(), seen)
            if hit < 0: time.sleep(0.5)
        if hit >= 0: seen = hit + len(text)
        ok &= hit >= 0
        print(f"{time.time() - start:6.1f}s  {'ok     ' if hit >= 0 else 'FAILED '} {text}")
ask("quit"); vm.wait(10)
sys.exit(0 if ok else 1)
