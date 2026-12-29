package thing.revived.core;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.security.GeneralSecurityException;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.util.ArrayList;
import java.util.Base64;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.function.Function;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** Spotify's official sign-in and Web API. Only what is open to a person's own app is used. */
public final class Spotify {
    /** Hands the answer of the sign-in to this app. It is the same address that the Car Thing uses. */
    public static final String RETURN = "https://amurikurthy.github.io/ThingRevived/";
    private static final String SCOPES = "user-read-playback-state user-modify-playback-state user-read-currently-playing user-read-recently-played user-library-read user-library-modify user-follow-read user-follow-modify playlist-read-private playlist-read-collaborative playlist-modify-public user-top-read";
    private static final long LIFETIME_DAYS = 180;

    private final Phone phone;
    private String token;
    private long until, holdUntil;
    /** What was playing when last asked. */
    private volatile String lastKind = "";

    public Spotify(Phone phone) { this.phone = phone; }

    // ---- sign-in --------------------------------------------------------------------------

    private String kept(String k) { String v = phone.keep(k); return v == null ? "" : v; }
    public String clientId() { return kept("client_id"); }
    public static boolean validId(String id) { return id != null && id.matches("[0-9a-fA-F]{32}"); }
    public void setClientId(String id) { if (validId(id)) phone.keep("client_id", id); }
    public synchronized boolean linked() { return !kept("refresh").isEmpty() && validId(clientId()); }
    public long daysLeft() { try { return LIFETIME_DAYS - (System.currentTimeMillis() - Long.parseLong(kept("approved"))) / 86_400_000L; } catch (NumberFormatException e) { return 0; } }
    public synchronized void unlink() { phone.keep("refresh", ""); token = null; own = null; phone.linkChanged(); }

    private static String random(int n) { byte[] b = new byte[n]; new SecureRandom().nextBytes(b); return Base64.getUrlEncoder().withoutPadding().encodeToString(b); }

    /** The page to open in the browser. The code that comes back is of no use without the secret kept here. */
    public String begin() {
        String nonce = random(18), secret = random(48), challenge;
        try { challenge = Base64.getUrlEncoder().withoutPadding().encodeToString(MessageDigest.getInstance("SHA-256").digest(secret.getBytes(StandardCharsets.US_ASCII))); } catch (GeneralSecurityException e) { throw new AssertionError(e); }
        phone.keep("attempt", nonce + " " + secret);
        return accounts() + "/authorize?response_type=code&client_id=" + clientId() + "&redirect_uri=" + Http.encode(RETURN) + "&scope=" + Http.encode(SCOPES)
            + "&code_challenge_method=S256&code_challenge=" + challenge + "&state=" + Http.encode(nonce + "~app");
    }
    /** Returns what went wrong, or null. */
    public String finish(String state, String code, String error) {
        String[] attempt = kept("attempt").split(" ");
        if (attempt.length != 2 || state == null || !state.equals(attempt[0] + "~app")) return "That sign-in is not the one that was started here. Try again.";
        phone.keep("attempt", "");
        if (code == null) return "access_denied".equals(error) ? "Spotify was not linked, because the request was declined." : "Spotify said: " + error;
        try {
            tokens("grant_type=authorization_code&code=" + Http.encode(code) + "&redirect_uri=" + Http.encode(RETURN) + "&code_verifier=" + attempt[1]);
            phone.keep("approved", Long.toString(System.currentTimeMillis()));
            phone.linkChanged();
            return null;
        } catch (Trouble e) { return e.code.equals("unlinked") || e.code.equals("refused") ? "Spotify didn't accept the Client ID or the return address. Check both on its dashboard." : "Couldn't reach Spotify. Try again."; }
    }
    private String accounts() { return phone.base("ACCOUNTS", "https://accounts.spotify.com"); }

