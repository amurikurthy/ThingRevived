#!/usr/bin/env python3
"""Starts the flashed disk in QEMU, with the same kernel and files the Car Thing gets, and takes pictures.

  emulator.py FLASHED.img OUT_DIR [--seconds 60] [--env NAME=VALUE ...] [--serial SOCKET] [--script FILE]

The boot loader, the panel, the Mali graphics chip and the radio are not there: QEMU gives a plain
ARM board. Drawing falls back to the processor, so nothing here says anything about speed.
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

# take the kernel and its command line from the flashed boot partition, as the boot loader would
boot = f"{a.disk}@@16M"
for f in ("Image", "extlinux.conf"): subprocess.run(["mcopy", "-n", "-o", "-i", boot, f"::extlinux/{f}", str(out / f)], check=True)
line = re.search(r"^\s*APPEND (.*)$", (out / "extlinux.conf").read_text(), re.M).group(1).replace("${slot}", "a")
line = line.replace("console=ttyAML0,115200n8", "console=ttyAMA0") + " systemd.journald.forward_to_console=1 systemd.log_level=info " + " ".join(f"systemd.setenv={e}" for e in a.env) + " " + a.extra
qmp = out / "qmp.sock"
if qmp.exists(): qmp.unlink()
log = open(out / "console.log", "w")
cmd = ["qemu-system-aarch64", "-M", "virt", "-cpu", "cortex-a53", "-smp", "4", "-m", "512", "-accel", "tcg,thread=multi", "-display", "none", "-kernel", str(out / "Image"), "-append", line,
       "-drive", f"file={a.disk},format=raw,if=none,id=d,snapshot={'off' if a.keep else 'on'}", "-device", "virtio-blk-device,drive=d",
       "-global", "virtio-mmio.force-legacy=false", "-device", "virtio-gpu-device,xres=480,yres=800", "-device", "virtio-keyboard-device", "-device", "virtio-multitouch-device",
       "-netdev", "user,id=n", "-device", "virtio-net-device,netdev=n", "-serial", "stdio", "-qmp", f"unix:{qmp},server=on,wait=off"]
if a.serial: cmd += ["-chardev", f"socket,id=bt,path={a.serial}", "-device", "virtio-serial-device", "-device", "virtconsole,chardev=bt"]
start = time.time()
vm = subprocess.Popen(cmd, stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT)
while not qmp.exists():
    if vm.poll() is not None: sys.exit((out / "console.log").read_text())
    time.sleep(0.1)
s = socket.socket(socket.AF_UNIX); s.connect(str(qmp)); f = s.makefile("rw")
def ask(cmd, **args):
    f.write(json.dumps({"execute": cmd, "arguments": args}) + "\n"); f.flush()
    while True:
        r = json.loads(f.readline())
        if "return" in r or "error" in r: return r
f.readline(); ask("qmp_capabilities")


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


ok = True
steps = pathlib.Path(a.script).read_text().splitlines() if a.script else [f"wait {a.seconds}", "shot screen"]
for st in steps:
    w = st.split()
    if not w or w[0].startswith("#"): continue
    if vm.poll() is not None: print("the machine stopped"); ok = False; break
    if w[0] == "wait": time.sleep(float(w[1]))
    elif w[0] == "shot": shot(w[1])
    elif w[0] == "key": key(w[1], int(w[2]) if len(w) > 2 else 60)
    elif w[0] == "touch": touch(int(w[1]), int(w[2]))
    elif w[0] == "drag": touch(*map(int, w[1:5]))
    elif w[0] == "until":
        text, limit = " ".join(w[1:-1]), time.time() + float(w[-1])
        while time.time() < limit and text not in (out / "console.log").read_text(errors="replace"): time.sleep(0.5)
        hit = text in (out / "console.log").read_text(errors="replace"); ok &= hit
        print(f"{time.time() - start:6.1f}s  {'ok     ' if hit else 'FAILED '} {text}")
ask("quit"); vm.wait(10)
sys.exit(0 if ok else 1)
