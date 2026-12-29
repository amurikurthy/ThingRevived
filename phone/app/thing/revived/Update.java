package thing.revived;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInstaller;
import android.util.Log;
import java.io.File;
import java.io.IOException;
import java.io.OutputStream;
import java.nio.file.Files;
import java.util.function.IntConsumer;
import thing.revived.core.Release;

/**
 * Newer versions of this app, which bring the Car Thing's along. Android installs one only if it was signed with
 * the same key as this one. An app may update itself without a tap, but Android keeps the last word: if it wants
 * one, a silent notification leads to its question.
 */
final class Update {
    /** The switch for updates without anyone. */
    static final String ALONE = "update_alone";
    /** The version that is left to the person, because Android asked for a tap or didn't take it. */
    private static final String LEFT = "update_left";
    /** Android gives up on a question that nobody answers after three days. */
    private static final long ASKS_FOR = 3 * 86_400_000L;
    private static final long EVERY = 15 * 60_000L;
    private static final int NOTE = 3;
    /** The try that counts. One that made room for it still reports that it was given up. */
    private static final String TRY = "update_try";
    /** A newer version, once one was found. */
    static volatile Release found;
    /** What to show while it works, or null. */
    static volatile String busy;
    private static volatile long looked;

    /** Whether this version will go in without anyone. */
    static boolean alone(Hub h, Release r) { return h.flag(ALONE, true) && !r.version.equals(h.keep(LEFT)); }

    /** The app was opened. */
    static void look(Hub h) {
        if (!h.online || System.currentTimeMillis() - looked < EVERY) return;
        looked = System.currentTimeMillis();
        new Thread(() -> { try { found = Release.newer(h, h.version()); h.changed(); moment(h); } catch (IOException e) { looked = 0; Log.i("ThingRevived", "looking for updates: " + e.getClass().getSimpleName()); } }, "look").start();
    }
    /** A good time may be near, for a version that was found. */
    static void moment(Hub h) { Release r = found; if (r != null && alone(h, r)) Updater.later(h, 60_000); }

    /** The button. */
    static void install(Hub h) {
        Release r = found;
        if (r == null || busy != null) return;
        busy = "Getting it…"; h.changed();
        h.getSystemService(NotificationManager.class).cancel(NOTE);
        new Thread(() -> {
            try { put(h, r, file(h, r, p -> { busy = "Getting it, " + p + "%"; h.changed(); }), false); }
            catch (IOException | RuntimeException e) { Log.w("ThingRevived", "update: " + e); h.say = "The update didn’t arrive. Try again on a better connection."; }
            busy = null; h.changed();
        }, "get").start();
    }

    /** One step without anyone. True if there is a version that has to wait for a quieter moment. */
    static boolean step(Hub h, boolean lookAgain) throws IOException {
        if (!h.flag(ALONE, true)) return false;
        if (lookAgain || found == null) { found = Release.newer(h, h.version()); h.changed(); }
        Release r = found;
        if (r == null) { clear(h, null); return false; }
        if (!alone(h, r)) return false;
        File f = file(h, r, p -> { });
        if (!h.quiet()) return true;
        h.diary.add("update " + r.version + " goes in by itself");
        put(h, r, f, true);
        return false;
    }

    /** The version's file, from the last time or fetched now. */
    private static synchronized File file(Hub h, Release r, IntConsumer far) throws IOException {
        File f = new File(h.getCacheDir(), "update-" + r.version + ".apk");
        clear(h, f);
        if (f.length() != r.size) r.get(f, far);
        return f;
    }
    private static void clear(Hub h, File but) {
        File[] old = h.getCacheDir().listFiles((d, n) -> n.startsWith("update-"));
        if (old != null) for (File o : old) if (!o.equals(but)) o.delete();
    }