    private synchronized void tokens(String form) throws Trouble {
        try {
            Http.Reply r = Http.send("POST", accounts() + "/api/token", null, "application/x-www-form-urlencoded", form + "&client_id=" + clientId(), 15, 1 << 16);
            // only this one means that the approval is over
            if (r.status() == 400 && r.text().contains("invalid_grant")) throw new Trouble("unlinked");
            if (r.status() == 400 || r.status() == 401) throw new Trouble("refused");
            if (r.status() != 200) throw new Trouble("other", 0, "sign-in status " + r.status());
            JSONObject v = new JSONObject(r.text());
            token = v.getString("access_token");
            until = System.currentTimeMillis() + (v.optLong("expires_in", 3600) - 60) * 1000;
            // each refresh token works once; the next comes with the answer
            String next = v.optString("refresh_token");
            if (!next.isEmpty()) phone.keep("refresh", next);
        } catch (IOException | JSONException e) { throw new Trouble("other", 0, "sign-in: " + e.getClass().getSimpleName()); }
    }
    /** Held while refreshing, so that two questions at once wait for one refresh. */
    private synchronized String token() throws Trouble {
        if (!linked()) throw new Trouble("unlinked");
        long now = System.currentTimeMillis();
        if (holdUntil > now) throw new Trouble("busy", (holdUntil - now) / 1000 + 1, "");
        if (token == null || until < now) {
            try { tokens("grant_type=refresh_token&refresh_token=" + Http.encode(kept("refresh"))); } catch (Trouble e) { if (e.code.equals("unlinked")) unlink(); throw e; }
        }
        return token;
    }

    // ---- asking ---------------------------------------------------------------------------

    private String api() { return phone.base("API", "https://api.spotify.com/v1"); }

    /** The answer, or null where there is none. */
    private JSONObject call(String method, String path, JSONObject body) throws Trouble {
        String t = text(method, path, body);
        try { return t.isBlank() ? null : new JSONObject(t); } catch (JSONException e) { return null; }
    }
    private String text(String method, String path, JSONObject body) throws Trouble {
        for (int attempt = 0; ; attempt++) {
            Http.Reply r;
            try { r = Http.send(method, api() + path, token(), body == null ? null : "application/json", body == null ? null : body.toString(), 18, 6 << 20); } catch (IOException e) { throw new Trouble("other", 0, "spotify: " + e.getClass().getSimpleName()); }
            int s = r.status();
            if (s == 401 && attempt == 0) { synchronized (this) { token = null; } continue; }
            if (s == 429) {
                long w = 5; try { w = Long.parseLong(r.retryAfter()); } catch (NumberFormatException ignored) { }
                synchronized (this) { holdUntil = System.currentTimeMillis() + Math.min(w, 3600) * 1000; }
                throw new Trouble("busy", w, "");
            }
            if (s >= 200 && s < 300) return r.text();
            if (s == 404) throw new Trouble(path.startsWith("/me/player") ? "nodevice" : "missing");
            throw new Trouble(s == 403 ? "forbidden" : s == 401 ? "unlinked" : "other", 0, "spotify status " + s);
        }
    }
    private JSONObject get(String path) throws Trouble { return call("GET", path, null); }
    private void put(String path) throws Trouble { text("PUT", path, null); }

    /** Answers a question of the Car Thing, or returns null if it is not one about Spotify. */
    Object answer(String what, JSONObject with) throws Trouble, JSONException {
        switch (what) {
            case "now": return now();
            case "devices": return devices();
            case "queue": { JSONObject v = get("/me/player/queue"); return each(v == null ? null : v.optJSONArray("queue"), Spotify::song); }
            case "pause": case "resume": case "next": case "previous": case "seek": return transport(what, with.optLong("ms"));
            case "shuffle": put("/me/player/shuffle?state=" + with.getBoolean("on")); return JSONObject.NULL;
            case "repeat": put("/me/player/repeat?state=" + Http.encode(with.getString("mode"))); return JSONObject.NULL;
            case "volume": put("/me/player/volume?volume_percent=" + Math.max(0, Math.min(100, with.getInt("to")))); return JSONObject.NULL;
            case "transfer": text("PUT", "/me/player", new JSONObject().put("device_ids", new JSONArray().put(with.getString("id"))).put("play", with.optBoolean("play"))); return JSONObject.NULL;
            case "play": play(with.optJSONObject("body"), with.optString("device")); return JSONObject.NULL;
            case "save": text(with.getBoolean("on") ? "PUT" : "DELETE", "/me/library?uris=" + Http.encode(with.getString("uri")), null); return JSONObject.NULL;
            case "saved": try { return new JSONArray(text("GET", "/me/library/contains?uris=" + Http.encode(with.getString("uri")), null)).optBoolean(0); } catch (JSONException e) { return false; }
            case "library.playlists": return paged(at("/me/playlists?limit=50", with), Spotify::item);
            case "library.albums": return paged(at("/me/albums?limit=50", with), x -> item(x.optJSONObject("album")));
            case "library.artists": { JSONObject v = at("/me/following?type=artist&limit=50", with); return paged(v == null ? null : v.optJSONObject("artists"), Spotify::item); }
            case "library.liked": return paged(at("/me/tracks?limit=50", with), x -> song(x.optJSONObject("track")));
            case "library.top": return each(items(get("/me/top/artists?limit=20&time_range=short_term")), Spotify::item);
            case "library.recent": return recent();
            case "artist.albums": return each(items(get("/artists/" + id(with.getString("id")) + "/albums?include_groups=album,single&limit=10")), Spotify::item);
            case "artist.songs": return artistSongs(with.getString("uri"), with.getString("title"), 2);
            case "song.like": return like(with.getJSONObject("song"));
            case "open": return open(with.getString("uri"));
            case "songs": return songs(with.getJSONObject("of"), with);
            case "search": return search(with.getString("query"));
            default: return null;
        }
    }

