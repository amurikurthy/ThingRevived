import com.sun.net.httpserver.HttpServer;
import java.awt.image.BufferedImage;
import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.InetSocketAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.net.URI;
import java.net.URL;
import java.net.URLDecoder;
import java.nio.charset.StandardCharsets;
import java.util.HashMap;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import javax.imageio.ImageIO;
import org.json.JSONException;
import org.json.JSONObject;
import thing.revived.core.Link;
import thing.revived.core.Phone;
import thing.revived.core.Questions;
import thing.revived.core.Trouble;

/**
 * The phone app without its phone: the same code that talks to the Car Thing and to the services, with
 * stand-ins for what Android does. Usage: Harness PORT CONTROL_PORT SERVICES_URL BYTES_PER_SECOND
 *
 * CONTROL_PORT takes JSON: news to pass on to the Car Thing, or {"set": {...}} to change the phone.
 */
public final class Harness implements Phone {
    static volatile Link link;
    static volatile long stopped;
    static final Map<Long, Integer> pieces = new HashMap<>();
    final Map<String, String> kept = new ConcurrentHashMap<>();
    final JSONObject phone = new JSONObject();
    final StringBuffer log = new StringBuffer();
    final String services;
    Questions questions;
    Harness(String services) { this.services = services; }

    public String keep(String k) { return kept.get(k); }
    public void keep(String k, String v) { kept.put(k, v); if (KEPT != null && !KEPT.isEmpty()) try { java.nio.file.Files.writeString(java.nio.file.Path.of(KEPT), new JSONObject(kept).toString()); } catch (IOException e) { throw new java.io.UncheckedIOException(e); } }
    /** A file, for tests that restart the phone. */
    static final String KEPT = System.getenv("KEPT");
    void remember() throws IOException, JSONException { if (KEPT != null && !KEPT.isEmpty() && new java.io.File(KEPT).exists()) { JSONObject o = new JSONObject(java.nio.file.Files.readString(java.nio.file.Path.of(KEPT))); for (java.util.Iterator<String> i = o.keys(); i.hasNext(); ) { String k = i.next(); kept.put(k, o.getString(k)); } } }
    public byte[] fit(byte[] b, int size) throws Trouble {
        try {
            BufferedImage in = ImageIO.read(new ByteArrayInputStream(b)), out = new BufferedImage(size, size, BufferedImage.TYPE_INT_RGB);
            if (in == null) throw new Trouble("status 404");
            out.createGraphics().drawImage(in.getScaledInstance(size, size, java.awt.Image.SCALE_SMOOTH), 0, 0, null);
            ByteArrayOutputStream o = new ByteArrayOutputStream();
            ImageIO.write(out, "jpg", o);
            return o.toByteArray();
        } catch (IOException e) { throw new Trouble("other", 0, "half a picture"); }
    }
    public byte[] coverNow(String title, String artist) {
        if (!title.equals(phone.optString("title"))) return null;
        try {
            BufferedImage i = new BufferedImage(320, 320, BufferedImage.TYPE_INT_RGB);
            var g = i.createGraphics(); g.setColor(new java.awt.Color(200, 60, 40)); g.fillRect(0, 0, 320, 320); g.setColor(java.awt.Color.WHITE); g.fillOval(80, 80, 160, 160);
            ByteArrayOutputStream o = new ByteArrayOutputStream(); ImageIO.write(i, "png", o); return o.toByteArray();
        } catch (IOException e) { return null; }
    }
    public boolean control(String what, long ms) { log.append("control ").append(what).append('\n'); return phone.optBoolean("spotify"); }
    public void wakeSpotify(boolean open) { log.append("wake ").append(open).append('\n'); }
    public void call(String key, String what) throws Trouble { log.append("call ").append(key).append(' ').append(what).append('\n'); if (key.equals("stuck")) throw new Trouble("refused"); }
    static final String CAR = System.getenv("CAR");
    public org.json.JSONArray upNext() { return phone.optJSONArray("queue") == null ? new org.json.JSONArray() : phone.optJSONArray("queue"); }
    public JSONObject car() { try { return CAR == null ? null : new JSONObject(java.nio.file.Files.readString(java.nio.file.Path.of(CAR, "car.json"))); } catch (IOException | JSONException e) { throw new AssertionError(e); } }
    public byte[] carPart(long at, int size) throws IOException { try (java.io.RandomAccessFile f = new java.io.RandomAccessFile(new java.io.File(CAR, "car.update"), "r")) { byte[] b = new byte[size]; f.seek(at); f.readFully(b); return b; } }
    public void linkChanged() { Link l = link; if (l != null) l.tell(status("status")); }
    public String base(String name, String real) { return services + switch (name) { case "ACCOUNTS" -> "/acc"; case "API" -> "/api"; default -> "/" + name.toLowerCase().replace("lrclib", "lrc"); }; }

    JSONObject status(String news) {
        try { return new JSONObject().put("news", news).put("protocol", Link.PROTOCOL).put("version", "test").put("time", System.currentTimeMillis()).put("zone", "America/New_York")
            .put("battery", phone.optInt("battery", 80)).put("online", phone.optBoolean("online", true)).put("linked", questions.spotify.linked()).put("days", questions.spotify.daysLeft()).put("car", car()); } catch (JSONException e) { throw new AssertionError(e); }
    }

