package thing.revived;

import android.Manifest;
import android.app.Application;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothManager;
import android.content.BroadcastReceiver;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.content.res.AssetFileDescriptor;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.media.AudioManager;
import android.media.browse.MediaBrowser;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.net.Uri;
import android.os.BatteryManager;
import android.os.Handler;
import android.os.Looper;
import android.os.PowerManager;
import android.os.SystemClock;
import android.provider.Telephony;
import android.util.Log;
import android.view.KeyEvent;
import java.io.ByteArrayOutputStream;
import java.io.FileInputStream;
import java.io.IOException;
import java.util.HashSet;
import java.util.Set;
import java.util.TimeZone;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;
import thing.revived.core.Diary;
import thing.revived.core.Link;
import thing.revived.core.Phone;
import thing.revived.core.Plain;
import thing.revived.core.Questions;
import thing.revived.core.Release;
import thing.revived.core.Trouble;

/** What the parts of the app share: the link to the Car Thing, Spotify, and what is kept. */
public final class Hub extends Application implements Phone {
    static final String SPOTIFY = "com.spotify.music";
    private SharedPreferences kept;
    Questions questions;
    /** The connection, while there is one. */
    volatile Link link;
    volatile boolean online;
    /** Whether the Car Thing and this app speak the same way. */
    volatile boolean matches = true;
    /** Whether the connection's service runs: connected, or looking for the Car Thing. */
    volatile boolean looking;
    /** When music last played or something else went on that a break in the connection would disturb. */
    private volatile long inUse;
    private int battery = -1;
    /** The Car Thing's system in this app, and where it starts in the app's file. */
    private JSONObject car;
    private boolean lookedForCar;
    /** The screen, if it is open, to be drawn again when something changes. */
    volatile Runnable screen;
    /** Something to tell the person the next time the screen is drawn. */
    volatile String say;

    static Hub of(Context c) { return (Hub) c.getApplicationContext(); }