    private Object transport(String what, long ms) throws Trouble {
        // the player on this phone answers at once, without a way over the internet
        if ((lastKind.isEmpty() || lastKind.equals("Smartphone")) && phone.control(what.equals("resume") ? "play" : what, ms)) return JSONObject.NULL;
        switch (what) {
            case "pause": put("/me/player/pause"); break;
            case "resume": try { put("/me/player/play"); } catch (Trouble e) { if (!e.code.equals("nodevice")) throw e; phone.wakeSpotify(false); } break;
            case "seek": put("/me/player/seek?position_ms=" + ms); break;
            default: text("POST", "/me/player/" + what, null);
        }
        return JSONObject.NULL;
    }

    /** On the device that plays, or the one that last did, or this phone after waking its Spotify app. */
    private void play(JSONObject body, String last) throws Trouble, JSONException {
        if (body == null) body = new JSONObject();
        try { text("PUT", "/me/player/play", body); return; } catch (Trouble e) { if (!e.code.equals("nodevice")) throw e; }
        if (!last.isEmpty()) try { text("PUT", "/me/player/play?device_id=" + Http.encode(last), body); return; } catch (Trouble e) { if (!e.code.equals("nodevice")) throw e; }
        for (boolean open : new boolean[] { false, true }) {
            phone.wakeSpotify(open);
            for (int i = 0; i < 6; i++) {
                pause(900);
                JSONArray d = devices();
                for (int k = 0; k < d.length(); k++) {
                    JSONObject x = d.getJSONObject(k);
                    if (!x.getString("kind").equals("Smartphone")) continue;
                    try { text("PUT", "/me/player/play?device_id=" + Http.encode(x.getString("id")), body); return; } catch (Trouble e) { if (!e.code.equals("nodevice")) throw e; }
                }
            }
        }
        throw new Trouble("nodevice");
    }
    private static void pause(long ms) { try { Thread.sleep(ms); } catch (InterruptedException e) { Thread.currentThread().interrupt(); } }

    private JSONObject now() throws Trouble, JSONException {
        JSONObject v = get("/me/player?additional_types=track,episode"), o = new JSONObject();
        if (v == null) { lastKind = ""; return o; }
        JSONObject d = device(v.optJSONObject("device")), context = v.optJSONObject("context");
        lastKind = d == null ? "" : d.getString("kind");
        if (v.optBoolean("is_playing")) phone.playing();
        return o.put("song", song(v.optJSONObject("item"))).put("playing", v.optBoolean("is_playing")).put("progress", Math.max(0, v.optLong("progress_ms")))
            .put("shuffle", v.optBoolean("shuffle_state")).put("repeat", s(v, "repeat_state").isEmpty() ? "off" : s(v, "repeat_state")).put("device", d).put("context", s(context, "uri"));
    }
    private JSONArray devices() throws Trouble { JSONObject v = get("/me/player/devices"); return each(v == null ? null : v.optJSONArray("devices"), x -> { JSONObject d = device(x); return s(d, "id").isEmpty() ? null : d; }); }

    /** The rest of a list. Only an address of Spotify's own API is followed. */
    private JSONObject at(String first, JSONObject with) throws Trouble { String n = s(with, "next"); return get(n.startsWith(api() + "/") ? n.substring(api().length()) : first); }

