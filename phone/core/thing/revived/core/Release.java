package thing.revived.core;

import java.io.IOException;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** Looks for a newer version of this app where the project publishes them. Nothing about the phone is sent. */
public final class Release {
    public final String version, file;
    public final long size;
    private Release(String version, String file, long size) { this.version = version; this.file = file; this.size = size; }

    static final String AT = "https://api.github.com";
    static final String FILES = "https://github.com/amurikurthy/ThingRevived/releases/download/";

    /** The newest one, or null if it isn't newer than `mine`. */
    public static Release newer(Phone phone, String mine) throws IOException {
        Http.Reply r = Http.get(phone.base("RELEASES", AT) + "/repos/amurikurthy/ThingRevived/releases/latest", 15, 1 << 20);
        // nothing has been published yet
        if (r.status() == 404) return null;
        if (r.status() != 200) throw new IOException("status " + r.status());
        try {
            JSONObject o = new JSONObject(r.text());
            String v = o.getString("tag_name").replaceFirst("^v", "");
            if (!later(v, mine)) return null;
            JSONArray files = o.getJSONArray("assets");
            for (int i = 0; i < files.length(); i++) {
                JSONObject f = files.getJSONObject(i);
                String at = f.getString("browser_download_url");
                if (f.getString("name").endsWith(".apk") && (at.startsWith(FILES) || !phone.base("RELEASES", "").isEmpty())) return new Release(v, at, f.getLong("size"));
            }
            return null;
        } catch (JSONException e) { throw new IOException("unexpected answer"); }
    }
    /** Whether version `a` came after `b`. */
    public static boolean later(String a, String b) {
        String[] x = a.split("\\."), y = b.split("\\.");
        for (int i = 0; i < Math.max(x.length, y.length); i++) { int d = part(x, i) - part(y, i); if (d != 0) return d > 0; }
        return false;
    }
    private static int part(String[] v, int i) { try { return i < v.length ? Integer.parseInt(v[i]) : 0; } catch (NumberFormatException e) { return 0; } }
}
