package thing.revived.core;

import java.io.IOException;
import java.net.URI;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * Everything the Car Thing can ask. Each question goes to one service, which this app asks itself. There
 * is no question that takes an address, apart from covers, and those may only be at the places where
 * Spotify and the Cover Art Archive keep them.
 */
public final class Questions {
    public final Spotify spotify;
    private final Phone phone;
    /** Covers of the phone's own player, by the name they were given. */
    private final Map<String, byte[]> own = new ConcurrentHashMap<>();
    private volatile String radarHost;
    private final Updates updates;

    public Questions(Phone phone) { this.phone = phone; this.spotify = new Spotify(phone); this.updates = new Updates(phone); }

    public Link.Message ask(String what, JSONObject with) {
        try {
            try {
                Object v = spotify.answer(what, with);
                if (v != null) return value(v);
                switch (what) {
                    case "cover": return picture(cover(with.getString("url"), with.getInt("size")));
                    case "cover.now": return value(coverNow(with.optString("title"), with.optString("artist")));
                    case "cover.search": return value(new JSONObject(get(phone.base("MB", "https://musicbrainz.org") + "/ws/2/" + (with.getString("of").equals("releases") ? "release" : "recording") + "?fmt=json&limit=6&query=" + Http.encode(with.getString("query")), 20).text()));
                    case "lyrics.search": return value(words(new JSONArray(get(lyrics("search", with), 8).text()), with.optLong("secs")));
                    case "lyrics.get": return value(word(new JSONObject(get(lyrics("get", with) + "&album_name=" + Http.encode(with.optString("album")) + "&duration=" + with.optLong("secs"), 15).text())));
                    case "weather": return value(new JSONObject(get(weather(with), 20).text()));
                    case "town": return value(new JSONObject(get(phone.base("GEO", "https://geocoding-api.open-meteo.com") + "/v1/search?count=8&name=" + Http.encode(with.getString("name")), 12).text()));
                    case "radar.list": return value(radar());
                    case "radar.picture": return picture(get(radarPicture(with), 20).body());
                    case "map.tile": return picture(get(phone.base("MAP", "https://tile.openstreetmap.org") + "/" + within(with.getInt("z"), 0, 9) + "/" + within(with.getInt("x"), 0, 511) + "/" + within(with.getInt("y"), 0, 511) + ".png", 20).body());
                    case "update.look": return value(updates.look());
                    case "update.part": return picture(updates.part(with.getString("version"), with.getInt("at")));
                    case "call": phone.call(with.getString("key"), with.getString("do")); return value(true);
                    default: throw new Trouble("unknown");
                }
            } catch (IOException e) { throw new Trouble("other", 0, what + ": " + e.getClass().getSimpleName()); } catch (JSONException | ClassCastException e) { throw new Trouble("other", 0, what + ": unexpected answer"); }
        } catch (Trouble e) {
            try { return new Link.Message(new JSONObject().put("error", e.code).put("wait", e.wait).put("text", e.getMessage() == null ? "" : e.getMessage())); } catch (JSONException x) { throw new AssertionError(x); }
        }
    }

    private static Link.Message value(Object v) throws JSONException { return new Link.Message(new JSONObject().put("value", v)); }
    private static Link.Message picture(byte[] b) { return new Link.Message(new JSONObject(), b); }
    private static int within(int v, int lo, int hi) throws Trouble { if (v < lo || v > hi) throw new Trouble("status 404"); return v; }

    private Http.Reply get(String url, int seconds) throws IOException, Trouble {
        Http.Reply r = Http.get(url, seconds, 4 << 20);
        if (r.status() != 200) throw new Trouble("status " + r.status());
        return r;
    }

    // ---- covers ---------------------------------------------------------------------------