    private static synchronized void put(Hub h, Release r, File f, boolean alone) throws IOException {
        PackageInstaller p = h.getPackageManager().getPackageInstaller();
        // an earlier question that nobody answered
        for (PackageInstaller.SessionInfo s : p.getMySessions()) try { p.abandonSession(s.getSessionId()); } catch (RuntimeException e) { /* it has just ended */ }
        PackageInstaller.SessionParams how = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        how.setAppPackageName(h.getPackageName()); how.setSize(r.size);
        how.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED);
        int id = p.createSession(how);
        try (PackageInstaller.Session s = p.openSession(id)) {
            try (OutputStream out = s.openWrite("app", 0, r.size)) { Files.copy(f.toPath(), out); s.fsync(out); }
            Intent done = new Intent(h, Done.class).putExtra("version", r.version).putExtra("alone", alone).putExtra("try", id);
            h.keep(TRY, "" + id);
            s.commit(PendingIntent.getBroadcast(h, id, done, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_MUTABLE).getIntentSender());
        } catch (IOException | RuntimeException e) { p.abandonSession(id); throw e; }
    }

    /**
     * Android says how it went, or that it wants the person's word first. After a success this runs in the new version,
     * so its name has to stay.
     */
    public static final class Done extends BroadcastReceiver {
        /** Set when Android turned it down because of its rule for developers who aren't registered with Google. */
        private static final String UNVERIFIED = "android.content.pm.extra.DEVELOPER_VERIFICATION_FAILURE_REASON";

        @Override public void onReceive(Context c, Intent i) {
            Hub h = Hub.of(c);
            int how = i.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
            if (i.hasExtra("try") && !("" + i.getIntExtra("try", 0)).equals(h.keep(TRY))) return;
            // 0.3.6 and before didn’t say which
            String version = i.hasExtra("version") ? i.getStringExtra("version") : h.version();
            boolean alone = i.getBooleanExtra("alone", false);
            NotificationManager m = h.getSystemService(NotificationManager.class);
            if (how == PackageInstaller.STATUS_PENDING_USER_ACTION) {
                Intent ask = i.getParcelableExtra(Intent.EXTRA_INTENT, Intent.class);
                if (ask == null) return;
                // a page of Settings that an earlier question led to may still lie on top of it
                ask.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK);
                if (!alone && h.screen != null) { c.startActivity(ask); return; }
                last(h, version, "Android wants a tap");
                h.keep(LEFT, version);
                m.createNotificationChannel(new NotificationChannel("update", "Updates", NotificationManager.IMPORTANCE_LOW));
                m.notify(NOTE, new Notification.Builder(h, "update").setSmallIcon(R.drawable.small).setContentTitle("ThingRevived " + version + " is ready").setContentText("Android wants your OK for this one. Tap to install it.")
                    .setContentIntent(PendingIntent.getActivity(h, NOTE, ask, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE)).setAutoCancel(true).setTimeoutAfter(ASKS_FOR).build());
                return;
            }
            m.cancel(NOTE);
            if (how == PackageInstaller.STATUS_SUCCESS) { last(h, version, alone ? "went in by itself" : "installed"); clear(h, null); return; }
            last(h, version, "Android said " + how + ", " + i.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE));
            // no room now may be room tomorrow, and the same goes for a check that found no network. The rest would end the same way again
            if (alone && how != PackageInstaller.STATUS_FAILURE_STORAGE && i.getIntExtra(UNVERIFIED, 0) != 1) h.keep(LEFT, version);
            if (i.hasExtra(UNVERIFIED)) h.say = "Android didn’t install version " + version + ", because its developer isn’t registered with Google. You can allow such apps in the phone’s Developer options.";
            else if (how != PackageInstaller.STATUS_FAILURE_ABORTED) h.say = "Android didn’t install version " + version + ".";
            h.changed();
        }
        private static void last(Hub h, String version, String what) { h.keep("update_last", version + " " + what); h.diary.add("update " + version + ": " + what); }
    }
}
