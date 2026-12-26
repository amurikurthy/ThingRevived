#!/usr/bin/env python3
"""Stand-ins for every service the app talks to, with invented music. Used by tests only.

One server, one path prefix per service. It checks the sign-in the way Spotify does (PKCE,
redirect address, no secret) and keeps playback state, so presses in the app have effects.
"""
import base64, hashlib, io, json, os, random, sys, threading, time, urllib.parse as up
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from PIL import Image, ImageDraw, ImageFilter

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 8099
APP_PORT = os.environ.get("APP_PORT", "8098")
HOST = os.environ.get("MOCK_HOST", f"127.0.0.1:{PORT}")
RETURN = "https://amurikurthy.github.io/ThingRevived/"

ARTISTS = ["Ada Fenn", "Rook & Wren", "The Tin Harbour", "Mara Okoye", "Low Orchard", "Juno Vale", "Paper Kites Club", "North Pier", "Sol Amaro", "Velvet Static", "Isla Moss"]
ALBUMS = ["Field Days", "Night Bus", "Slow Tide", "Hollow Coast", "Copper Rooms", "Small Hours", "Signal Hill", "Glass Season", "Long Weekend", "Kindling", "Blue Hour", "Second Spring",
          "Overpass", "Tall Grass", "Static Bloom", "Winter Garden", "Arcade", "Driftwood", "Late Checkout", "Marigold", "Open Water", "Satellite Town", "Undertow", "Yellow Room"]
SONGS = ["Paper Lanterns", "Harbour Lights", "Slow Tide", "Glasshouse", "Copper Wire", "Satellites Over Ohio", "Left on Read", "Marigold", "Any Other Sunday", "The Long Way Home (With the Windows Down)", "Undertow",
         "Porch Light", "Two Trains", "Northern Line", "Soft Landing", "Ferris Wheel", "Good Neighbours", "Halfway House", "Static", "Winter Coat"]
LISTS = ["Morning coffee", "Long drives", "Deep focus", "Kitchen dancing", "Rainy Sunday", "Gym, no skips", "Dinner with friends", "2010s on repeat", "Quiet piano", "New finds", "Road trip 2026", "Late night", "Sunday clean"]
LYRICS = ["", "Paper lanterns on the water", "Every one a little louder", "I was counting all the reasons", "You were counting on the season", "Hold the light up, hold it steady", "I'll be there when you are ready",
          "", "Past the harbour, past the station", "Half a promise, half a nation", "Paper lanterns, paper lanterns", "Burning slower than we planned them", "Hold the light up", "Hold it steady"]


def art(n):
    r = random.Random(n)
    hue = lambda: tuple(r.randint(30, 235) for _ in range(3))
    a, b, c = hue(), hue(), hue()
    im = Image.new("RGB", (640, 640), a)
    d = ImageDraw.Draw(im)
    k = n % 5
    if k == 0:
        for i in range(9): d.ellipse([320 - 36 * (9 - i), 320 - 36 * (9 - i), 320 + 36 * (9 - i), 320 + 36 * (9 - i)], fill=b if i % 2 else c)
    elif k == 1:
        for i in range(0, 640, 80): d.polygon([(i, 640), (i + 200, r.randint(80, 400)), (i + 400, 640)], fill=b if i % 160 else c)
    elif k == 2:
        d.rectangle([0, 360, 640, 640], fill=b); d.ellipse([200, 150, 440, 390], fill=c)
    elif k == 3:
        for i in range(8): d.rectangle([i * 80, r.randint(0, 420), i * 80 + 72, 640], fill=(b, c)[i % 2])
    else:
        d.pieslice([-200, -200, 700, 700], 0, 90, fill=b); d.pieslice([100, 100, 900, 900], 180, 270, fill=c)
        im = im.filter(ImageFilter.GaussianBlur(6))
    return im


