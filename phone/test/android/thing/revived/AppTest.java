package thing.revived;

import static org.junit.Assert.*;
import android.Manifest;
import android.app.*;
import android.content.*;
import android.graphics.*;
import android.os.*;
import android.view.*;
import android.widget.*;
import java.io.*;
import org.junit.*;
import org.junit.runner.RunWith;
import org.robolectric.*;
import org.robolectric.annotation.*;

/** The app's own classes, run on Android 16's code by Robolectric. phone/test.sh starts it and keeps the pictures. */
@RunWith(RobolectricTestRunner.class)
@Config(sdk = 36, qualifiers = "w448dp-h997dp-night-xxhdpi", application = Hub.class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
public class AppTest {
    static void shoot(Activity a, String name) throws IOException {
        int w = 1344;
        View page = ((ViewGroup) a.findViewById(android.R.id.content)).getChildAt(0);
        View in = page instanceof ScrollView ? ((ScrollView) page).getChildAt(0) : page;
        in.measure(View.MeasureSpec.makeMeasureSpec(w, View.MeasureSpec.EXACTLY), page instanceof ScrollView ? 0 : View.MeasureSpec.makeMeasureSpec(2992, View.MeasureSpec.EXACTLY));
        in.layout(0, 0, w, in.getMeasuredHeight());
        Bitmap b = Bitmap.createBitmap(w, in.getMeasuredHeight(), Bitmap.Config.ARGB_8888);
        Canvas c = new Canvas(b); c.drawColor(0xFF0B0B0B); in.draw(c);
        try (OutputStream o = new FileOutputStream(System.getProperty("shots") + "/" + name + ".png")) { b.compress(Bitmap.CompressFormat.PNG, 100, o); }
    }


    Hub hub() { return (Hub) RuntimeEnvironment.getApplication(); }
    final java.util.List<String> heard = java.util.Collections.synchronizedList(new java.util.ArrayList<>());
    volatile int waiting = -1;
    thing.revived.core.Link car, phone;
    /** A Car Thing at the other end of two pipes. */
    void connect() throws Exception {
        PipedInputStream a = new PipedInputStream(1 << 20), b = new PipedInputStream(1 << 20);
        car = new thing.revived.core.Link(a, new PipedOutputStream(b), new thing.revived.core.Link.Side() {
            public thing.revived.core.Link.Message ask(String w, org.json.JSONObject o) { return null; }
            public void news(org.json.JSONObject o) { if (o.optString("news").equals("notes")) waiting = o.optInt("count"); else heard.add(o.toString()); }
        });
        phone = new thing.revived.core.Link(b, new PipedOutputStream(a), new thing.revived.core.Link.Side() {
            public thing.revived.core.Link.Message ask(String w, org.json.JSONObject o) { return hub().questions.ask(w, o); }
            public void news(org.json.JSONObject o) { }
        });
        for (thing.revived.core.Link l : new thing.revived.core.Link[] { car, phone }) { Thread t = new Thread(() -> { try { l.run(); } catch (IOException e) { } }); t.setDaemon(true); t.start(); }
        hub().link = phone;
    }
    String after(Runnable r) throws Exception { heard.clear(); r.run(); Shadows.shadowOf(Looper.getMainLooper()).idleFor(java.time.Duration.ofMillis(200)); Thread.sleep(250); return String.join("\n", heard); }
    void app(String pkg, String name) {
        android.content.pm.PackageInfo i = new android.content.pm.PackageInfo(); i.packageName = pkg;
        i.applicationInfo = new android.content.pm.ApplicationInfo(); i.applicationInfo.packageName = pkg; i.applicationInfo.name = name; i.applicationInfo.nonLocalizedLabel = name;
        Shadows.shadowOf(hub().getPackageManager()).installPackage(i);
        android.content.pm.ResolveInfo r = new android.content.pm.ResolveInfo(); r.activityInfo = new android.content.pm.ActivityInfo(); r.activityInfo.packageName = pkg; r.activityInfo.name = pkg + ".Main"; r.activityInfo.applicationInfo = i.applicationInfo; r.nonLocalizedLabel = name;
        Shadows.shadowOf(hub().getPackageManager()).addResolveInfoForIntent(new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER), r);
    }
    void grant(String... p) { Shadows.shadowOf(hub()).grantPermissions(p); }

    @Test public void fresh() throws Exception { shoot(Robolectric.buildActivity(MainActivity.class).setup().get(), "fresh"); }

    @Test public void ready() throws Exception {
        app("com.spotify.music", "Spotify");
        grant(Manifest.permission.BLUETOOTH_CONNECT, Manifest.permission.POST_NOTIFICATIONS, Manifest.permission.ANSWER_PHONE_CALLS);
        hub().keep("client_id", "ab".repeat(16)); hub().keep("refresh", "x"); hub().keep("approved", "" + System.currentTimeMillis()); hub().keep("car_version", "0.3.0"); hub().keep("car_layout", "3");
        connect();
        Activity a = Robolectric.buildActivity(MainActivity.class).setup().get();
        shoot(a, "ready");
        // an app that brings a newer system for the Car Thing says so, but not to one that can't take it
        java.lang.reflect.Field f = Hub.class.getDeclaredField("car"), g = Hub.class.getDeclaredField("lookedForCar"); f.setAccessible(true); g.setAccessible(true);
        f.set(hub(), new org.json.JSONObject().put("version", "0.3.1").put("layout", 3).put("size", 5)); g.set(hub(), true);
        hub().screen.run();
        shoot(a, "update");
        java.util.ArrayList<View> v = new java.util.ArrayList<>();
        a.getWindow().getDecorView().findViewsWithText(v, "Update the Car Thing", View.FIND_VIEWS_WITH_TEXT);
        String t = after(() -> v.get(0).performClick());
        assertTrue(t, t.contains("update.start") && t.contains("0.3.1"));
        assertTrue(hub().carIsBehind());
        hub().keep("car_layout", ""); assertFalse(hub().carIsBehind());
        hub().keep("car_layout", "3"); hub().keep("car_version", "0.3.1"); assertFalse(hub().carIsBehind());
    }

    @Test public void spotifyWakes() throws Exception {
        app("com.spotify.music", "Spotify");
        connect();
        Notes.now = Robolectric.buildService(Notes.class).create().get();
        ShadowLooperOf.idle(7000);
        assertNull("nothing by itself", opened());
        hub().getSpotifyReady();
        ShadowLooperOf.idle(2000);
        assertNull("first without showing anything", opened());
        ShadowLooperOf.idle(6000);
        Intent i = opened();
        assertEquals("com.spotify.music", i.getPackage());
        // not again each time the link drops for a moment
        hub().getSpotifyReady(); ShadowLooperOf.idle(9000);
        assertNull(opened());
    }
    @Test public void spotifyStaysAsleepIfAsked() throws Exception {
        app("com.spotify.music", "Spotify");
        connect();
        Notes.now = Robolectric.buildService(Notes.class).create().get();
        hub().set("wake_spotify", false);
        hub().getSpotifyReady(); ShadowLooperOf.idle(9000);
        assertNull(opened());
    }
    Intent opened() { return Shadows.shadowOf(hub()).getNextStartedActivity(); }
    static final class ShadowLooperOf { static void idle(long ms) { Shadows.shadowOf(Looper.getMainLooper()).idleFor(java.time.Duration.ofMillis(ms)); } }

    @Test public void releases() throws Exception {
        com.sun.net.httpserver.HttpServer s = com.sun.net.httpserver.HttpServer.create(new java.net.InetSocketAddress("127.0.0.1", 0), 0);
        String[] answer = { "{\"tag_name\":\"v0.10.0\",\"assets\":[{\"name\":\"notes.txt\",\"size\":1,\"browser_download_url\":\"x\"},{\"name\":\"ThingRevived-0.10.0.apk\",\"size\":7,\"browser_download_url\":\"http://x/a.apk\"}]}" };
        int[] status = { 200 };
        s.createContext("/repos/amurikurthy/ThingRevived/releases/latest", x -> { byte[] b = answer[0].getBytes(); x.sendResponseHeaders(status[0], b.length); x.getResponseBody().write(b); x.close(); });
        s.start();
        thing.revived.core.Phone p = (thing.revived.core.Phone) java.lang.reflect.Proxy.newProxyInstance(getClass().getClassLoader(), new Class<?>[] { thing.revived.core.Phone.class }, (o, m, a) -> "http://127.0.0.1:" + s.getAddress().getPort());
        thing.revived.core.Release r = thing.revived.core.Release.newer(p, "0.3.0");
        assertEquals("0.10.0 http://x/a.apk 7", r.version + " " + r.file + " " + r.size);
        assertNull(thing.revived.core.Release.newer(p, "0.10.0"));
        assertNull(thing.revived.core.Release.newer(p, "1.0"));
        status[0] = 404; assertNull(thing.revived.core.Release.newer(p, "0.3.0"));
        s.stop(0);
        // a file from anywhere but the project's own releases is not taken
        assertFalse("http://x/a.apk".startsWith("https://github.com/amurikurthy/ThingRevived/releases/download/"));
    }
    /** A version waits while the app or the Car Thing is in use, then goes in without a tap, and is left alone once Android has said no. */
    @Test public void updatesAlone() throws Exception {
        byte[] apk = new byte[300_000]; new java.util.Random(1).nextBytes(apk);
        String sum = java.util.HexFormat.of().formatHex(java.security.MessageDigest.getInstance("SHA-256").digest(apk));
        com.sun.net.httpserver.HttpServer s = com.sun.net.httpserver.HttpServer.create(new java.net.InetSocketAddress("127.0.0.1", 0), 0);
        String at = "http://127.0.0.1:" + s.getAddress().getPort();
        String[] says = { "0.9.0", sum }; int[] fetched = { 0 };
        s.createContext("/", x -> {
            boolean file = x.getRequestURI().getPath().endsWith(".apk"); if (file) fetched[0]++;
            byte[] b = file ? apk : ("{\"tag_name\":\"v" + says[0] + "\",\"assets\":[{\"name\":\"a.apk\",\"size\":" + apk.length + ",\"digest\":\"sha256:" + says[1] + "\",\"browser_download_url\":\"" + at + "/a.apk\"}]}").getBytes();
            x.sendResponseHeaders(200, b.length); x.getResponseBody().write(b); x.close(); });
        s.start();
        thing.revived.core.Phone p = (thing.revived.core.Phone) java.lang.reflect.Proxy.newProxyInstance(getClass().getClassLoader(), new Class<?>[] { thing.revived.core.Phone.class }, (o, m, a) -> at);
        Hub h = hub();
        android.app.job.JobScheduler jobs = h.getSystemService(android.app.job.JobScheduler.class);
        assertTrue(jobs.getPendingJob(Updater.LOOK).isPeriodic() && jobs.getPendingJob(Updater.LOOK).isPersisted());
        android.content.pm.PackageInstaller in = h.getPackageManager().getPackageInstaller();
        Update.found = thing.revived.core.Release.newer(p, "0.3.0");

        // the app is open: fetched, but not put in
        h.screen = () -> { }; assertTrue(Update.step(h, false)); assertEquals("1 0", fetched[0] + " " + in.getMySessions().size());
        // the connection looks for the Car Thing, or has it
        h.screen = null; h.looking = true; assertTrue(Update.step(h, false));
        connect(); h.playing();
        app("org.music", "Other Music");
        Notes n = Robolectric.buildService(Notes.class).create().get(); Notes.now = n;
        Shadows.shadowOf(h.getSystemService(PowerManager.class)).setIsInteractive(false);
        assertTrue(Update.step(h, false));
        // music plays on and on
        android.media.session.MediaController m = new android.media.session.MediaController(h, new android.media.session.MediaSession(h, "x").getSessionToken());
        org.robolectric.shadows.ShadowMediaController f = Shadows.shadowOf(m); f.setPackageName("org.music");
        f.setMetadata(new android.media.MediaMetadata.Builder().putString("android.media.metadata.TITLE", "Glasshouse").putLong("android.media.metadata.DURATION", 7200_000).build());
        f.setPlaybackState(new android.media.session.PlaybackState.Builder().setState(3, 0, 1f).build());
        Shadows.shadowOf(h.getSystemService(android.media.session.MediaSessionManager.class)).addController(m);
        after(n::onListenerConnected);
        ShadowLooperOf.idle(20 * 60_000); assertTrue(Update.step(h, false));
        // a short stop is no quiet, a long one is
        f.setPlaybackState(new android.media.session.PlaybackState.Builder().setState(2, 62000, 0f).build());
        after(() -> f.executeOnPlaybackStateChanged(m.getPlaybackState()));
        ShadowLooperOf.idle(9 * 60_000); assertTrue(Update.step(h, false));
        Shadows.shadowOf(h.getSystemService(PowerManager.class)).setIsInteractive(true);
        ShadowLooperOf.idle(2 * 60_000); assertTrue("someone has the phone in hand", Update.step(h, false));
        Shadows.shadowOf(h.getSystemService(PowerManager.class)).setIsInteractive(false);
        h.getSystemService(android.media.AudioManager.class).setMode(android.media.AudioManager.MODE_IN_CALL); assertTrue(Update.step(h, false));
        h.getSystemService(android.media.AudioManager.class).setMode(android.media.AudioManager.MODE_NORMAL);
        assertEquals(0, in.getMySessions().size());
        assertFalse(Update.step(h, false));
        assertEquals("fetched once in all this, and in", "1 1", fetched[0] + " " + in.getMySessions().size());

        // with the Car Thing away there is nothing to wait for. An earlier try makes room
        h.link = null; h.looking = false;
        assertFalse(Update.step(h, false)); assertEquals(1, in.getMySessions().size());

        // Android wants a tap: one silent note that leads to its question, and no more tries by itself
        in.getMySessions().forEach(x -> in.abandonSession(x.getSessionId()));
        Shadows.shadowOf(Looper.getMainLooper()).idle();
        Intent ask = new Intent("ask").setPackage("android");
        new Update.Done().onReceive(h, new Intent().putExtra("version", "0.9.0").putExtra("alone", true).putExtra("android.content.pm.extra.STATUS", -1).putExtra(Intent.EXTRA_INTENT, ask));
        NotificationManager notes = h.getSystemService(NotificationManager.class);
        Notification note = Shadows.shadowOf(notes).getNotification(3);
        assertEquals("ask", Shadows.shadowOf(note.contentIntent).getSavedIntent().getAction());
        assertEquals(NotificationManager.IMPORTANCE_LOW, notes.getNotificationChannel("update").getImportance());
        assertNull("nothing opens by itself", opened());
        assertFalse(Update.step(h, false)); assertEquals(0, in.getMySessions().size());
        // the button is still there for it, and asks at once
        Activity a = Robolectric.buildActivity(MainActivity.class).setup().get();
        shoot(a, "new-version");
        assertNotNull("it stays until something is done", Shadows.shadowOf(notes).getNotification(3));
        java.util.ArrayList<View> v = new java.util.ArrayList<>();
        a.getWindow().getDecorView().findViewsWithText(v, "Update this app", View.FIND_VIEWS_WITH_TEXT);
        v.stream().filter(x -> x instanceof Button).findFirst().get().performClick();
        for (int i = 0; i < 40 && in.getMySessions().isEmpty(); i++) Thread.sleep(50);
        assertEquals(1, in.getMySessions().size()); assertNull(Shadows.shadowOf(notes).getNotification(3));
        new Update.Done().onReceive(h, new Intent().putExtra("version", "0.9.0").putExtra("alone", false).putExtra("android.content.pm.extra.STATUS", -1).putExtra(Intent.EXTRA_INTENT, ask));
        assertEquals("ask", opened().getAction());
        h.screen = null;

        // the next version is tried again, but not one that Android turns down for good. No room now is not for good
        says[0] = "0.9.1"; Update.found = thing.revived.core.Release.newer(p, "0.3.0");
        assertFalse(Update.step(h, false)); assertEquals(1, in.getMySessions().size());
        new Update.Done().onReceive(h, new Intent().putExtra("version", "0.9.1").putExtra("alone", true).putExtra("android.content.pm.extra.STATUS", 6)); assertTrue(Update.alone(h, Update.found));
        new Update.Done().onReceive(h, new Intent().putExtra("version", "0.9.1").putExtra("alone", true).putExtra("android.content.pm.extra.STATUS", 5)); assertFalse(Update.alone(h, Update.found));
        assertTrue(h.report().contains("last: 0.9.1 Android said 5"));

        // a file that isn't the one that was published is not even offered to Android
        says[0] = "0.9.2"; says[1] = "00".repeat(32); Update.found = thing.revived.core.Release.newer(p, "0.3.0");
        in.getMySessions().forEach(x -> in.abandonSession(x.getSessionId()));
        assertThrows(IOException.class, () -> Update.step(h, false)); assertEquals(0, in.getMySessions().size());
        assertEquals(0, h.getCacheDir().listFiles((d, x) -> x.startsWith("update-")).length);

        // switched off, it neither looks nor puts anything in
        h.set(Update.ALONE, false); Updater.plan(h);
        assertNull(jobs.getPendingJob(Updater.LOOK)); assertFalse(Update.step(h, true));
        Update.found = null; s.stop(0);
    }
    @Test public void restricted() throws Exception {
        MainActivity a = Robolectric.buildActivity(MainActivity.class).setup().get();
        java.util.ArrayList<View> fix = new java.util.ArrayList<>();
        a.getWindow().getDecorView().findViewsWithText(fix, "Fix Notification access", View.FIND_VIEWS_WITH_CONTENT_DESCRIPTION);
        assertEquals(1, fix.size());
        fix.get(0).performClick();
        Intent i = Shadows.shadowOf(a).getNextStartedActivity();
        assertEquals("android.settings.NOTIFICATION_LISTENER_DETAIL_SETTINGS", i.getAction());
        assertEquals("thing.revived/thing.revived.Notes", i.getStringExtra("android.provider.extra.NOTIFICATION_LISTENER_COMPONENT_NAME"));
        hub().screen.run();
        shoot(a, "restricted");
        fix.clear(); a.getWindow().getDecorView().findViewsWithText(fix, "Fix Nearby devices", View.FIND_VIEWS_WITH_CONTENT_DESCRIPTION);
        fix.get(0).performClick();
        assertEquals(Manifest.permission.BLUETOOTH_CONNECT, Shadows.shadowOf(a).getLastRequestedPermission().requestedPermissions[0]);
    }
    @Test public void signIn() throws Exception {
        MainActivity a = Robolectric.buildActivity(MainActivity.class).setup().get();
        java.util.ArrayList<View> v = new java.util.ArrayList<>();
        a.getWindow().getDecorView().findViewsWithText(v, "Link Spotify", View.FIND_VIEWS_WITH_TEXT);
        v.get(0).performClick();
        assertTrue(org.robolectric.shadows.ShadowAlertDialog.getLatestAlertDialog().isShowing());
        EditText e = find(a.getWindow().getDecorView()); e.setText("ab".repeat(16) + " ");
        v.get(0).performClick();
        String u = Shadows.shadowOf(a).getNextStartedActivity().getDataString();
        assertTrue(u, u.startsWith("https://accounts.spotify.com/authorize?response_type=code&client_id=abab") && u.contains("code_challenge_method=S256") && u.endsWith("%7Eapp"));
        // a sign-in that was not started here is refused
        Robolectric.buildActivity(MainActivity.class, new Intent(Intent.ACTION_VIEW, android.net.Uri.parse("thingrevived://linked?state=abcdefghijklmnopqrstuvwx%7Eapp&code=evil"))).setup();
        Thread.sleep(300); Shadows.shadowOf(Looper.getMainLooper()).idle();
        assertFalse(hub().questions.spotify.linked());
        AlertDialog d = (AlertDialog) org.robolectric.shadows.ShadowAlertDialog.getLatestAlertDialog();
        assertTrue(Shadows.shadowOf(d).getMessage().toString().contains("not the one that was started here"));
        // the browser's address is taken by this app alone
        assertEquals("thing.revived.MainActivity", hub().getPackageManager().resolveActivity(new Intent(Intent.ACTION_VIEW, android.net.Uri.parse("thingrevived://linked?x=1")).addCategory(Intent.CATEGORY_BROWSABLE), 0).activityInfo.name);
    }
    static EditText find(View v) { if (v instanceof EditText) return (EditText) v; if (v instanceof ViewGroup) for (int i = 0; i < ((ViewGroup) v).getChildCount(); i++) { EditText e = find(((ViewGroup) v).getChildAt(i)); if (e != null) return e; } return null; }

    @Test public void apps() throws Exception {
        app("org.messages", "Messages"); app("org.mail", "Mail"); app("org.zebra", "Zebra crossing");
        hub().apps(new java.util.HashSet<>(java.util.Set.of("org.messages")));
        Activity a = Robolectric.buildActivity(AppsActivity.class).setup().get();
        Thread.sleep(500); Shadows.shadowOf(Looper.getMainLooper()).idle();
        shoot(a, "apps");
        ListView l = (ListView) ((ViewGroup) ((ViewGroup) a.findViewById(android.R.id.content)).getChildAt(0)).getChildAt(3);
        assertEquals(3, l.getAdapter().getCount());
        l.getAdapter().getView(1, null, l).performClick();
        assertEquals(java.util.Set.of("org.messages", "org.mail"), hub().apps());
    }

    android.service.notification.StatusBarNotification posted(String pkg, int id, Notification n) { return new android.service.notification.StatusBarNotification(pkg, pkg, id, null, 1, 1, n, android.os.Process.myUserHandle(), null, 1); }
    Notification.Builder note(String title, String text) { return new Notification.Builder(hub(), "c").setSmallIcon(R.drawable.small).setContentTitle(title).setContentText(text); }
    @Test public void notes() throws Exception {
        app("org.messages", "Messages"); app("org.game", "Game");
        hub().apps(new java.util.HashSet<>(java.util.Set.of("org.messages")));
        connect();
        Notes n = Robolectric.buildService(Notes.class).create().get(); Notes.now = n;
        String t = after(() -> n.onNotificationPosted(posted("org.messages", 1, note("Mara", "On my way").build()), null));
        assertTrue(t, t.contains("\"news\":\"note\"") && t.contains("Mara") && t.contains("On my way") && t.contains("\"app\":\"Messages\""));
        assertEquals("", after(() -> n.onNotificationPosted(posted("org.messages", 1, note("Mara", "On my way").build()), null)));
        assertEquals("", after(() -> n.onNotificationPosted(posted("org.game", 2, note("Play now", "x").build()), null)));
        assertEquals("", after(() -> n.onNotificationPosted(posted("org.messages", 3, note("Syncing", "x").setOngoing(true).build()), null)));
        assertEquals("", after(() -> n.onNotificationPosted(posted("org.messages", 4, note("2 chats", "x").setGroup("g").setGroupSummary(true).build()), null)));
        assertTrue(after(() -> n.onNotificationRemoved(posted("org.messages", 1, note("Mara", "On my way").build()))).contains("note.gone"));
        hub().set("hide_text", true);
        t = after(() -> n.onNotificationPosted(posted("org.messages", 5, note("Mara", "a secret").build()), null));
        assertTrue(t, t.contains("Mara") && !t.contains("secret"));
        // a call, answered by the button of its own notification
        PendingIntent yes = PendingIntent.getBroadcast(hub(), 1, new Intent("answered").setPackage("thing.revived"), PendingIntent.FLAG_IMMUTABLE), no = PendingIntent.getBroadcast(hub(), 2, new Intent("declined").setPackage("thing.revived"), PendingIntent.FLAG_IMMUTABLE);
        Notification ring = note("", "").setCategory(Notification.CATEGORY_CALL).setStyle(Notification.CallStyle.forIncomingCall(new Person.Builder().setName("Rook Wren").build(), no, yes)).setFullScreenIntent(yes, true).build();
        android.service.notification.StatusBarNotification c = posted("org.game", 9, ring);
        t = after(() -> n.onNotificationPosted(c, null));
        assertTrue(t, t.contains("\"news\":\"call\"") && t.contains("Rook Wren") && t.contains("\"running\":false"));
        assertTrue(n.call(c.getKey(), "answer"));
        Shadows.shadowOf(Looper.getMainLooper()).idle();
        assertTrue(Shadows.shadowOf(hub()).getBroadcastIntents().stream().anyMatch(i -> "answered".equals(i.getAction())));
        assertTrue(n.call(c.getKey(), "decline"));
        assertFalse(n.call("no such call", "answer"));
        Notification on = note("", "").setCategory(Notification.CATEGORY_CALL).setStyle(Notification.CallStyle.forOngoingCall(new Person.Builder().setName("Rook Wren").build(), no)).setOngoing(true).build();
        android.service.notification.StatusBarNotification c2 = posted("org.game", 9, on);
        assertTrue(after(() -> n.onNotificationPosted(c2, null)).contains("\"running\":true"));
        assertTrue(n.call(c2.getKey(), "end"));
        assertTrue(after(() -> n.onNotificationRemoved(c2)).contains("call.gone"));
    }

    /** The page has what waits from every app, also those that may not pop up, and nothing that is only running. */
    @Test public void page() throws Exception {
        app("org.messages", "Messages"); app("org.game", "Game");
        hub().apps(new java.util.HashSet<>(java.util.Set.of("org.messages")));
        connect();
        Notes.now = null;
        assertTrue(hub().questions.ask("notes", new org.json.JSONObject()).head().isNull("value"));
        Notes n = Robolectric.buildService(Notes.class).create().get(); Notes.now = n;
        org.robolectric.shadows.ShadowNotificationListenerService all = Shadows.shadowOf(n);
        all.addActiveNotification(posted("org.messages", 1, note("Mara", "On my way").setStyle(new Notification.BigTextStyle().bigText("On my way, ten minutes")).build()));
        all.addActiveNotification(posted("org.game", 2, note("Play now", "x").build()));
        all.addActiveNotification(posted("org.game", 3, note("Downloading", "x").setOngoing(true).build()));
        all.addActiveNotification(posted("org.messages", 4, note("2 chats", "x").setGroup("g").setGroupSummary(true).build()));
        all.addActiveNotification(posted("org.messages", 5, note("Rook", "Hi").setGroup("g").build()));
        after(() -> n.onNotificationPosted(posted("org.game", 2, note("Play now", "x").build()), null)); after(() -> { }); after(() -> { });
        assertEquals(3, waiting);
        org.json.JSONArray a = hub().questions.ask("notes", new org.json.JSONObject()).head().getJSONArray("value");
        assertEquals(3, a.length());
        String t = a.toString();
        assertTrue(t, t.contains("ten minutes") && t.contains("Play now") && t.contains("Rook") && t.contains("\"app\":\"Game\"") && !t.contains("Downloading") && !t.contains("2 chats"));
        Shadows.shadowOf(hub().getPackageManager()).setApplicationIcon("org.game", new android.graphics.drawable.ColorDrawable(Color.RED));
        assertTrue(hub().questions.ask("notes.icon", new org.json.JSONObject().put("from", "org.game")).blob().length > 0);
        assertEquals(0, hub().questions.ask("notes.icon", new org.json.JSONObject().put("from", "org.other")).blob().length);
        hub().set("hide_text", true);
        assertFalse(hub().questions.ask("notes", new org.json.JSONObject()).head().toString().contains("ten minutes"));
    }

    @Test public void player() throws Exception {
        app("org.music", "Other Music");
        connect();
        Notes n = Robolectric.buildService(Notes.class).create().get(); Notes.now = n;
        android.media.session.MediaSession s = new android.media.session.MediaSession(hub(), "x");
        android.media.session.MediaController m = new android.media.session.MediaController(hub(), s.getSessionToken());
        org.robolectric.shadows.ShadowMediaController f = Shadows.shadowOf(m);
        f.setPackageName("org.music");
        Bitmap art = Bitmap.createBitmap(640, 600, Bitmap.Config.ARGB_8888); art.eraseColor(0xFF3366CC);
        f.setMetadata(new android.media.MediaMetadata.Builder().putString("android.media.metadata.TITLE", "Glasshouse").putString("android.media.metadata.ARTIST", "Rook").putLong("android.media.metadata.DURATION", 187000).putBitmap("android.media.metadata.ALBUM_ART", art).build());
        f.setPlaybackState(new android.media.session.PlaybackState.Builder().setState(3, 61000, 1f).setActions(android.media.session.PlaybackState.ACTION_SEEK_TO).build());
        android.media.session.MediaSessionManager sm = hub().getSystemService(android.media.session.MediaSessionManager.class);
        Shadows.shadowOf(sm).addController(m);
        String t = after(n::onListenerConnected);
        assertTrue(t, t.contains("Glasshouse") && t.contains("Other Music") && t.contains("\"on\":true") && t.contains("\"seek\":true") && t.contains("\"length\":187000"));
        byte[] j = hub().coverNow("Glasshouse", "Rook");
        BitmapFactory.Options o = new BitmapFactory.Options(); BitmapFactory.decodeByteArray(j, 0, j.length, o);
        assertEquals("image/jpeg 300", o.outMimeType + " " + o.outWidth);
        assertNull(hub().coverNow("Another", ""));
        // the buttons that Spotify adds, by the names it gives them
        android.media.session.PlaybackState.Builder with = new android.media.session.PlaybackState.Builder().setState(3, 61000, 1f);
        for (String x : new String[] { "TURN_SHUFFLE_ON", "TURN_REPEAT_ONE_ON", "REMOVE_FROM_COLLECTION" }) with.addCustomAction(x, x, R.drawable.small);
        f.setPlaybackState(with.build());
        t = after(() -> f.executeOnPlaybackStateChanged(m.getPlaybackState()));
        assertTrue(t, t.contains("\"shuffle\":false") && t.contains("\"repeat\":\"context\"") && t.contains("\"liked\":true"));
        assertEquals(0, n.upNext().length());
        f.setPlaybackState(new android.media.session.PlaybackState.Builder().setState(2, 62000, 0f).build());
        t = after(() -> f.executeOnPlaybackStateChanged(m.getPlaybackState()));
        assertTrue(t, t.contains("\"on\":false") && t.contains("\"at\":62000"));
    }
    /** Spotify, as far as is known: on another device it says that it is paused, at a place that stands still. */
    @Test public void elsewhere() throws Exception {
        app("com.spotify.music", "Spotify");
        connect();
        Notes n = Robolectric.buildService(Notes.class).create().get(); Notes.now = n;
        android.media.session.MediaController m = new android.media.session.MediaController(hub(), new android.media.session.MediaSession(hub(), "x").getSessionToken());
        org.robolectric.shadows.ShadowMediaController f = Shadows.shadowOf(m);
        f.setPackageName("com.spotify.music");
        java.util.function.IntFunction<android.media.session.MediaController.PlaybackInfo> info = t -> org.robolectric.shadows.PlaybackInfoBuilder.newBuilder().setVolumeType(t).setVolumeControl(2).setMaxVolume(10).setCurrentVolume(5).setAudioAttributes(new android.media.AudioAttributes.Builder().build()).build();
        java.util.function.BiConsumer<String, Integer> song = (t, s) -> f.setMetadata(new android.media.MediaMetadata.Builder().putString("android.media.metadata.TITLE", t).putString("android.media.metadata.ARTIST", "Rook").putLong("android.media.metadata.DURATION", s * 1000L).build());
        java.util.function.BiConsumer<Integer, Integer> state = (s, at) -> f.setPlaybackState(new android.media.session.PlaybackState.Builder().setState(s, at, s == 3 ? 1f : 0f, android.os.SystemClock.elapsedRealtime()).build());
        Runnable changed = () -> f.executeOnPlaybackStateChanged(m.getPlaybackState());
        song.accept("Glasshouse", 187); state.accept(3, 60000); f.setPlaybackInfo(info.apply(1));
        Shadows.shadowOf(hub().getSystemService(android.media.session.MediaSessionManager.class)).addController(m);
        String t = after(n::onListenerConnected);
        assertTrue(t, t.contains("\"away\":false") && t.contains("\"on\":true"));
        // it moves to a speaker: paused first, then away
        state.accept(2, 60200); t = after(changed);
        assertTrue(t, t.contains("\"on\":false"));
        f.setPlaybackInfo(info.apply(2)); t = after(changed);
        assertTrue(t, t.contains("\"away\":true") && t.contains("\"on\":true") && t.contains("\"at\":602"));
        // paused here, and it stays so
        t = after(() -> { try { n.player(new org.json.JSONObject("{\"do\":\"elsewhere\",\"on\":false,\"ms\":70000}")); } catch (org.json.JSONException e) { throw new AssertionError(e); } });
        assertTrue(t, t.contains("\"on\":false") && t.contains("\"at\":70000"));
        // the next song starts when it comes up, though the place still says where the last one was
        song.accept("Harbour Lights", 20); t = after(() -> f.executeOnMetadataChanged(m.getMetadata()));
        assertTrue(t, t.contains("Harbour Lights") && t.contains("\"on\":true") && t.matches("(?s).*\"at\":\\d{1,3}\\D.*"));
        // no other song comes, so it has ended
        heard.clear(); Shadows.shadowOf(Looper.getMainLooper()).idleFor(java.time.Duration.ofSeconds(27)); Thread.sleep(250); t = String.join("\n", heard);
        assertTrue(t, t.contains("\"on\":false") && t.contains("\"at\":20000"));
        // the phone app starts while a song is already on elsewhere: named, with its place as given
        Notes b = Robolectric.buildService(Notes.class).create().get(); Notes.now = b; song.accept("Glasshouse", 187); state.accept(2, 30000);
        t = after(b::onListenerConnected);
        assertTrue(t, t.contains("Glasshouse") && t.contains("\"on\":false") && t.contains("\"at\":30000"));
        // a player that says it right is taken at its word
        state.accept(3, 90000); t = after(changed);
        assertTrue(t, t.contains("\"on\":true") && t.contains("\"at\":900"));
        Shadows.shadowOf(Looper.getMainLooper()).idleFor(java.time.Duration.ofSeconds(20));
        state.accept(2, 110000); t = after(changed);
        assertTrue(t, t.contains("\"on\":false") && t.contains("\"at\":110000"));
        // with Spotify linked it is known that the Car Thing shows what plays anywhere, so a song that is
        // already on elsewhere is taken to play, from where it was when Spotify set the place
        hub().keep("client_id", "ab".repeat(16)); hub().keep("refresh", "x");
        Notes d = Robolectric.buildService(Notes.class).create().get(); Notes.now = d; song.accept("Slow Tide", 187); state.accept(2, 30000);
        Shadows.shadowOf(Looper.getMainLooper()).idleFor(java.time.Duration.ofSeconds(4));
        t = after(d::onListenerConnected);
        assertTrue(t, t.contains("Slow Tide") && t.contains("\"on\":true") && t.contains("\"at\":340"));
        // the same if it says "paused, on this phone", once the song changes
        f.setPlaybackInfo(info.apply(1)); state.accept(3, 50000); after(changed); state.accept(2, 51000); t = after(changed);
        assertTrue(t, t.contains("\"on\":false") && t.contains("\"away\":false"));
        song.accept("Night Bus", 187); t = after(() -> f.executeOnMetadataChanged(m.getMetadata()));
        assertTrue(t, t.contains("Night Bus") && t.contains("\"on\":true") && t.contains("\"away\":true"));
        String r = hub().report();
        assertTrue(r, r.contains("com.spotify.music song 1") && r.contains("seems elsewhere") && r.contains("Notification access on"));
        for (String no : new String[] { "Night Bus", "Glasshouse", "Slow Tide", "Rook" }) assertFalse(r, r.contains(no));
    }
    /** What someone does in Spotify on this phone, with Spotify linked. It has to reach the Car Thing each time, and as it is. */
    @Test public void onThePhone() throws Exception {
        app("com.spotify.music", "Spotify");
        connect();
        hub().keep("client_id", "ab".repeat(16)); hub().keep("refresh", "x");
        Notes n = Robolectric.buildService(Notes.class).create().get(); Notes.now = n;
        android.media.session.MediaController m = new android.media.session.MediaController(hub(), new android.media.session.MediaSession(hub(), "x").getSessionToken());
        org.robolectric.shadows.ShadowMediaController f = Shadows.shadowOf(m);
        f.setPackageName("com.spotify.music");
        f.setPlaybackInfo(org.robolectric.shadows.PlaybackInfoBuilder.newBuilder().setVolumeType(1).setVolumeControl(2).setMaxVolume(10).setCurrentVolume(5).setAudioAttributes(new android.media.AudioAttributes.Builder().build()).build());
        java.util.function.Consumer<String> song = t -> f.setMetadata(new android.media.MediaMetadata.Builder().putString("android.media.metadata.TITLE", t).putString("android.media.metadata.ARTIST", "Rook").putLong("android.media.metadata.DURATION", 187000L).build());
        java.util.function.BiConsumer<Integer, Integer> state = (s, at) -> f.setPlaybackState(new android.media.session.PlaybackState.Builder().setState(s, at, s == 3 ? 1f : 0f, android.os.SystemClock.elapsedRealtime()).build());
        Runnable changed = () -> f.executeOnPlaybackStateChanged(m.getPlaybackState());
        song.accept("Glasshouse"); state.accept(3, 10000);
        Shadows.shadowOf(hub().getSystemService(android.media.session.MediaSessionManager.class)).addController(m);
        String t = after(n::onListenerConnected);
        assertTrue(t, t.contains("\"on\":true") && t.contains("\"away\":false"));
        // a pause after it has played for a while: where it stopped fits the clock, and it is still a pause
        ShadowLooperOf.idle(29800); state.accept(2, 40000); t = after(changed);
        assertTrue(t, t.contains("\"on\":false") && t.contains("\"at\":40000") && t.contains("\"away\":false"));
        ShadowLooperOf.idle(20000); state.accept(3, 40000); t = after(changed);
        assertTrue(t, t.contains("\"on\":true") && t.contains("\"away\":false") && t.contains("\"at\":400"));
        // moved along, while it plays and while it is paused
        ShadowLooperOf.idle(5000); state.accept(3, 90000); t = after(changed);
        assertTrue(t, t.contains("\"on\":true") && t.contains("\"at\":900"));
        ShadowLooperOf.idle(5000); state.accept(2, 95000); t = after(changed);
        assertTrue(t, t.contains("\"on\":false") && t.contains("\"at\":95000"));
        ShadowLooperOf.idle(5000); state.accept(2, 20000); t = after(changed);
        assertTrue(t, t.contains("\"on\":false") && t.contains("\"at\":20000"));
        // the next song
        state.accept(3, 20000); after(changed); ShadowLooperOf.idle(5000);
        song.accept("Harbour Lights"); state.accept(3, 0); t = after(() -> f.executeOnMetadataChanged(m.getMetadata()));
        assertTrue(t, t.contains("Harbour Lights") && t.contains("\"on\":true") && t.contains("\"away\":false"));
        // the end of a playlist: Spotify goes back to its first song, and stays there
        ShadowLooperOf.idle(60000); song.accept("Glasshouse"); state.accept(2, 0); t = after(() -> f.executeOnMetadataChanged(m.getMetadata()));
        assertTrue(t, t.contains("Glasshouse") && t.contains("\"on\":false") && t.contains("\"at\":0") && t.contains("\"away\":false"));
    }
    @Test public void pictures() throws Exception {
        Bitmap b = Bitmap.createBitmap(1200, 900, Bitmap.Config.ARGB_8888); b.eraseColor(0xFFCC3322);
        ByteArrayOutputStream o = new ByteArrayOutputStream(); b.compress(Bitmap.CompressFormat.PNG, 100, o);
        Bitmap r = BitmapFactory.decodeStream(new ByteArrayInputStream(hub().fit(o.toByteArray(), 300)));
        assertEquals(300, r.getWidth()); assertEquals(300, r.getHeight());
        byte[] small = hub().fit(o.toByteArray(), 64);
        assertSame(small, hub().fit(small, 64));
        try { hub().fit(new byte[] { 1, 2, 3 }, 64); fail(); } catch (thing.revived.core.Trouble e) { }
    }

    @Test public void link() throws Exception {
        grant(Manifest.permission.BLUETOOTH_CONNECT);
        android.bluetooth.BluetoothAdapter a = hub().bluetooth();
        Shadows.shadowOf(a).setEnabled(true);
        android.bluetooth.BluetoothDevice d = a.getRemoteDevice("02:00:00:00:00:01"), other = a.getRemoteDevice("02:00:00:00:00:02");
        Shadows.shadowOf(d).setName("ThingRevived"); Shadows.shadowOf(d).setBondState(12);
        Shadows.shadowOf(other).setName("Headphones"); Shadows.shadowOf(other).setBondState(12);
        Shadows.shadowOf(a).setBondedDevices(java.util.Set.of(d, other));
        assertEquals(d, hub().carThing());
        Shadows.shadowOf(hub()).clearStartedServices();
        new Wake().onReceive(hub(), new Intent("android.bluetooth.device.action.ACL_CONNECTED").putExtra("android.bluetooth.device.extra.DEVICE", other));
        assertNull("not for other devices", Shadows.shadowOf(hub()).getNextStartedService());
        new Wake().onReceive(hub(), new Intent("android.bluetooth.device.action.ACL_CONNECTED").putExtra("android.bluetooth.device.extra.DEVICE", d));
        assertEquals("thing.revived.LinkService", Shadows.shadowOf(hub()).getNextStartedService().getComponent().getClassName());
        org.robolectric.android.controller.ServiceController<LinkService> c = Robolectric.buildService(LinkService.class).create().startCommand(0, 1);
        for (int i = 0; i < 40 && hub().link == null; i++) Thread.sleep(50);
        Notification n = Shadows.shadowOf((android.app.Service) c.get()).getLastForegroundNotification();
        assertNotNull(n.extras.getString("android.title"));
        assertNotNull("the channel was opened", hub().link);
        // opened again while connected, it doesn't say that it is looking
        c.startCommand(0, 2);
        assertEquals("Connected to your Car Thing", Shadows.shadowOf((android.app.Service) c.get()).getLastForegroundNotification().extras.getString("android.title"));
        c.destroy();
    }

    /** The disc that a player shows while it has no cover is told from covers, also from ones without color. */
    @Test public void aStandInIsNoCover() {
        int[] disc = new int[576], photo = new int[576], blue = new int[576];
        for (int i = 0; i < 576; i++) {
            int x = i % 24 - 12, y = i / 24 - 12;
            disc[i] = x * x + y * y < 60 ? 0xffffffff : 0xff181818;
            int g = 20 + i * 200 / 576; photo[i] = 0xff000000 | g << 16 | g << 8 | g;
            blue[i] = x * x + y * y < 60 ? 0xffffffff : 0xff1030c0;
        }
        assertTrue(thing.revived.core.Plain.is(disc));
        assertFalse(thing.revived.core.Plain.is(photo));
        assertFalse(thing.revived.core.Plain.is(blue));
    }

    /** Nothing in the app hears anything. */
    @Test public void noMicrophone() throws Exception {
        String[] asks = hub().getPackageManager().getPackageInfo("thing.revived", android.content.pm.PackageManager.GET_PERMISSIONS).requestedPermissions;
        assertFalse(java.util.Arrays.asList(asks).contains("android.permission.RECORD_AUDIO"));
    }
}
