package thing.revived.core;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.util.HashMap;
import java.util.PriorityQueue;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.zip.GZIPInputStream;
import java.util.zip.GZIPOutputStream;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * One connection to the Car Thing. It asks for things by name and gets answers; either side can also
 * tell news. The same, from the other side, and what goes over the wire, is in app/src/link.rs.
 */
public final class Link {
    public static final String UUID = "7d1f7c3a-5e0b-4d57-9a39-6b1d2c0e8f42";
    public static final int PROTOCOL = 1;
    private static final byte ASK = 1, ANSWER = 2, NEWS = 3, PING = 4, PONG = 5, LAST = 1, PACKED = 2;
    private static final int PIECE = 4096, LARGEST = 4 << 20;

    /** An answer or news: JSON, and a picture for some. */
    public record Message(JSONObject head, byte[] blob) {
        public static final byte[] NONE = new byte[0];
        public Message(JSONObject head) { this(head, NONE); }
    }
    public interface Side {
        Message ask(String what, JSONObject with);
        void news(JSONObject news);
    }

    /** What waits to be sent. Small things overtake pictures between two pieces. */
    private static final class Outgoing implements Comparable<Outgoing> {
        final byte kind, flags; final int id; final byte[] body; final long order; int sent;
        Outgoing(byte kind, byte flags, int id, byte[] body, long order) { this.kind = kind; this.flags = flags; this.id = id; this.body = body; this.order = order; }
        int rank() { return body.length <= 3 * PIECE ? 0 : 1; }
        @Override public int compareTo(Outgoing o) { return rank() != o.rank() ? Integer.compare(rank(), o.rank()) : Long.compare(order, o.order); }
    }

    private final DataInputStream in;
    private final OutputStream out;
    private final Side side;
    private final PriorityQueue<Outgoing> queue = new PriorityQueue<>();
    private final ExecutorService work = Executors.newFixedThreadPool(8, r -> { Thread t = new Thread(r, "answer"); t.setDaemon(true); return t; });
    private long order;
    private boolean over;

    public Link(InputStream in, OutputStream out, Side side) { this.in = new DataInputStream(in); this.out = out; this.side = side; }

    public void tell(JSONObject news) { tell(new Message(news)); }
    public void tell(Message news) { send(NEWS, 0, news); }

    private void send(byte kind, int id, Message m) {
        byte[] body = Message.NONE; byte flags = 0;
        if (m != null) {
            byte[] head = m.head.toString().getBytes(StandardCharsets.UTF_8);
            body = ByteBuffer.allocate(4 + head.length + m.blob.length).putInt(head.length).put(head).put(m.blob).array();
            // pictures are packed already
            if (m.blob.length == 0 && body.length > 600) { byte[] z = pack(body); if (z.length < body.length) { body = z; flags = PACKED; } }
        }
        synchronized (queue) { if (over) return; queue.add(new Outgoing(kind, flags, id, body, order++)); queue.notifyAll(); }
    }

    /** Runs until the connection ends. */
    public void run() throws IOException {
        Thread writer = new Thread(this::write, "link-out"); writer.setDaemon(true); writer.start();
        try { read(); } finally { close(); work.shutdownNow(); }
    }
    public void close() {
        synchronized (queue) { over = true; queue.clear(); queue.notifyAll(); }
        try { out.close(); } catch (IOException ignored) { }
        try { in.close(); } catch (IOException ignored) { }
    }

    private void write() {
        try {
            while (true) {
                Outgoing o; byte[] p; 
                synchronized (queue) {
                    if (queue.isEmpty() && !over) queue.wait(10_000);
                    if (over) return;
                    // the Car Thing takes half a minute of silence for the end
                    if (queue.isEmpty()) queue.add(new Outgoing(PING, (byte) 0, 0, Message.NONE, order++));
                    o = queue.poll();
                    int n = Math.min(PIECE, o.body.length - o.sent);
                    boolean last = o.sent + n == o.body.length;
                    p = ByteBuffer.allocate(8 + n).put(o.kind).put((byte) (o.flags | (last ? LAST : 0))).putShort((short) n).putInt(o.id).put(o.body, o.sent, n).array();
                    o.sent += n;
                    if (!last) queue.add(o);
                }
                out.write(p);
                out.flush();
            }
        } catch (IOException | InterruptedException e) { close(); }
    }

    private void read() throws IOException {
        HashMap<Long, ByteArrayOutputStream> parts = new HashMap<>();
        while (true) {
            byte kind = in.readByte(), flags = in.readByte();
            int n = in.readUnsignedShort(), id = in.readInt();
            if (n > PIECE || kind < ASK || kind > PONG) throw new IOException("not our protocol");
            byte[] b = new byte[n];
            in.readFully(b);
            if (kind == PING) { send(PONG, id, null); continue; }
            if (kind == PONG) continue;
            long key = (long) kind << 32 | id & 0xffffffffL;
            ByteArrayOutputStream whole = parts.computeIfAbsent(key, k -> new ByteArrayOutputStream());
            whole.write(b, 0, n);
            if (whole.size() > LARGEST) throw new IOException("too large");
            if ((flags & LAST) == 0) continue;
            parts.remove(key);
            JSONObject head;
            try { head = head(whole.toByteArray(), (flags & PACKED) != 0); } catch (IOException e) { throw e; } catch (Exception e) { throw new IOException("not our protocol", e); }
            work.execute(() -> {
                if (kind == NEWS) { side.news(head); return; }
                JSONObject with = head.optJSONObject("with");
                send(ANSWER, id, side.ask(head.optString("ask"), with == null ? new JSONObject() : with));
            });
        }
    }

    private static JSONObject head(byte[] b, boolean packed) throws IOException, JSONException {
        if (packed) try (GZIPInputStream z = new GZIPInputStream(new ByteArrayInputStream(b))) { b = Http.all(z, LARGEST); }
        int n = ByteBuffer.wrap(b).getInt();
        return new JSONObject(new String(b, 4, n, StandardCharsets.UTF_8));
    }
    private static byte[] pack(byte[] b) {
        ByteArrayOutputStream o = new ByteArrayOutputStream();
        try (GZIPOutputStream z = new GZIPOutputStream(o)) { z.write(b); } catch (IOException e) { return b; }
        return o.toByteArray();
    }
}
