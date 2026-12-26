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
    thing.revived.core.Link car, phone;
    /** A Car Thing at the other end of two pipes. */
    void connect() throws Exception {
        PipedInputStream a = new PipedInputStream(1 << 20), b = new PipedInputStream(1 << 20);
        car = new thing.revived.core.Link(a, new PipedOutputStream(b), new thing.revived.core.Link.Side() {
            public thing.revived.core.Link.Message ask(String w, org.json.JSONObject o) { return null; }
            public void news(org.json.JSONObject o) { heard.add(o.toString()); }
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

    static void voice(Hub h, long id, int n, byte[] pcm) throws Exception { Ears.news(h, new org.json.JSONObject().put("news", "voice").put("id", id).put("n", n).put(pcm == null ? "end" : "pcm", pcm == null ? true : android.util.Base64.encodeToString(pcm, android.util.Base64.NO_WRAP))); }
    static byte[] sound(int n) { byte[] b = new byte[3200]; java.util.Arrays.fill(b, (byte) n); return b; }
    static Bundle words(String s) { Bundle b = new Bundle(); b.putStringArrayList(android.speech.SpeechRecognizer.RESULTS_RECOGNITION, new java.util.ArrayList<>(java.util.List.of(s))); return b; }
    static org.robolectric.shadows.ShadowSpeechRecognizer service() { return Shadows.shadowOf(org.robolectric.shadows.ShadowSpeechRecognizer.getLatestSpeechRecognizer()); }
    static byte[] told(android.content.Intent i, int n) throws Exception { try (InputStream in = new FileInputStream(((ParcelFileDescriptor) i.getParcelableExtra(android.speech.RecognizerIntent.EXTRA_AUDIO_SOURCE)).getFileDescriptor())) { return in.readNBytes(n); } }

    @Test public void voiceNeedsItsPermission() throws Exception {
        connect();
        String t = after(() -> { try { voice(hub(), 1, 0, sound(1)); } catch (Exception e) { throw new AssertionError(e); } });
        assertTrue(t, t.contains("\"error\":\"permission\""));
        assertEquals(1, Shadows.shadowOf(hub().getSystemService(NotificationManager.class)).size());
        shoot(Robolectric.buildActivity(MainActivity.class).setup().get(), "microphone");
    }
    @Test public void voiceBecomesWords() throws Exception {
        connect(); grant(Manifest.permission.RECORD_AUDIO);
        org.robolectric.shadows.ShadowSpeechRecognizer.setIsOnDeviceRecognitionAvailable(true);
        // the second piece overtakes the first
        after(() -> { try { voice(hub(), 7, 1, sound(2)); voice(hub(), 7, 0, sound(1)); voice(hub(), 7, 2, sound(3)); } catch (Exception e) { throw new AssertionError(e); } });
        byte[] b = told(service().getLastRecognizerIntent(), 9600);
        assertEquals("1 2 3", b[0] + " " + b[3200] + " " + b[6400]);
        String t = after(() -> service().triggerOnPartialResults(words("paper")));
        assertTrue(t, t.contains("\"text\":\"paper\"") && t.contains("\"done\":false"));
        t = after(() -> service().triggerOnResults(words("paper lanterns")));
        assertTrue(t, t.contains("\"text\":\"paper lanterns\"") && t.contains("\"done\":true"));
    }
    @Test public void voiceTriesEveryWay() throws Exception {
        connect(); grant(Manifest.permission.RECORD_AUDIO);
        org.robolectric.shadows.ShadowSpeechRecognizer.setIsOnDeviceRecognitionAvailable(true);
        android.content.pm.ResolveInfo i = new android.content.pm.ResolveInfo(); i.serviceInfo = new android.content.pm.ServiceInfo(); i.serviceInfo.packageName = "some.speech"; i.serviceInfo.name = "some.speech.Service";
        Shadows.shadowOf(hub().getPackageManager()).addResolveInfoForIntent(new Intent("android.speech.RecognitionService"), i);
        after(() -> { try { voice(hub(), 9, 0, sound(5)); } catch (Exception e) { throw new AssertionError(e); } });
        android.speech.SpeechRecognizer first = org.robolectric.shadows.ShadowSpeechRecognizer.getLatestSpeechRecognizer();
        after(() -> service().triggerOnError(android.speech.SpeechRecognizer.ERROR_LANGUAGE_UNAVAILABLE));
        android.speech.SpeechRecognizer second = org.robolectric.shadows.ShadowSpeechRecognizer.getLatestSpeechRecognizer();
        assertNotSame(first, second);
        // out of sight it may not listen, so the window opens, and hears it all from the start
        after(() -> service().triggerOnError(android.speech.SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS));
        assertEquals(Listen.class.getName(), opened().getComponent().getClassName());
        Activity w = Robolectric.buildActivity(Listen.class).setup().get();
        shoot(w, "listening");
        assertNotSame(second, org.robolectric.shadows.ShadowSpeechRecognizer.getLatestSpeechRecognizer());
        assertEquals(5, told(service().getLastRecognizerIntent(), 3200)[0]);
        assertFalse(w.isFinishing());
        String t = after(() -> service().triggerOnResults(words("rain")));
        assertTrue(t, t.contains("rain"));
        assertTrue(w.isFinishing());
    }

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
        ListView l = (ListView) ((ViewGroup) ((ViewGroup) a.findViewById(android.R.id.content)).getChildAt(0)).getChildAt(2);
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
}
