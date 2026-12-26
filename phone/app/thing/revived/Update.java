package thing.revived;

import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInstaller;
import android.util.Log;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import thing.revived.core.Release;

/**
 * Newer versions of this app, which bring the Car Thing's along. Android installs one only if it was signed
 * with the same key as this one, and asks first.
 */
final class Update {
    private static final long EVERY = 6 * 3600_000L;
    /** A newer version, once one was found. */
    static volatile Release found;
    /** What to show while it works, or null. */
    static volatile String busy;
    private static volatile long looked;

    static void look(Hub h) {
        if (!h.online || System.currentTimeMillis() - looked < EVERY) return;
        looked = System.currentTimeMillis();
        new Thread(() -> { try { found = Release.newer(h, h.version()); h.changed(); } catch (IOException e) { looked = 0; Log.i("ThingRevived", "looking for updates: " + e.getClass().getSimpleName()); } }, "look").start();
    }
    static void install(Hub h) {
        Release r = found;
        if (r == null || busy != null) return;
        busy = "Getting it…"; h.changed();
        new Thread(() -> { try { get(h, r); busy = null; } catch (IOException | RuntimeException e) { busy = null; Log.w("ThingRevived", "update: " + e); h.say = "The update didn’t arrive. Try again on a better connection."; } h.changed(); }, "get").start();
    }
    private static void get(Hub h, Release r) throws IOException {
        PackageInstaller p = h.getPackageManager().getPackageInstaller();
        PackageInstaller.SessionParams how = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        how.setAppPackageName(h.getPackageName()); how.setSize(r.size);
        int id = p.createSession(how);
        try (PackageInstaller.Session s = p.openSession(id)) {
            HttpURLConnection c = (HttpURLConnection) new URL(r.file).openConnection();
            c.setConnectTimeout(10_000); c.setReadTimeout(30_000);
            if (c.getResponseCode() != 200) throw new IOException("status " + c.getResponseCode());
            long done = 0, told = 0;
            try (InputStream in = c.getInputStream(); OutputStream out = s.openWrite("app", 0, r.size)) {
                byte[] b = new byte[1 << 16];
                for (int n; (n = in.read(b)) > 0; ) { out.write(b, 0, n); done += n; if (done - told > r.size / 20) { told = done; busy = "Getting it, " + done * 100 / Math.max(1, r.size) + "%"; h.changed(); } }
                s.fsync(out);
            }
            if (done != r.size) throw new IOException("not whole");
            s.commit(PendingIntent.getBroadcast(h, 0, new Intent(h, Done.class), PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_MUTABLE).getIntentSender());
        } catch (IOException | RuntimeException e) { p.abandonSession(id); throw e; }
    }
    /** Android wants the person's word before it installs, and says how it went. */
    public static final class Done extends BroadcastReceiver {
        @Override public void onReceive(Context c, Intent i) {
            int how = i.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
            Intent ask = i.getParcelableExtra(Intent.EXTRA_INTENT, Intent.class);
            if (how == PackageInstaller.STATUS_PENDING_USER_ACTION && ask != null) { c.startActivity(ask.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)); return; }
            if (how != PackageInstaller.STATUS_SUCCESS && how != PackageInstaller.STATUS_FAILURE_ABORTED) { Hub.of(c).say = "Android didn’t install the update."; Hub.of(c).changed(); }
        }
    }
}