    private JSONArray recent() throws Trouble, JSONException {
        List<JSONObject> out = new ArrayList<>();
        JSONArray a = items(get("/me/player/recently-played?limit=50"));
        for (int i = 0; a != null && i < a.length(); i++) {
            JSONObject track = a.getJSONObject(i).optJSONObject("track"), it = item(track == null ? null : track.optJSONObject("album"));
            if (it == null) continue;
            String c = s(a.getJSONObject(i).optJSONObject("context"), "uri");
            if (c.startsWith("spotify:playlist:")) it.put("uri", c).put("title", "");
            if (out.stream().noneMatch(o -> s(o, "uri").equals(s(it, "uri")))) out.add(it);
        }
        // the answer names only the playlist's address, so the few names are looked up
        JSONArray r = new JSONArray(); int asked = 0;
        for (JSONObject o : out) {
            if (!s(o, "title").isEmpty()) { r.put(o); continue; }
            if (asked++ >= 6) continue;
            try { JSONObject p = item(get("/playlists/" + id(s(o, "uri")) + "?fields=uri,type,name,images,owner(display_name)")); if (p != null) r.put(p); } catch (Trouble e) { if (!e.code.equals("missing")) throw e; }
        }
        return r;
    }
    private JSONObject open(String uri) throws Trouble {
        String[] p = uri.split(":");
        if (p.length < 3 || !p[1].matches("album|artist|playlist|track")) throw new Trouble("missing");
        JSONObject i = item(get("/" + p[1] + "s/" + id(uri)));
        if (i == null) throw new Trouble("missing");
        return i;
    }
    private JSONObject songs(JSONObject of, JSONObject with) throws Trouble, JSONException {
        String uri = s(of, "uri");
        if (uri.startsWith("spotify:album:")) return paged(at("/albums/" + id(uri) + "/tracks?limit=50", with), t -> { JSONObject x = song(t); try { return x == null ? null : x.put("album", s(of, "title")).put("album_uri", uri).put("art", s(of, "art")).put("art_small", s(of, "art_small")); } catch (JSONException e) { return x; } });
        if (uri.startsWith("spotify:playlist:")) return paged(at("/playlists/" + id(uri) + "/items?limit=50", with), x -> song(x.optJSONObject("item") != null ? x.optJSONObject("item") : x.optJSONObject("track")));
        throw new Trouble("missing");
    }
    /** Spotify no longer lists an artist's top songs for apps like this one. Its search still knows what is by whom. */
    private JSONArray artistSongs(String uri, String name, int pages) throws Trouble, JSONException {
        JSONArray out = new JSONArray(); Set<String> had = new HashSet<>();
        for (int n = 0; n < pages; n++) {
            JSONObject v = get("/search?type=track&limit=10&offset=" + n * 10 + "&q=" + Http.encode("artist:\"" + name.replace("\"", "") + "\""));
            JSONArray a = v == null ? null : items(v.optJSONObject("tracks"));
            for (int i = 0; a != null && i < a.length(); i++) {
                JSONObject x = song(a.optJSONObject(i));
                // the same song is often there again from another record
                if (x != null && by(x, uri) && had.add(plain(s(x, "title")))) out.put(x);
            }
            if (a == null || a.length() < 10) break;
        }
        return out;
    }
    private static boolean by(JSONObject song, String artist) { JSONArray a = song.optJSONArray("artists"); for (int i = 0; a != null && i < a.length(); i++) if (s(a.optJSONObject(i), "uri").equals(artist)) return true; return false; }
    private static String plain(String title) { return title.toLowerCase(Locale.ROOT).replaceAll(" [-(\\[].*", ""); }

