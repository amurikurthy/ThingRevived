package thing.revived.core;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.math.BigInteger;
import java.net.HttpURLConnection;
import java.net.URL;
import java.security.DigestInputStream;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.function.IntConsumer;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** Looks for a newer version of this app where the project publishes them. Nothing about the phone is sent. */
public final class Release {
    public final String version, file;
    public final long size;
    /** What GitHub worked out when the file was put there: "sha256:…", or nothing. */
    private final String digest;
    private Release(String version, String file, long size, String digest) { this.version = version; this.file = file; this.size = size; this.digest = digest; }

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
                if (f.getString("name").endsWith(".apk") && (at.startsWith(FILES) || !phone.base("RELEASES", "").isEmpty())) return new Release(v, at, f.getLong("size"), f.optString("digest"));
            }
            return null;
        } catch (JSONException e) { throw new IOException("unexpected answer"); }
    }
    /** Fetches it, and leaves nothing behind unless it came whole. `far` hears how far it is, in percent. */
    public void get(File to, IntConsumer far) throws IOException {
        File part = new File(to.getPath() + ".part");
        try {
            HttpURLConnection c = (HttpURLConnection) new URL(file).openConnection();
            c.setConnectTimeout(10_000); c.setReadTimeout(30_000);
            c.setRequestProperty("User-Agent", Http.AGENT);
            if (c.getResponseCode() != 200) throw new IOException("status " + c.getResponseCode());
            MessageDigest sum = MessageDigest.getInstance("SHA-256");
            long done = 0, told = 0;
            try (InputStream in = new DigestInputStream(c.getInputStream(), sum); OutputStream out = new FileOutputStream(part)) {
                byte[] b = new byte[1 << 16];
                for (int n; (n = in.read(b)) > 0; ) {
                    if ((done += n) > size) break;
                    out.write(b, 0, n);
                    if (done - told > size / 20) { told = done; far.accept((int) (done * 100 / size)); }
                }
            }
            if (done != size) throw new IOException("not whole");
            if (digest.startsWith("sha256:") && !digest.equals("sha256:" + String.format("%064x", new BigInteger(1, sum.digest())))) throw new IOException("not what was published");
            if (!part.renameTo(to)) throw new IOException("no room");
        } catch (NoSuchAlgorithmException e) { throw new AssertionError(e); } finally { part.delete(); }
    }
    /** Whether version `a` came after `b`. */
    public static boolean later(String a, String b) {
        String[] x = a.split("\\."), y = b.split("\\.");
        for (int i = 0; i < Math.max(x.length, y.length); i++) { int d = part(x, i) - part(y, i); if (d != 0) return d > 0; }
        return false;
    }
    private static int part(String[] v, int i) { try { return i < v.length ? Integer.parseInt(v[i]) : 0; } catch (NumberFormatException e) { return 0; } }
}
