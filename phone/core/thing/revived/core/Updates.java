package thing.revived.core;

import java.io.IOException;
import java.util.Arrays;
import java.util.Base64;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * Newer versions of the Car Thing's app, from this project's releases and nowhere else. This only carries
 * them: the Car Thing itself checks the signature before it uses one.
 */
final class Updates {
    private static final int PART = 128 << 10, LARGEST = 64 << 20;
    private final Phone phone;
    private String version;
    private byte[] app;

    Updates(Phone phone) { this.phone = phone; }
    private String releases() { return phone.base("UPDATE", "https://github.com/amurikurthy/ThingRevived/releases"); }

    /** The newest version's list of facts and the signature under it, or null if nothing was released. */
    Object look() throws IOException, Trouble, JSONException {
        Http.Reply r = Http.get(releases() + "/latest/download/app.txt", 15, 4096);
        if (r.status() == 404) return JSONObject.NULL;
        if (r.status() != 200) throw new Trouble("status " + r.status());
        String v = "";
        for (String l : r.text().split("\n")) if (l.startsWith("version ")) v = l.substring(8);
        return new JSONObject().put("list", r.text()).put("sig", Base64.getEncoder().encodeToString(get(v, "app.sig", 15, 4096)));
    }

    /** All of it is fetched for the first part, and kept until the last. */
    synchronized byte[] part(String v, int at) throws IOException, Trouble {
        if (app == null || !v.equals(version)) { app = get(v, "app.gz", 60, LARGEST); version = v; }
        if (at < 0 || at >= app.length) throw new Trouble("status 404");
        byte[] p = Arrays.copyOfRange(app, at, Math.min(app.length, at + PART));
        if (at + p.length == app.length) app = null;
        return p;
    }

    private byte[] get(String v, String file, int seconds, int limit) throws IOException, Trouble {
        if (!v.matches("\\d{1,4}(\\.\\d{1,4}){1,3}")) throw new Trouble("status 404");
        Http.Reply r = Http.get(releases() + "/download/v" + v + "/" + file, seconds, limit);
        if (r.status() != 200) throw new Trouble("status " + r.status());
        return r.body();
    }
}