    /**
     * Songs like one. Spotify keeps its song radio and its recommendations to itself, so this mixes what stands
     * beside the artist in the person's own playlists with songs by its artists and by those they record with.
     * People's playlists about the artist close it: they play, whether or not Spotify lets apps read them.
     */
    private JSONArray like(JSONObject song) throws Trouble, JSONException {
        JSONArray who = song.optJSONArray("artists");
        if (who == null || who.length() == 0) throw new Trouble("missing");
        String first = s(who.optJSONObject(0), "uri"), name = s(who.optJSONObject(0), "title");
        List<JSONObject> theirs = new ArrayList<>(), friends = new ArrayList<>(), beside = new ArrayList<>();
        Map<String, String> known = new LinkedHashMap<>(); Set<String> main = new HashSet<>();
        for (int i = 0; i < who.length() && i < 3; i++) {
            main.add(s(who.optJSONObject(i), "uri"));
            add(theirs, artistSongs(s(who.optJSONObject(i), "uri"), s(who.optJSONObject(i), "title"), 2));
        }
        for (JSONObject x : theirs) { JSONArray a = x.getJSONArray("artists"); for (int i = 0; i < a.length(); i++) if (!main.contains(s(a.getJSONObject(i), "uri"))) known.putIfAbsent(s(a.getJSONObject(i), "uri"), s(a.getJSONObject(i), "title")); }
        JSONArray lists = new JSONArray();
        // the rest makes it better, and a part that fails does not take away what is there
        try {
            int n = 0;
            for (Map.Entry<String, String> k : known.entrySet()) if (n++ < 3) add(friends, artistSongs(k.getKey(), k.getValue(), 1));
            for (JSONArray l : ownLists()) {
                boolean fits = false;
                for (int k = 0; k < l.length(); k++) fits |= by(l.getJSONObject(k), first);
                for (int k = 0; fits && k < l.length(); k++) if (!by(l.getJSONObject(k), first)) beside.add(l.getJSONObject(k));
            }
            JSONObject v = get("/search?type=playlist&limit=10&q=" + Http.encode(name));
            JSONArray found = v == null ? null : items(v.optJSONObject("playlists"));
            for (int i = 0; found != null && i < found.length() && lists.length() < 5; i++) {
                JSONObject x = found.optJSONObject(i) == null ? null : item(found.optJSONObject(i));
                if (x != null && s(x, "title").toLowerCase(Locale.ROOT).contains(name.toLowerCase(Locale.ROOT))) lists.put(x.put("artist", "Playlist"));
            }
        } catch (Trouble e) { if (theirs.isEmpty()) throw e; }
        // the song itself, then the kinds in turn, and nobody but its own artists more than three times
        JSONArray out = new JSONArray().put(song); Set<String> had = new HashSet<>(); Map<String, Integer> times = new HashMap<>();
        had.add(plain(s(song, "title")) + s(song, "artist"));
        List<List<JSONObject>> from = List.of(beside, theirs, friends);
        int[] at = new int[3];
        for (boolean more = true; more && out.length() < 40; ) {
            more = false;
            for (int i = 0; i < 3 && out.length() < 40; i++) while (at[i] < from.get(i).size()) {
                JSONObject x = from.get(i).get(at[i]++);
                if (!had.add(plain(s(x, "title")) + s(x, "artist")) || (i != 1 && times.merge(s(x, "artist"), 1, Integer::sum) > 3)) continue;
                out.put(x); more = true; break;
            }
        }
        for (int i = 0; i < lists.length(); i++) out.put(lists.getJSONObject(i));
        return out;
    }
    private static void add(List<JSONObject> to, JSONArray a) throws JSONException { for (int i = 0; i < a.length(); i++) to.add(a.getJSONObject(i)); }
    private List<JSONArray> own; private long ownAt;
    /** The songs of the first few playlists of theirs that Spotify lets this app read, kept for an hour. */
    private synchronized List<JSONArray> ownLists() throws Trouble, JSONException {
        if (own != null && System.currentTimeMillis() - ownAt < 3_600_000) return own;
        List<JSONArray> l = new ArrayList<>();
        JSONArray p = items(get("/me/playlists?limit=30"));
        for (int i = 0, tried = 0; p != null && i < p.length() && l.size() < 8 && tried < 12; i++) {
            JSONObject x = p.optJSONObject(i);
            if (x == null || s(x.optJSONObject("owner"), "display_name").equals("Spotify")) continue;
            tried++;
            try { l.add(songs(new JSONObject().put("uri", s(x, "uri")), new JSONObject()).getJSONArray("items")); } catch (Trouble e) { if (!e.code.equals("missing") && !e.code.equals("forbidden")) throw e; }
        }
        own = l; ownAt = System.currentTimeMillis();
        return l;
    }
    private JSONArray search(String q) throws Trouble, JSONException {
        JSONObject v = get("/search?type=track,album,artist,playlist&limit=6&best_match=true&q=" + Http.encode(q));
        JSONArray out = v == null ? new JSONArray() : each(items(v.optJSONObject("best_match")), Spotify::item);
        // interleaved, so that every kind is near the front
        for (int n = 0; v != null && n < 6; n++) for (String k : new String[] { "tracks", "artists", "albums", "playlists" }) {
            JSONArray a = items(v.optJSONObject(k)); JSONObject i = a == null ? null : item(a.optJSONObject(n));
            boolean had = i == null; for (int m = 0; !had && m < out.length(); m++) had = s(out.getJSONObject(m), "uri").equals(s(i, "uri"));
            if (!had) out.put(i);
        }
        return out;
    }