def png(im): f = io.BytesIO(); im.save(f, "PNG"); return f.getvalue()
def rain(t, z):
    im = Image.new("RGBA", (512, 512)); d = ImageDraw.Draw(im); at = (t // 600) % 13 * 14 - 90
    for i in range(7): d.ellipse([at + i * 52, 90 + i * 40, at + i * 52 + 130, 90 + i * 40 + 90], fill=[(136, 221, 238, 255), (0, 163, 224, 255), (0, 119, 170, 255), (0, 85, 136, 255), (255, 238, 0, 255)][i % 5])
    return png(im.filter(ImageFilter.GaussianBlur(9)))
def paper(z, x, y):  # an invented map: land, one lake, roads and a name
    im = Image.new("RGB", (256, 256), (242, 239, 233)); d = ImageDraw.Draw(im); r = random.Random(x * 1000 + y)
    if (x + y) % 3 == 0: d.ellipse([40, 30, 230, 200], fill=(170, 211, 223))
    for i in range(4): d.line([(0, r.randint(0, 255)), (255, r.randint(0, 255))], fill=(232, 146, 162) if i == 0 else (255, 255, 255), width=3)
    d.text((90, 120), SONGS[(x + y) % 20], fill=(60, 60, 60))
    return png(im.convert("P", palette=Image.ADAPTIVE))


def jpeg(n, size):
    f = io.BytesIO(); art(n).resize((size, size)).save(f, "JPEG", quality=88); return f.getvalue()


def real_size(b, size): return b + bytes(max(0, {640: 90_000, 300: 24_000}.get(size, 3_000) - len(b)))  # as heavy as Spotify's own
def images(n): return [{"url": f"http://{HOST}/img/{n}/{s}.jpg", "width": s, "height": s} for s in (640, 300, 64)]
def artist(i): return {"type": "artist", "uri": f"spotify:artist:ar{i}", "id": f"ar{i}", "name": ARTISTS[i % 11], "images": images(300 + i)}
def album(i): return {"type": "album", "uri": f"spotify:album:al{i}", "id": f"al{i}", "name": ALBUMS[i % 24], "artists": [artist(i % 11)], "images": images(i)}
HIDDEN = 5  # made by Spotify, which plays for apps but does not list its songs
def playlist(i): return {"type": "playlist", "uri": f"spotify:playlist:pl{i}", "id": f"pl{i}", "name": LISTS[i % 13] + (f" {i // 13 + 1}" if i > 12 else ""), "owner": {"display_name": "Spotify" if i == HIDDEN else "You"}, "images": [{"url": images(100 + i)[0]["url"], "width": None, "height": None}]}
def track(i, al=None):
    al = i % 24 if al is None else al
    return {"type": "track", "uri": f"spotify:track:t{i}", "id": f"t{i}", "name": SONGS[i % 20], "duration_ms": 214000 if i == 0 else 150000 + i * 7919 % 150000, "artists": [artist(al % 11)], "album": album(al)}


S = dict(track=0, ms=41000, at=time.time(), playing=True, shuffle=False, repeat="off", device="phone", volume={"phone": 40, "pc": 55, "speaker": 30}, saved=set(), context="spotify:album:al0")
DEV = {"phone": ("My phone", "Smartphone"), "pc": ("Desk computer", "Computer"), "speaker": ("Kitchen speaker", "Speaker")}
CODES, LOG = {}, []
# /slow?rate=BYTES_A_SECOND&loss=0.3 makes everything share one thin link that drops pictures halfway
LINK, WIRE = dict(rate=0, loss=0.0), threading.Lock()
# /words?wait=SECONDS&fail=1 makes the lyrics service slow, or broken
WORDS = dict(wait=0.0, fail=0)
# /release?version=9.9.9 puts out a new version; none is there at first
RELEASE, UPDATE = dict(version=""), random.Random(5).randbytes(300_000)


def device(k): return {"id": k, "name": DEV[k][0], "type": DEV[k][1], "is_active": k == S["device"], "volume_percent": S["volume"][k], "supports_volume": True}
def progress(): return S["ms"] + (int((time.time() - S["at"]) * 1000) if S["playing"] else 0)
def jump(ms, playing=None):
    S.update(ms=ms, at=time.time())
    if playing is not None: S["playing"] = playing


class H(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def log_message(self, *a): pass
    def send(self, body=None, code=200, kind="application/json", extra=()):
        if body is None: code = 204; b = b""
        else: b = body if isinstance(body, bytes) else json.dumps(body).encode()
        self.send_response(code)
        for k, v in extra: self.send_header(k, v)
        self.send_header("Content-Type", kind); self.send_header("Content-Length", str(len(b))); self.end_headers()
        if LINK["rate"]:
            cut = kind == "image/jpeg" and random.random() < LINK["loss"]
            for i in range(0, len(b) // 2 if cut else len(b), 2048):
                with WIRE:
                    if LINK["rate"]: time.sleep(min(2048, len(b) - i) / LINK["rate"])
                self.wfile.write(b[i:i + 2048])
            if cut: self.close_connection = True
        else: self.wfile.write(b)
    def page(self, q, make, total, path):
        o, l = int(q.get("offset", 0)), int(q.get("limit", 20))
        nxt = f"http://{HOST}/api{path}?limit={l}&offset={o + l}" if o + l < total else None
        return {"items": [make(i) for i in range(o, min(total, o + l))], "total": total, "next": nxt}
    def handle_any(self):
        u = up.urlsplit(self.path); q = dict(up.parse_qsl(u.query)); p = u.path; m = self.command
        n = int(self.headers.get("Content-Length") or 0); raw = self.rfile.read(n).decode() if n else ""
        LOG.append(f"{m} {self.path}")
        if p.startswith("/img/"): _, _, i, s = p.split("/"); s = int(s.split(".")[0]); return self.send(real_size(jpeg(int(i), s), s), kind="image/jpeg")
        if p == "/slow": LINK.update(rate=int(q["rate"]), loss=float(q["loss"])); random.seed(4); return self.send({})
        if p == "/words": WORDS.update(wait=float(q["wait"]), fail=int(q["fail"])); return self.send({})
        if p == "/release": RELEASE.update(version=q["version"]); return self.send({})
        if p.startswith("/update/"):
            v = RELEASE["version"]; places = ("/update/latest/download/", f"/update/download/v{v}/"); f = p.rsplit("/", 1)[1]
            if not v or not p.startswith(places): return self.send({"error": "no such path"}, 404)
            return self.send({"app.txt": f"thingrevived-app 1\nversion {v}\nsize 1\nsha256 00\npacked {len(UPDATE)}\n".encode(), "app.sig": bytes(64), "app.gz": UPDATE}[f], kind="application/octet-stream")
        if p == "/log": return self.send(LOG)
        if p.startswith("/acc/"): return self.accounts(p[4:], q, raw)
        if p.startswith("/api/"):
            if self.headers.get("Authorization") != "Bearer test-access": return self.send({"error": {"status": 401}}, 401)
            return self.api(m, p[4:], q, json.loads(raw) if raw else {})
        if p.startswith("/lrc/"):
            time.sleep(WORDS["wait"])
            if WORDS["fail"]: return self.send({"error": "busy"}, 503)
            other = {"trackName": "Slow Tide", "artistName": "The Tin Harbour", "syncedLyrics": "[00:01.00]Nobody asked for this one", "duration": 176}
            if "Slow Tide" in q.get("track_name", ""): return self.send([other] if p.endswith("search") else other)  # the wrong version of it
            if "Paper" not in q.get("track_name", ""): return self.send([]) if p.endswith("search") else self.send({"code": 404}, 404)
            assert q["artist_name"] == "Ada Fenn" and self.headers["User-Agent"].startswith("ThingRevived/")
            text = "\n".join(f"[00:{16 + 5 * i:02d}.00]{l}" if 16 + 5 * i < 60 else f"[01:{16 + 5 * i - 60:02d}.00]{l}" for i, l in enumerate(LYRICS))
            hit = {"trackName": "Paper Lanterns", "artistName": "Ada Fenn", "syncedLyrics": text, "duration": 214}
            return self.send([other, hit] if p.endswith("search") else hit)
        if p.startswith("/mb/"): return self.send({"releases": [{"id": "77", "score": 100}], "recordings": []})
        if p.startswith("/caa/"): return self.send(jpeg(77, 500), kind="image/jpeg")
        if p.startswith("/geo/"): return self.send({"results": [{"name": "Lakeside", "admin1": "Ohio", "latitude": 41.5, "longitude": -82.7}, {"name": "Lakeside", "admin1": "Montana", "latitude": 48.0, "longitude": -114.2}]})
        if p == "/radar/public/weather-maps.json":
            now = int(time.time()) // 600 * 600
            return self.send({"version": "2.0", "generated": now, "host": f"http://{HOST}/tiles", "radar": {"past": [{"time": now - 600 * i, "path": f"/v2/radar/{now - 600 * i}"} for i in range(12, -1, -1)]}})
        if p.startswith("/tiles/"):
            f = p.split("/"); assert f[5:7] in (["512", "6"], ["512", "7"]) and f[7] == "41.50" and f[8] == "-82.70" and f[9:] == ["2", "1_1.png"], p
            return self.send(rain(int(f[4]), int(f[6])), kind="image/png")
        if p.startswith("/map/"): _, _, z, x, y = p.split("/"); assert self.headers["User-Agent"].startswith("ThingRevived/"); return self.send(paper(int(z), int(x), int(y.split(".")[0])), kind="image/png")
        if p.startswith("/meteo/"):
            days = [time.strftime("%Y-%m-%d", time.gmtime(time.time() + 86400 * i)) for i in range(6)]
            hours = {"time": [time.strftime("%Y-%m-%dT%H:00", time.gmtime(1798131600 + 3600 * i)) for i in range(9)], "temperature_2m": [30.6, 30, 29, 28, 26, 25, 24, 22, 21], "weather_code": [73, 73, 71, 3, 3, 2, 0, 0, 0], "is_day": [1, 1, 0, 0, 0, 0, 0, 0, 0], "precipitation_probability": [80, 75, 60, 30, 15, 5, 0, 0, 0]}
            return self.send({"timezone": "America/New_York", "current": {"temperature_2m": 30.6, "apparent_temperature": 22.8, "relative_humidity_2m": 71, "wind_speed_10m": 11.6, "weather_code": 73, "is_day": 1}, "hourly": hours, "daily": {"time": days, "weather_code": [73, 3, 61, 0, 2, 71], "temperature_2m_max": [33, 36, 41, 38, 35, 29], "temperature_2m_min": [24, 25, 30, 22, 20, 15], "precipitation_probability_max": [85, 10, 70, 0, 5, 45]}})
        self.send({"error": "no such path"}, 404)
    do_GET = do_PUT = do_POST = do_DELETE = handle_any

    def accounts(self, p, q, raw):
        if p == "/authorize":
            assert q["redirect_uri"] == RETURN and q["code_challenge_method"] == "S256" and q["response_type"] == "code" and "client_secret" not in q, q
            nonce, ip = q["state"].split("~")
            CODES["c0de"] = q["code_challenge"]
            # what docs/index.html does once Spotify sends the phone there
            if ip == "app": return self.send(b"", 302, extra=[("Location", "thingrevived://linked?" + up.urlencode({"state": q["state"], "code": "c0de"}))])
            return self.send(b"", 302, extra=[("Location", f"http://{ip}:{APP_PORT}/cb?" + up.urlencode({"state": q["state"], "code": "c0de"}))])
        f = dict(up.parse_qsl(raw))
        if f.get("grant_type") == "authorization_code":
            ch = base64.urlsafe_b64encode(hashlib.sha256(f["code_verifier"].encode()).digest()).rstrip(b"=").decode()
            if CODES.pop(f["code"], None) != ch or f["redirect_uri"] != RETURN: return self.send({"error": "invalid_grant"}, 400)
            return self.send({"access_token": "test-access", "refresh_token": "test-refresh", "expires_in": 3600})
        if f.get("refresh_token") == "test-refresh": return self.send({"access_token": "test-access", "expires_in": 3600})
        return self.send({"error": "invalid_grant"}, 400)

    def api(self, m, p, q, body):
        if p == "/me/player" and m == "GET":
            return self.send({"is_playing": S["playing"], "progress_ms": progress(), "shuffle_state": S["shuffle"], "repeat_state": S["repeat"], "device": device(S["device"]), "context": {"uri": S["context"]}, "item": track(S["track"])})
        if p == "/me/player" and m == "PUT": S["device"] = body["device_ids"][0]; jump(progress(), body.get("play", S["playing"])); return self.send()
        if p == "/me/player/devices": return self.send({"devices": [device(k) for k in DEV]})
        if p == "/me/player/queue": return self.send({"queue": [track(S["track"] + 1 + i) for i in range(12)]})
        if p == "/me/player/pause": jump(progress(), False); return self.send()
        if p == "/me/player/play":
            if "uris" in body: S["track"] = int(body["uris"][0].split(":t")[-1].lstrip("rack:t") or 0)
            if "context_uri" in body:
                S["context"] = body["context_uri"]
                o = body.get("offset", {}).get("uri"); S["track"] = int(o.rsplit(":t", 1)[1]) if o else 7
            jump(0 if body else progress(), True); return self.send()
        if p == "/me/player/next": S["track"] += 1; jump(0, True); return self.send()
        if p == "/me/player/previous": S["track"] = max(0, S["track"] - 1); jump(0, True); return self.send()
        if p == "/me/player/seek": jump(int(q["position_ms"])); return self.send()
        if p == "/me/player/shuffle": S["shuffle"] = q["state"] == "true"; return self.send()
        if p == "/me/player/repeat": S["repeat"] = q["state"]; return self.send()
        if p == "/me/player/volume": S["volume"][S["device"]] = int(q["volume_percent"]); return self.send()
        if p == "/me/player/recently-played": return self.send({"items": [{"track": track(i * 3), "context": {"uri": f"spotify:playlist:pl{i + 2}"} if i % 2 else None} for i in range(9)]})
        if p == "/me/library/contains": return self.send([q["uris"] in S["saved"]])
        if p == "/me/library": (S["saved"].add if m == "PUT" else S["saved"].discard)(q["uris"]); return self.send({})
        if p == "/me/playlists": return self.send(self.page(q, playlist, 63, p))
        if p == "/me/albums": return self.send(self.page(q, lambda i: {"album": album(i)}, 24, p))
        if p == "/me/following": return self.send({"artists": {"items": [artist(i) for i in range(11)], "total": 11, "next": None}})
        if p == "/me/tracks": return self.send(self.page(q, lambda i: {"track": track(i)}, 180, p))
        if p == "/me/top/artists": return self.send({"items": [artist((i * 3) % 11) for i in range(9)]})
        if p == "/search":
            assert int(q["limit"]) <= 10
            w = q["q"].lower(); pick = lambda names, make: [make(i) for i, x in enumerate(names) if w in x.lower()][:int(q["limit"])]
            return self.send({"tracks": {"items": pick(SONGS, track)}, "albums": {"items": pick(ALBUMS, album)}, "artists": {"items": pick(ARTISTS, artist)}, "playlists": {"items": [None] + pick(LISTS, playlist)}})
        s = p.strip("/").split("/")
        i = int("".join(c for c in s[1] if c.isdigit())) if len(s) > 1 else 0
        if s[0] == "albums": return self.send(album(i) if len(s) == 2 else self.page(q, lambda k: track(k, i), 11, p))
        if s == ["playlists", f"pl{HIDDEN}", "items"]: return self.send({"error": {"status": 404, "message": "Resource not found"}}, 404)
        if s[0] == "playlists": return self.send(playlist(i) if len(s) == 2 else self.page(q, lambda k: {"item": track(k)}, 180, p))
        if s[0] == "artists": return self.send(artist(i) if len(s) == 2 else {"items": [album((i + 11 * k) % 24) for k in range(6)], "total": 6})
        self.send({"error": {"status": 404}}, 404)


class Server(ThreadingHTTPServer):
    def handle_error(self, request, client):
        # The app hanging up, as it does when a test ends, is not a fault. Anything else still is.
        if not isinstance(sys.exc_info()[1], (ConnectionResetError, BrokenPipeError)): super().handle_error(request, client)


Server(("0.0.0.0", PORT), H).serve_forever()