    @Override public void onCreate() {
        super.onCreate();
        kept = getSharedPreferences("kept", MODE_PRIVATE);
        questions = new Questions(this);
        ConnectivityManager net = getSystemService(ConnectivityManager.class);
        net.registerDefaultNetworkCallback(new ConnectivityManager.NetworkCallback() {
            @Override public void onCapabilitiesChanged(Network n, NetworkCapabilities c) { online(c.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)); }
            @Override public void onLost(Network n) { online(false); }
        });
        Intent now = registerReceiver(new BroadcastReceiver() { @Override public void onReceive(Context c, Intent i) { battery(i); } }, new IntentFilter(Intent.ACTION_BATTERY_CHANGED), RECEIVER_NOT_EXPORTED);
        if (now != null) battery(now);
        Updater.plan(this);
    }
    private void online(boolean on) { if (on != online) { online = on; tellStatus(); if (on && screen != null) Update.look(this); } }
    private void battery(Intent i) {
        int b = i.getIntExtra(BatteryManager.EXTRA_LEVEL, -1) * 100 / Math.max(1, i.getIntExtra(BatteryManager.EXTRA_SCALE, 100));
        if (b != battery) { battery = b; tellStatus(); }
    }

    // ---- when nobody would notice a restart of this app ------------------------------------

    private static final long STILL = 10 * 60_000;
    @Override public void playing() { inUse = SystemClock.elapsedRealtime(); }
    /**
     * An update ends this app, and with it the connection, for some seconds. That may happen while the Car Thing is away.
     * With one that is always on, it may once nothing has played for ten minutes and the phone's screen is off.
     */
    boolean quiet() {
        if (screen != null || getSystemService(AudioManager.class).getMode() != AudioManager.MODE_NORMAL) return false;
        if (link == null) return !looking;
        Notes n = Notes.now;
        // without notification access there is no telling whether music plays
        return n != null && !n.anythingRuns() && SystemClock.elapsedRealtime() - inUse > STILL && !getSystemService(PowerManager.class).isInteractive();
    }

    // ---- the Car Thing --------------------------------------------------------------------

    void tell(Link.Message m) { Link l = link; if (l != null) l.tell(m); }
    void tell(JSONObject m) { tell(new Link.Message(m)); }
    void tellStatus() { tell(status("status")); changed(); }
    JSONObject status(String news) {
        try {
            return new JSONObject().put("news", news).put("protocol", Link.PROTOCOL).put("version", version()).put("time", System.currentTimeMillis()).put("zone", TimeZone.getDefault().getID())
                .put("battery", battery).put("online", online).put("linked", questions.spotify.linked()).put("days", questions.spotify.daysLeft())
                .put("car", car());
        } catch (JSONException e) { throw new AssertionError(e); }
    }
    String version() { try { return getPackageManager().getPackageInfo(getPackageName(), 0).versionName; } catch (PackageManager.NameNotFoundException e) { return ""; } }
    void changed() { Runnable s = screen; if (s != null) getMainExecutor().execute(s); }

    boolean may(String permission) { return checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED; }
    BluetoothAdapter bluetooth() { return getSystemService(BluetoothManager.class).getAdapter(); }
    /** The Car Thing that was chosen, or a paired one with its name. */
    BluetoothDevice carThing() {
        BluetoothAdapter a = bluetooth();
        if (a == null || !may(Manifest.permission.BLUETOOTH_CONNECT)) return null;
        String at = keep("car_thing");
        BluetoothDevice named = null;
        for (BluetoothDevice d : a.getBondedDevices()) {
            if (d.getAddress().equals(at)) return d;
            if ("ThingRevived".equals(d.getName())) named = d;
        }
        return named;
    }

    // ---- Phone ----------------------------------------------------------------------------

    @Override public String keep(String k) { return kept.getString(k, null); }
    @Override public void keep(String k, String v) { kept.edit().putString(k, v).commit(); }
    @Override public void linkChanged() { tellStatus(); }

    /** The apps whose notifications pop up. At first only the one for text messages. */
    Set<String> apps() {
        Set<String> s = kept.getStringSet("apps", null);
        if (s != null) return new HashSet<>(s);
        Set<String> first = new HashSet<>();
        String sms = Telephony.Sms.getDefaultSmsPackage(this);
        if (sms != null) first.add(sms);
        return first;
    }
    void apps(Set<String> s) { kept.edit().putStringSet("apps", s).apply(); }
    boolean flag(String k, boolean otherwise) { return kept.getBoolean(k, otherwise); }
    void set(String k, boolean on) { kept.edit().putBoolean(k, on).apply(); }

    @Override public byte[] fit(byte[] b, int size) throws Trouble {
        BitmapFactory.Options o = new BitmapFactory.Options();
        o.inJustDecodeBounds = true;
        BitmapFactory.decodeByteArray(b, 0, b.length, o);
        if (o.outWidth <= 0) throw new Trouble("other", 0, "not a picture");
        // small enough as it is: as good as it gets, and quicker
        if (o.outWidth <= size + 8 && o.outHeight <= size + 8 && "image/jpeg".equals(o.outMimeType)) return b;
        o.inJustDecodeBounds = false;
        o.inSampleSize = Math.max(1, Integer.highestOneBit(Math.min(o.outWidth, o.outHeight) / size));
        Bitmap whole = BitmapFactory.decodeByteArray(b, 0, b.length, o);
        if (whole == null) throw new Trouble("other", 0, "not a picture");
        return jpeg(square(whole, size));
    }
    private static Bitmap square(Bitmap b, int size) {
        int s = Math.min(b.getWidth(), b.getHeight());
        Bitmap middle = Bitmap.createBitmap(b, (b.getWidth() - s) / 2, (b.getHeight() - s) / 2, s, s);
        return Bitmap.createScaledBitmap(middle, size, size, true);
    }
    static byte[] jpeg(Bitmap b) { ByteArrayOutputStream o = new ByteArrayOutputStream(); b.compress(Bitmap.CompressFormat.JPEG, 85, o); return o.toByteArray(); }

    @Override public byte[] coverNow(String title, String artist) { Notes n = Notes.now; Bitmap b = n == null ? null : n.cover(title); return b == null ? null : jpeg(square(b, 300)); }
    @Override public boolean plain(byte[] jpeg) {
        Bitmap b = Bitmap.createScaledBitmap(android.graphics.BitmapFactory.decodeByteArray(jpeg, 0, jpeg.length), 24, 24, true);
        int[] p = new int[24 * 24]; b.getPixels(p, 0, 24, 0, 0, 24, 24);
        return Plain.is(p);
    }
    @Override public boolean control(String what, long ms) { Notes n = Notes.now; return n != null && n.control(SPOTIFY, what, ms); }
    @Override public JSONArray upNext() { Notes n = Notes.now; return n == null ? new JSONArray() : n.upNext(); }

    @Override public JSONArray notes() { Notes n = Notes.now; return n == null ? null : n.all(); }
    @Override public byte[] noteIcon(String app) { Notes n = Notes.now; return n == null ? Link.Message.NONE : n.iconOf(app); }

    @Override public synchronized JSONObject car() {
        if (!lookedForCar) {
            lookedForCar = true;
            try (java.io.InputStream in = getAssets().open("car.json")) { car = new JSONObject(new String(in.readAllBytes(), java.nio.charset.StandardCharsets.UTF_8)); } catch (IOException | JSONException e) { /* this build brings none */ }
        }
        return car;
    }
    /** The file lies in the app as it is, so a piece from its middle is read straight from there. */
    @Override public byte[] carPart(long at, int size) throws IOException {
        playing(); // the Car Thing takes its update
        try (AssetFileDescriptor f = getAssets().openFd("car.update"); FileInputStream in = f.createInputStream()) {
            in.skipNBytes(at);
            byte[] b = in.readNBytes(size);
            if (b.length != size) throw new IOException("short");
            return b;
        }
    }
    /** Whether this app brings a newer system than the Car Thing says it has, and one it can take. */
    boolean carIsBehind() {
        JSONObject c = car(); String has = keep("car_version");
        return c != null && has != null && Release.later(c.optString("version"), has) && c.optString("layout").equals(keep("car_layout"));
    }
    @Override public void call(String key, String what) throws Trouble { Notes n = Notes.now; if (n == null || !n.call(key, what)) throw new Trouble("refused"); }

    /**
     * The Car Thing has come. If no player is there yet, Spotify is woken, so that its last song, the cover
     * and the lyrics show up without anyone touching the phone. Its service is tried first, which shows
     * nothing on the phone; the app itself opens only if that brought no player.
     */
    void getSpotifyReady() { getSpotifyReady(false); }
    /**
     * `behind`: a song plays on another device, and Spotify on this phone says nothing of it, or is still at an
     * older one. The Car Thing asks for this again every minute, for as long as that is so.
     */
    void getSpotifyReady(boolean behind) {
        if (!flag("wake_spotify", true) || !installed(SPOTIFY)) { diary.add("Spotify is not to be woken, or not there"); return; }
        if (System.currentTimeMillis() - woken < (behind ? 45_000 : 10 * 60_000)) return;
        Handler h = new Handler(Looper.getMainLooper());
        h.postDelayed(() -> {
            if (link == null || awake(behind)) return;
            woken = System.currentTimeMillis();
            diary.add("waking Spotify's service");
            Runnable let = bindSpotify();
            h.postDelayed(() -> {
                if (link == null || awake(behind) || System.currentTimeMillis() - opened < 10 * 60_000) return;
                opened = System.currentTimeMillis();
                diary.add("opening Spotify");
                wakeSpotify(true);
            }, 5000);
            h.postDelayed(let, 60_000);
        }, 1500);
    }
    private boolean awake(boolean behind) { Notes n = Notes.now; return n == null || (behind ? n.follows(SPOTIFY) || n.anythingPlays() : n.has(SPOTIFY) || n.anythingPlays()); }
    private volatile long woken, opened;
    /** For the report that someone may send. */
    final Diary diary = new Diary();
    String report() {
        String spotify;
        try { spotify = getPackageManager().getPackageInfo(SPOTIFY, 0).versionName; } catch (PackageManager.NameNotFoundException e) { spotify = "not there"; }
        return "ThingRevived report\nApp " + version() + ", Car Thing " + keep("car_version") + ", Android " + android.os.Build.VERSION.RELEASE + ", " + android.os.Build.MODEL + ", Spotify " + spotify
            + "\nNotification access " + (Notes.now != null ? "on" : "off") + ", Spotify library " + (questions.spotify.linked() ? "linked" : "not linked") + ", get Spotify ready " + (flag("wake_spotify", true) ? "on" : "off")
            + "\nUpdates by itself " + (flag(Update.ALONE, true) ? "on" : "off") + (keep("update_last") == null ? "" : ", last: " + keep("update_last")) + "\n\n" + diary.all();
    }
    /** Starts Spotify's own service for media controllers, as a car or a watch does. Gives back how to let go. */
    private Runnable bindSpotify() {
        for (ResolveInfo i : getPackageManager().queryIntentServices(new Intent("android.media.browse.MediaBrowserService").setPackage(SPOTIFY), 0)) {
            MediaBrowser[] b = new MediaBrowser[1];
            b[0] = new MediaBrowser(this, new ComponentName(i.serviceInfo.packageName, i.serviceInfo.name), new MediaBrowser.ConnectionCallback() {
                // Spotify lets only apps it knows look around in it. Being asked is enough to wake it.
                @Override public void onConnectionFailed() { diary.add("Spotify's service answered"); }
                @Override public void onConnected() { diary.add("Spotify's service let us in"); }
            }, null);
            try { b[0].connect(); } catch (RuntimeException e) { diary.add("Spotify's service: " + e.getClass().getSimpleName()); continue; }
            return () -> { try { b[0].disconnect(); } catch (RuntimeException e) { /* it was never there */ } };
        }
        return () -> { };
    }
    boolean installed(String p) { try { getPackageManager().getPackageInfo(p, 0); return true; } catch (PackageManager.NameNotFoundException e) { return false; } }

    @Override public void wakeSpotify(boolean open) {
        try {
            if (open) {
                // allowed from the background because the Car Thing is a companion device and its person pressed Play
                startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse("spotify:")).setPackage(SPOTIFY).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
                return;
            }
            Notes n = Notes.now;
            if (n != null && (n.control(SPOTIFY, "play", 0) || n.anythingPlays())) return;
            // what the play button of a headset does: it wakes the app that played last
            AudioManager a = getSystemService(AudioManager.class);
            a.dispatchMediaKeyEvent(new KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_MEDIA_PLAY));
            a.dispatchMediaKeyEvent(new KeyEvent(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_MEDIA_PLAY));
        } catch (RuntimeException e) { diary.add("waking Spotify: " + e.getClass().getSimpleName()); }
    }
}
