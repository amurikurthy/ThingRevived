package thing.revived;

import android.Manifest;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothSocket;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.os.IBinder;
import android.util.Log;
import java.io.IOException;
import java.util.UUID;
import org.json.JSONObject;
import thing.revived.core.Link;

/** Keeps the connection to the Car Thing while it is near, and ends when it has gone. */
public final class LinkService extends Service {
    private static final String TAG = "ThingRevived";
    /** How long it keeps looking after the Car Thing went away. */
    private static final long PATIENCE = 3 * 60_000;
    private volatile boolean over;
    private volatile long asked;
    private volatile int last;
    private volatile Thread worker;

    /** Starts it if it may run. Safe to call at any time. */
    static void start(Context c) {
        Hub h = Hub.of(c);
        if (!h.may(Manifest.permission.BLUETOOTH_CONNECT) || h.carThing() == null) return;
        try { c.startForegroundService(new Intent(c, LinkService.class)); } catch (RuntimeException e) { Log.w(TAG, "not now: " + e.getClass().getSimpleName()); }
    }

    @Override public IBinder onBind(Intent i) { return null; }
    @Override public int onStartCommand(Intent i, int flags, int id) {
        asked = System.currentTimeMillis();
        last = id;
        Hub.of(this).looking = true;
        boolean on = Hub.of(this).link != null;
        try { startForeground(1, card(on ? "Connected to your Car Thing" : "Looking for your Car Thing"), ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE); } catch (RuntimeException e) { Log.w(TAG, "may not run: " + e.getClass().getSimpleName()); Hub.of(this).looking = worker != null; stopSelf(); return START_NOT_STICKY; }
        if (worker == null) { worker = new Thread(this::work, "link"); worker.start(); } else if (!on) worker.interrupt();
        return START_STICKY;
    }
    @Override public void onDestroy() { over = true; Hub.of(this).looking = false; Link l = Hub.of(this).link; if (l != null) l.close(); if (worker != null) worker.interrupt(); super.onDestroy(); }

    private Notification card(String text) {
        NotificationManager m = getSystemService(NotificationManager.class);
        NotificationChannel c = new NotificationChannel("link", "Connection", NotificationManager.IMPORTANCE_LOW);
        c.setShowBadge(false);
        m.createNotificationChannel(c);
        PendingIntent open = PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class), PendingIntent.FLAG_IMMUTABLE);
        return new Notification.Builder(this, "link").setSmallIcon(R.drawable.small).setContentTitle(text).setContentIntent(open).setOngoing(true).setCategory(Notification.CATEGORY_SERVICE).build();
    }
    private void say(String text) { getSystemService(NotificationManager.class).notify(1, card(text)); }

    /** Asked for on the Car Thing. An app may not open itself, so this is one tap away. */
    private void invite() {
        NotificationManager m = getSystemService(NotificationManager.class);
        m.createNotificationChannel(new NotificationChannel("setup", "Setup", NotificationManager.IMPORTANCE_HIGH));
        PendingIntent open = PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class), PendingIntent.FLAG_IMMUTABLE);
        m.notify(2, new Notification.Builder(this, "setup").setSmallIcon(R.drawable.small).setContentTitle("Link Spotify").setContentText("Tap to finish setting up your Car Thing").setContentIntent(open).setAutoCancel(true).build());
    }

    private void work() {
        Hub h = Hub.of(this);
        long wait = 1000;
        while (!over) {
            BluetoothDevice d = h.carThing();
            if (d != null && h.bluetooth().isEnabled()) {
                try (BluetoothSocket s = d.createRfcommSocketToServiceRecord(UUID.fromString(Link.UUID))) {
                    s.connect();
                    wait = 1000;
                    Log.i(TAG, "connected");
                    talk(h, s);
                } catch (IOException | RuntimeException e) { Log.i(TAG, "link: " + e.getClass().getSimpleName()); }
                if (h.link != null) { h.link = null; h.diary.add("connection lost"); asked = System.currentTimeMillis(); say("Looking for your Car Thing"); h.changed(); }
            }
            if (System.currentTimeMillis() - asked > PATIENCE) break;
            // a fresh sign of the Car Thing cuts the wait short
            try { Thread.sleep(wait); wait = Math.min(wait * 2, 15_000); } catch (InterruptedException e) { wait = 1000; }
        }
        int id = last;
        worker = null;
        h.looking = false;
        // the Car Thing has gone, so this is the moment for a new version that waited
        Update.moment(h);
        // does nothing if it was asked for again in the meantime
        stopSelf(id);
    }

    private void talk(Hub h, BluetoothSocket s) throws IOException {
        Link l = new Link(s.getInputStream(), s.getOutputStream(), new Link.Side() {
            @Override public Link.Message ask(String what, JSONObject with) {
                Link.Message m = h.questions.ask(what, with);
                if (what.startsWith("lyrics.")) h.diary.add(what + ": " + (m.head().has("error") ? m.head().optString("error") : "answered"));
                return m;
            }
            @Override public void news(JSONObject n) { LinkService.this.news(h, n); }
        });
        h.link = l;
        h.playing(); // someone has just turned it on
        say("Connected to your Car Thing");
        h.diary.add("connected");
        h.changed();
        l.run();
    }

    private void news(Hub h, JSONObject n) {
        switch (n.optString("news")) {
            case "hello":
                // the ID typed on the Car Thing before there was this app
                if (h.questions.spotify.clientId().isEmpty()) h.questions.spotify.setClientId(n.optString("client_id"));
                h.matches = n.optInt("protocol") == Link.PROTOCOL;
                h.keep("car_version", n.optString("version"));
                h.keep("car_layout", n.optString("layout"));
                h.tell(h.status("hello"));
                Notes notes = Notes.now;
                if (notes != null) notes.tellAll();
                h.getSpotifyReady();
                h.changed();
                break;
            case "unlink": h.questions.spotify.unlink(); break;
            case "player": { Notes p = Notes.now; if (p != null) p.player(n); break; }
            // Spotify plays on another device, and this phone says nothing of it
            case "silent": h.diary.add("the Car Thing knows of a song on " + n.optString("on", "another device") + " that this phone does not name"); h.getSpotifyReady(true); break;
            case "diary": h.diary.add("Car Thing: " + n.optString("text")); break;
            case "link": if (!h.questions.spotify.linked()) invite(); break;
            default: break;
        }
    }
}