    /** What a person does in the browser: Spotify's page, Agree, and back through docs/index.html. */
    void agree() {
        try {
            HttpURLConnection c = (HttpURLConnection) new URL(questions.spotify.begin()).openConnection();
            c.setInstanceFollowRedirects(false);
            Map<String, String> q = new HashMap<>();
            for (String p : URI.create(c.getHeaderField("Location")).getRawQuery().split("&")) { String[] kv = p.split("=", 2); q.put(kv[0], URLDecoder.decode(kv[1], StandardCharsets.UTF_8)); }
            String wrong = questions.spotify.finish("another~app", q.get("code"), null);
            if (wrong == null) throw new AssertionError("took a sign-in it never started");
            String r = questions.spotify.finish(q.get("state"), q.get("code"), null);
            log.append("linked ").append(r).append('\n');
        } catch (IOException e) { log.append("linked ").append(e).append('\n'); }
    }

    public static void main(String[] a) throws Exception {
        Harness h = new Harness(a[2]);
        h.remember();
        h.questions = new Questions(h);
        int rate = Integer.parseInt(a[3]);
        HttpServer s = HttpServer.create(new InetSocketAddress("127.0.0.1", Integer.parseInt(a[1])), 0);
        s.createContext("/", x -> {
            String b = new String(x.getRequestBody().readAllBytes(), StandardCharsets.UTF_8);
            if (!b.isEmpty()) try {
                JSONObject o = new JSONObject(b);
                if (o.has("set")) { JSONObject v = o.getJSONObject("set"); for (java.util.Iterator<String> i = v.keys(); i.hasNext(); ) { String k = i.next(); h.phone.put(k, v.get(k)); } if (link != null) link.tell(h.status("status")); }
                else if (o.has("icon")) { ByteArrayOutputStream p = new ByteArrayOutputStream(); BufferedImage i = new BufferedImage(48, 48, BufferedImage.TYPE_INT_ARGB); var g = i.createGraphics(); g.setColor(new java.awt.Color(80, 150, 255)); g.fillOval(0, 0, 48, 48); ImageIO.write(i, "png", p); link.tell(new Link.Message(o, p.toByteArray())); }
                else if (link != null) link.tell(o);
            } catch (JSONException e) { throw new IOException(e); }
            byte[] r = h.log.toString().getBytes(StandardCharsets.UTF_8);
            x.sendResponseHeaders(200, r.length); x.getResponseBody().write(r); x.close();
        });
        s.start();
        try (ServerSocket server = new ServerSocket(Integer.parseInt(a[0]), 1, new java.net.InetSocketAddress("127.0.0.1", 0).getAddress())) {
            while (true) {
                Socket c = server.accept();
                c.setTcpNoDelay(true);
                OutputStream slow = new OutputStream() {
                    final OutputStream o = c.getOutputStream();
                    public void write(int b) throws IOException { o.write(b); }
                    public void write(byte[] b, int off, int n) throws IOException { if (rate > 0) try { Thread.sleep(n * 1000L / rate, (int) (n * 1000000000L / rate % 1000000)); } catch (InterruptedException e) { throw new IOException(e); } o.write(b, off, n); }
                    public void close() throws IOException { c.close(); }
                };
                Link l = new Link(c.getInputStream(), slow, new Link.Side() {
                    public Link.Message ask(String what, JSONObject with) { return h.questions.ask(what, with); }
                    public void news(JSONObject n) { try { heard(n); } catch (JSONException e) { throw new AssertionError(e); } }
                    void heard(JSONObject n) throws JSONException {
                        h.log.append("news ").append(n.has("client_id") ? n.put("client_id", n.getString("client_id").length() + " letters") : n).append('\n');
                        switch (n.getString("news")) {
                            case "hello" -> { h.questions.spotify.setClientId(System.getenv("CLIENT_ID")); link.tell(h.status("hello")); }
                            case "link" -> { try { Thread.sleep(1500); } catch (InterruptedException e) { return; } h.agree(); }
                            // a speech service that hears "paper lanterns" once 12 pieces have come, in whatever order
                            case "voice" -> {
                                if (n.has("stop")) { stopped = n.getLong("id"); return; }
                                int k; synchronized (h) { if (n.has("pcm")) pieces.merge(n.getLong("id"), 1, Integer::sum); k = pieces.getOrDefault(n.getLong("id"), 0); if (n.has("end") || !n.has("pcm")) return; }
                                if (java.util.Base64.getDecoder().decode(n.getString("pcm")).length != 3200) throw new AssertionError("a piece of another size");
                                JSONObject o = new JSONObject().put("news", "heard").put("id", n.getLong("id"));
                                if (stopped == n.getLong("id")) return;
                                if (k == 6) link.tell(o.put("text", "paper").put("done", false));
                                if (k == 30) { link.tell(new JSONObject(o.toString()).put("enough", true)); link.tell(o.put("text", "paper lanterns").put("done", true)); }
                            }
                            case "unlink" -> h.questions.spotify.unlink();
                            default -> { }
                        }
                    }
                });
                link = l;
                try { l.run(); } catch (IOException e) { System.err.println("link: " + e); }
                link = null;
            }
        }
    }
}
