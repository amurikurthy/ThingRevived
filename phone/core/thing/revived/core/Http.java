package thing.revived.core;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;

/** The few requests this app makes. */
final class Http {
    /** Names the app and nothing about its user, as LRCLIB and MusicBrainz ask. */
    static final String AGENT = "ThingRevived/0.3 (+https://github.com/amurikurthy/ThingRevived)";
    record Reply(int status, byte[] body, String retryAfter) { String text() { return new String(body, StandardCharsets.UTF_8); } }

    static Reply get(String url, int seconds, int limit) throws IOException { return send("GET", url, null, null, null, seconds, limit); }

    static Reply send(String method, String url, String bearer, String type, String body, int seconds, int limit) throws IOException {
        HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
        c.setConnectTimeout(8000);
        c.setReadTimeout(seconds * 1000);
        c.setRequestMethod(method);
        c.setRequestProperty("User-Agent", AGENT);
        if (bearer != null) c.setRequestProperty("Authorization", "Bearer " + bearer);
        if (type != null) c.setRequestProperty("Content-Type", type);
        if (!method.equals("GET") && !method.equals("DELETE")) {
            byte[] b = body == null ? new byte[0] : body.getBytes(StandardCharsets.UTF_8);
            c.setDoOutput(true);
            c.setFixedLengthStreamingMode(b.length);
            c.getOutputStream().write(b);
        }
        int status = c.getResponseCode();
        try (InputStream in = status >= 400 ? c.getErrorStream() : c.getInputStream()) {
            byte[] b = in == null ? new byte[0] : all(in, limit);
            // half a picture would look like a whole one
            if (b.length < c.getContentLengthLong()) throw new IOException("cut off");
            return new Reply(status, b, c.getHeaderField("Retry-After"));
        }
    }

    static byte[] all(InputStream in, int limit) throws IOException {
        ByteArrayOutputStream o = new ByteArrayOutputStream();
        byte[] b = new byte[16384];
        for (int n; (n = in.read(b)) > 0; ) { o.write(b, 0, n); if (o.size() > limit) throw new IOException("too large"); }
        return o.toByteArray();
    }

    static String encode(String s) {
        try { return URLEncoder.encode(s, "UTF-8").replace("+", "%20"); } catch (java.io.UnsupportedEncodingException e) { throw new AssertionError(e); }
    }
}