    // ---- shapes, as in app/src/spotify/mod.rs -----------------------------------------------

    static String s(JSONObject o, String k) { return o == null || o.isNull(k) ? "" : o.optString(k); }
    private static String id(String uri) throws Trouble { String i = uri.substring(uri.lastIndexOf(':') + 1); if (!i.matches("[0-9A-Za-z_-]+")) throw new Trouble("missing"); return i; }
    private static JSONArray items(JSONObject v) { return v == null ? null : v.optJSONArray("items"); }
    private static JSONArray each(JSONArray a, Function<JSONObject, JSONObject> f) {
        JSONArray out = new JSONArray();
        for (int i = 0; a != null && i < a.length(); i++) { JSONObject x = a.optJSONObject(i), y = x == null ? null : f.apply(x); if (y != null) out.put(y); }
        return out;
    }
    private static JSONObject paged(JSONObject v, Function<JSONObject, JSONObject> f) {
        try { return new JSONObject().put("items", each(items(v), f)).put("total", v == null ? 0 : v.optInt("total")).put("next", s(v, "next").isEmpty() ? JSONObject.NULL : s(v, "next")); } catch (JSONException e) { throw new AssertionError(e); }
    }
    private static String names(JSONArray a) {
        List<String> n = new ArrayList<>();
        for (int i = 0; a != null && i < a.length(); i++) { String x = s(a.optJSONObject(i), "name"); if (!x.isEmpty()) n.add(x); }
        return String.join(", ", n);
    }
    /** Spotify lists pictures widest first; the smallest that still covers the size is taken. */
    private static String picture(JSONArray a, int px) {
        if (a == null || a.length() == 0) return "";
        for (int i = a.length() - 1; i >= 0; i--) { JSONObject p = a.optJSONObject(i); if (p != null && (p.isNull("width") ? 640 : p.optInt("width", 640)) >= px) return s(p, "url"); }
        return s(a.optJSONObject(0), "url");
    }
    static JSONObject item(JSONObject v) {
        String uri = s(v, "uri"), sub;
        if (uri.isEmpty()) return null;
        switch (s(v, "type")) {
            case "album": sub = names(v.optJSONArray("artists")); break;
            case "artist": sub = "Artist"; break;
            case "playlist": sub = s(v.optJSONObject("owner"), "display_name"); if (sub.isEmpty()) sub = "Playlist"; break;
            case "track": sub = "Song, " + names(v.optJSONArray("artists")); break;
            default: return null;
        }
        JSONObject from = s(v, "type").equals("track") ? v.optJSONObject("album") : v;
        JSONArray img = from == null ? null : from.optJSONArray("images");
        try { return new JSONObject().put("uri", uri).put("title", s(v, "name")).put("sub", sub).put("art", picture(img, 165)).put("art_small", picture(img, 60)); } catch (JSONException e) { throw new AssertionError(e); }
    }
    private static JSONObject who(JSONObject x) { try { return new JSONObject().put("uri", s(x, "uri")).put("title", s(x, "name")); } catch (JSONException e) { throw new AssertionError(e); } }
    static JSONObject song(JSONObject v) {
        if (s(v, "uri").isEmpty()) return null;
        boolean episode = s(v, "type").equals("episode");
        JSONObject album = v.optJSONObject("album"), from = episode ? v : album;
        JSONArray img = from == null ? null : from.optJSONArray("images");
        try {
            return new JSONObject().put("uri", s(v, "uri")).put("title", s(v, "name")).put("artist", episode ? s(v.optJSONObject("show"), "name") : names(v.optJSONArray("artists"))).put("album", s(album, "name"))
                .put("artists", each(episode ? null : v.optJSONArray("artists"), x -> s(x, "uri").isEmpty() ? null : who(x))).put("album_uri", s(album, "uri"))
                .put("ms", Math.max(0, v.optLong("duration_ms"))).put("art", picture(img, 300)).put("art_small", picture(img, 60));
        } catch (JSONException e) { throw new AssertionError(e); }
    }
    private static JSONObject device(JSONObject v) {
        if (s(v, "name").isEmpty()) return null;
        try { return new JSONObject().put("id", s(v, "id")).put("name", s(v, "name")).put("kind", s(v, "type")).put("active", v.optBoolean("is_active")).put("volume", v.isNull("volume_percent") ? 0 : v.optInt("volume_percent")).put("can_volume", v.optBoolean("supports_volume", true)); } catch (JSONException e) { throw new AssertionError(e); }
    }
}