    private byte[] cover(String url, int size) throws IOException, Trouble {
        within(size, 16, 640);
        if (url.startsWith("phone:")) { byte[] b = own.get(url); if (b == null) throw new Trouble("status 404"); return phone.fit(b, size); }
        URI u; try { u = URI.create(url); } catch (IllegalArgumentException e) { throw new Trouble("status 404"); }
        String host = u.getHost() == null ? "" : u.getHost();
        boolean known = "https".equals(u.getScheme()) && (host.endsWith(".scdn.co") || host.endsWith(".spotifycdn.com") || host.equals("coverartarchive.org"));
        for (String n : new String[] { "API", "CAA" }) { String b = phone.base(n, ""); known |= !b.isEmpty() && url.startsWith(b.substring(0, b.indexOf('/', 8))); }
        if (!known) throw new Trouble("status 404");
        return phone.fit(get(url, 20).body(), size);
    }
    /** Named after what is in it, so that the Car Thing can keep it. */
    private Object coverNow(String title, String artist) {
        byte[] b = phone.coverNow(title, artist);
        if (b == null) return JSONObject.NULL;
        String name = "phone:" + Integer.toHexString(java.util.Arrays.hashCode(b)) + "-" + b.length;
        if (own.size() > 12) own.clear();
        own.put(name, b);
        return name;
    }

    // ---- lyrics ---------------------------------------------------------------------------

    private String lyrics(String how, JSONObject with) throws JSONException { return phone.base("LRCLIB", "https://lrclib.net") + "/api/" + how + "?track_name=" + Http.encode(with.getString("title")) + "&artist_name=" + Http.encode(with.optString("artist")); }
    /** Which one fits is decided on the Car Thing. Only those of the right length are worth sending. */
    private static JSONArray words(JSONArray a, long secs) throws JSONException {
        JSONArray out = new JSONArray();
        for (int i = 0; i < a.length() && out.length() < 8; i++) { JSONObject o = a.getJSONObject(i); if (secs == 0 || Math.abs((long) o.optDouble("duration", 0) - secs) <= 3) out.put(word(o)); }
        return out;
    }
    private static JSONObject word(JSONObject o) throws JSONException {
        JSONObject r = new JSONObject();
        for (String k : new String[] { "trackName", "name", "artistName", "albumName", "duration", "instrumental", "syncedLyrics" }) if (!o.isNull(k)) r.put(k, o.get(k));
        if (Spotify.s(o, "syncedLyrics").isEmpty() && !o.isNull("plainLyrics")) r.put("plainLyrics", o.get("plainLyrics"));
        return r;
    }

    // ---- weather --------------------------------------------------------------------------

    /** Two decimals, about a kilometre: enough for weather, not an address. */
    private static String place(JSONObject with, String k, int most) throws JSONException, Trouble { String v = with.getString(k); if (!v.matches("-?\\d{1,3}\\.\\d{1,2}") || Math.abs(Double.parseDouble(v)) > most) throw new Trouble("status 400"); return v; }
    private String weather(JSONObject with) throws JSONException, Trouble {
        return phone.base("METEO", "https://api.open-meteo.com") + "/v1/forecast?latitude=" + place(with, "lat", 90) + "&longitude=" + place(with, "lon", 180)
            + "&current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code,is_day&hourly=temperature_2m,weather_code,is_day,precipitation_probability&forecast_hours=9"
            + "&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max&forecast_days=6&timezone=auto&"
            + (with.optBoolean("fahrenheit") ? "temperature_unit=fahrenheit&wind_speed_unit=mph" : "temperature_unit=celsius&wind_speed_unit=kmh");
    }
    private JSONObject radar() throws IOException, Trouble, JSONException {
        JSONObject v = new JSONObject(get(phone.base("RADAR", "https://api.rainviewer.com") + "/public/weather-maps.json", 15).text());
        String host = v.getString("host");
        if (!host.matches("https://[a-z0-9.-]+\\.rainviewer\\.com") && phone.base("RADAR", "").isEmpty()) throw new Trouble("other", 0, "unexpected picture address");
        radarHost = host;
        return v;
    }
    private String radarPicture(JSONObject with) throws IOException, Trouble, JSONException {
        if (radarHost == null) radar();
        String path = with.getString("path");
        if (!path.matches("/v2/radar/[A-Za-z0-9_-]+")) throw new Trouble("status 404");
        return radarHost + path + "/512/" + within(with.getInt("zoom"), 0, 7) + "/" + place(with, "lat", 90) + "/" + place(with, "lon", 180) + "/2/1_1.png";
    }
}
