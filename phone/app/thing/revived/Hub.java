package thing.revived;

import android.Manifest;
import android.app.Application;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.bluetooth.BluetoothManager;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.media.AudioManager;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.NetworkCapabilities;
import android.net.Uri;
import android.os.BatteryManager;
import android.provider.Telephony;
import android.util.Log;
import android.view.KeyEvent;
import java.io.ByteArrayOutputStream;
import java.util.HashSet;
import java.util.Set;
import java.util.TimeZone;
import org.json.JSONException;
import org.json.JSONObject;
import thing.revived.core.Link;
import thing.revived.core.Phone;
import thing.revived.core.Questions;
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
    private int battery = -1;
    /** The screen, if it is open, to be drawn again when something changes. */
    volatile Runnable screen;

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
    }
    private void online(boolean on) { if (on != online) { online = on; tellStatus(); } }
    private void battery(Intent i) {
        int b = i.getIntExtra(BatteryManager.EXTRA_LEVEL, -1) * 100 / Math.max(1, i.getIntExtra(BatteryManager.EXTRA_SCALE, 100));
        if (b != battery) { battery = b; tellStatus(); }
    }

    // ---- the Car Thing --------------------------------------------------------------------

    void tell(Link.Message m) { Link l = link; if (l != null) l.tell(m); }
    void tell(JSONObject m) { tell(new Link.Message(m)); }
    void tellStatus() { tell(status("status")); changed(); }
    JSONObject status(String news) {
        try {
            return new JSONObject().put("news", news).put("protocol", Link.PROTOCOL).put("version", version()).put("time", System.currentTimeMillis()).put("zone", TimeZone.getDefault().getID())
                .put("battery", battery).put("online", online).put("linked", questions.spotify.linked()).put("days", questions.spotify.daysLeft());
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
    @Override public boolean control(String what, long ms) { Notes n = Notes.now; return n != null && n.control(SPOTIFY, what, ms); }
    @Override public void call(String key, String what) throws Trouble { Notes n = Notes.now; if (n == null || !n.call(key, what)) throw new Trouble("refused"); }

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
        } catch (RuntimeException e) { Log.w("ThingRevived", "waking Spotify: " + e.getClass().getSimpleName()); }
    }
}
