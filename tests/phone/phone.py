#!/usr/bin/env python3
"""A pretend phone: BlueZ as an ordinary Bluetooth host, in its own emulated machine.

It pairs with the Car Thing image, shares internet over Bluetooth (NAP), plays a pretend song that
it describes over AVRCP, and accepts the Car Thing as a Bluetooth remote. Everything it sees is
printed with a PHONE prefix for the test to read. It is not Android or iOS: those differ in detail.
"""
import glob, os, struct, subprocess, threading, time, urllib.request
import dbus, dbus.mainloop.glib, dbus.service
from gi.repository import GLib

dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SystemBus()
def say(*a): print("PHONE", *a, flush=True)
def iface(path, name): return dbus.Interface(bus.get_object("org.bluez", path), name)
A = "/org/bluez/hci0"


class Agent(dbus.service.Object):
    @dbus.service.method("org.bluez.Agent1", in_signature="ou")
    def RequestConfirmation(self, dev, code): say(f"code {code // 1000:03d} {code % 1000:03d}")
    @dbus.service.method("org.bluez.Agent1", in_signature="os")
    def AuthorizeService(self, dev, uuid): say("allows", uuid[:8])
    @dbus.service.method("org.bluez.Agent1", in_signature="o")
    def RequestAuthorization(self, dev): pass
    @dbus.service.method("org.bluez.Agent1")
    def Cancel(self): say("pairing cancelled")
    @dbus.service.method("org.bluez.Agent1")
    def Release(self): pass


class Player(dbus.service.Object):
    """What a music app on a phone offers to Bluetooth."""
    N = "org.mpris.MediaPlayer2.Player"
    def __init__(self):
        super().__init__(bus, "/player")
        self.songs = [("Paper Lanterns", "Ada Fenn", "Field Days", 214), ("Glasshouse", "Rook & Wren", "Night Bus", 187)]
        self.n, self.at, self.playing = 0, time.time() - 41, True
    def props(self):
        t = self.songs[self.n]
        meta = dbus.Dictionary({"xesam:title": t[0], "xesam:artist": dbus.Array([t[1]], "s"), "xesam:album": t[2], "mpris:length": dbus.Int64(t[3] * 1000000), "mpris:trackid": dbus.ObjectPath(f"/song/{self.n}")}, "sv")
        return dbus.Dictionary({"PlaybackStatus": "Playing" if self.playing else "Paused", "Metadata": meta, "Position": dbus.Int64(int((time.time() - self.at) * 1000000)), "Shuffle": dbus.Boolean(False), "LoopStatus": "None", "Identity": "Pretend music"}, "sv")
    @dbus.service.signal("org.freedesktop.DBus.Properties", signature="sa{sv}as")
    def PropertiesChanged(self, i, c, x): pass
    def change(self):
        p = self.props(); self.PropertiesChanged(self.N, p, dbus.Array([], "s"))
    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="s", out_signature="a{sv}")
    def GetAll(self, i): return self.props()
    @dbus.service.method(N)
    def Next(self): say("AVRCP next"); self.n = 1; self.at = time.time(); self.change()
    @dbus.service.method(N)
    def Pause(self): say("AVRCP pause"); self.playing = False; self.change()
    @dbus.service.method(N)
    def Play(self): say("AVRCP play"); self.playing = True; self.change()


def watch_keys(player):
    names = {115: "volume up", 114: "volume down", 163: "next", 165: "previous", 164: "play/pause", 113: "mute"}
    seen = set()
    def read(path):
        with open(path, "rb") as f:
            while True:
                _, _, kind, code, value = struct.unpack("llHHi", f.read(24))
                if kind == 1 and value == 1:
                    say("remote key:", names.get(code, code))
                    if code == 163: GLib.idle_add(player.Next)
    while True:
        for p in glob.glob("/sys/class/input/event*/device/name"):
            n = open(p).read().strip()
            if p not in seen:
                seen.add(p)
                if "ThingRevived" in n: say("sees a remote called", n); threading.Thread(target=read, args=("/dev/input/" + p.split("/")[4],), daemon=True).start()
        time.sleep(1)


def link(ip):
    """What scanning the code does: open the page, follow Spotify's stand-in back to the Car Thing."""
    for _ in range(60):
        try:
            page = urllib.request.urlopen(f"http://{ip}/", timeout=15).read()
            if b"Client ID" in page:
                say("link page asks for a Client ID")
                page = urllib.request.urlopen(f"http://{ip}/id", data=b"id=" + b"ab" * 16, timeout=30).read()
            say("link page says", "linked" if b"You're linked" in page else "something else"); break
        except Exception as e: err = e; time.sleep(2)
    else: return say("link page never answered:", err)
    try: urllib.request.urlopen(f"http://{ip}/tz?z=America%2FNew_York", timeout=10)
    except Exception as e: say("zone:", e)


def leases():
    done = False
    while not done:
        try:
            for l in open("/tmp/leases"):
                ip = l.split()[2]; say("gave the Car Thing the address", ip); done = True
                if subprocess.run(["ping", "-c", "3", "-W", "5", ip], capture_output=True).returncode == 0: say("reaches it over Bluetooth")
                if os.environ.get("LINK") == "1": link(ip)
        except (OSError, IndexError): pass
        time.sleep(1)


agent = Agent(bus, "/agent")
am = iface("/org/bluez", "org.bluez.AgentManager1"); am.RegisterAgent("/agent", "DisplayYesNo"); am.RequestDefaultAgent("/agent")
adapter = dbus.Interface(bus.get_object("org.bluez", A), "org.freedesktop.DBus.Properties")
adapter.Set("org.bluez.Adapter1", "Alias", "Pretend phone"); adapter.Set("org.bluez.Adapter1", "Powered", True)
iface(A, "org.bluez.NetworkServer1").Register("nap", "br0"); say("offers internet over Bluetooth")
player = Player()
iface(A, "org.bluez.Media1").RegisterPlayer("/player", player.props()); say("offers a song")
GLib.timeout_add(1000, lambda: (player.PropertiesChanged(player.N, {"Position": player.props()["Position"]}, []), True)[1])
threading.Thread(target=watch_keys, args=(player,), daemon=True).start()
threading.Thread(target=leases, daemon=True).start()
state = {"busy": False, "paired": False}


def look():
    if state["paired"] or state["busy"]: return not state["paired"]
    objs = dbus.Interface(bus.get_object("org.bluez", "/"), "org.freedesktop.DBus.ObjectManager").GetManagedObjects()
    for path, i in objs.items():
        d = i.get("org.bluez.Device1")
        if d and d.get("Alias") == "ThingRevived":
            say(f"found ThingRevived, kind {int(d.get('Class', 0)):#08x}")
            state["busy"] = True
            def good():
                state["paired"] = True; say("paired")
                dbus.Interface(bus.get_object("org.bluez", path), "org.freedesktop.DBus.Properties").Set("org.bluez.Device1", "Trusted", True)
            def bad(e): state["busy"] = False; say("pairing failed:", e)
            try: iface(A, "org.bluez.Adapter1").StopDiscovery()
            except dbus.DBusException: pass
            iface(path, "org.bluez.Device1").Pair(reply_handler=good, error_handler=bad, timeout=120)
            return True
    try: iface(A, "org.bluez.Adapter1").StartDiscovery()
    except dbus.DBusException: pass
    return True


GLib.timeout_add(2000, look)
GLib.MainLoop().run()
