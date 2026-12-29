package thing.revived;

import android.Manifest;
import android.app.ActivityOptions;
import android.app.Notification;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.ComponentName;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.drawable.Drawable;
import android.media.MediaDescription;
import android.media.MediaMetadata;
import android.media.session.MediaController;
import android.media.session.MediaSession;
import android.media.session.MediaSessionManager;
import android.media.session.PlaybackState;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.service.notification.NotificationListenerService;
import android.service.notification.StatusBarNotification;
import android.telecom.TelecomManager;
import java.io.ByteArrayOutputStream;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;
import thing.revived.core.Elsewhere;
import thing.revived.core.Link;

/**
 * Notification access. It gives four things: the player that is on, calls, pop-ups from the apps that were
 * chosen, and a page with all that waits on the phone. What they say goes to the Car Thing and nowhere else, and is never written down.
 */
public final class Notes extends NotificationListenerService {
    static volatile Notes now;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final Map<String, String> shown = new ConcurrentHashMap<>();
    private final Map<String, StatusBarNotification> calls = new ConcurrentHashMap<>();
    private volatile List<MediaController> players = new ArrayList<>();
    private String told = "";
    private final MediaSessionManager.OnActiveSessionsChangedListener sessions = this::players;

    @Override public void onListenerConnected() {
        now = this;
        MediaSessionManager m = getSystemService(MediaSessionManager.class);
        ComponentName me = new ComponentName(this, Notes.class);
        try { m.addOnActiveSessionsChangedListener(sessions, me, main); players(m.getActiveSessions(me)); } catch (SecurityException e) { /* access was just taken away */ }
        tellAll();
        LinkService.start(this);
        Hub.of(this).changed();
    }
    @Override public void onListenerDisconnected() {
        now = null;
        getSystemService(MediaSessionManager.class).removeOnActiveSessionsChangedListener(sessions);
        for (MediaController c : players) c.unregisterCallback(watch);
        Hub.of(this).changed();
    }
    /** For a Car Thing that has just connected. */
    void tellAll() {
        main.post(() -> {
            told = "";
            tellPlayer();
            counted = "";
            counted();
            try { for (StatusBarNotification s : getActiveNotifications()) if (isCall(s.getNotification())) call(s); } catch (RuntimeException e) { /* not connected yet */ }
        });
    }

    // ---- the player -----------------------------------------------------------------------

    private final MediaController.Callback watch = new MediaController.Callback() {
        @Override public void onMetadataChanged(MediaMetadata m) { soon(); }
        @Override public void onPlaybackStateChanged(PlaybackState s) { soon(); }
        @Override public void onQueueChanged(List<MediaSession.QueueItem> q) { soon(); }
        @Override public void onSessionDestroyed() { soon(); }
        @Override public void onAudioInfoChanged(MediaController.PlaybackInfo i) { soon(); }
    };
    private final Runnable tell = this::tellPlayer;
    /** Players change several things at once. */
    private void soon() { main.removeCallbacks(tell); main.postDelayed(tell, 60); }

    private void players(List<MediaController> l) {
        for (MediaController c : players) c.unregisterCallback(watch);
        players = l == null ? new ArrayList<>() : new ArrayList<>(l);
        for (MediaController c : players) c.registerCallback(watch, main);
        soon();
    }
    private static boolean plays(MediaController c) { PlaybackState s = c.getPlaybackState(); return s != null && (s.getState() == PlaybackState.STATE_PLAYING || s.getState() == PlaybackState.STATE_BUFFERING); }
    private static String title(MediaController c) { MediaMetadata m = c.getMetadata(); String t = m == null ? null : m.getString(MediaMetadata.METADATA_KEY_TITLE); return t == null ? "" : t; }
    boolean anythingPlays() { return players.stream().anyMatch(Notes::plays); }
    /** The same, with songs that play on another device. */
    boolean anythingRuns() { return players.stream().anyMatch(this::runs); }
    private boolean ran;
    /** Whether it plays on a speaker, a computer or anything else than this phone. */
    private static boolean away(MediaController c) { MediaController.PlaybackInfo i = c.getPlaybackInfo(); return i != null && i.getPlaybackType() == MediaController.PlaybackInfo.PLAYBACK_TYPE_REMOTE; }
    private final Map<String, Elsewhere> times = new ConcurrentHashMap<>();
    private static long at(MediaController c) {
        PlaybackState s = c.getPlaybackState();
        long at = s == null ? 0 : Math.max(0, s.getPosition());
        return plays(c) && s.getLastPositionUpdateTime() > 0 ? at + (long) ((SystemClock.elapsedRealtime() - s.getLastPositionUpdateTime()) * s.getPlaybackSpeed()) : at;
    }
    /** Hears out every player, so that it is known where each song was when it moved to another device. */
    private void listen() {
        long t = SystemClock.elapsedRealtime();
        for (MediaController c : players) {
            MediaMetadata m = c.getMetadata();
            if (title(c).isEmpty()) continue;
            long length = Math.max(0, m.getLong(MediaMetadata.METADATA_KEY_DURATION));
            times.computeIfAbsent(c.getPackageName(), k -> new Elsewhere()).says(title(c) + "\n" + m.getString(MediaMetadata.METADATA_KEY_ARTIST) + "\n" + length, away(c), plays(c), at(c), c.getPlaybackState() == null ? 0 : c.getPlaybackState().getLastPositionUpdateTime(), length, t, c.getPackageName().equals(Hub.SPOTIFY) && Hub.of(this).questions.spotify.linked());
        }
    }
    /** Whether it is on another device, by what it says or by how it behaves. */
    private boolean elsewhere(MediaController c) { Elsewhere e = times.get(c.getPackageName()); return away(c) || (e != null && e.elsewhere()); }
    private boolean runs(MediaController c) { Elsewhere e = times.get(c.getPackageName()); return e == null ? plays(c) : e.on(SystemClock.elapsedRealtime()); }
    /** The one that plays, or else the one that did last. */
    private MediaController current() {
        for (MediaController c : players) if (plays(c) && !title(c).isEmpty()) return c;
        for (MediaController c : players) if (runs(c) && !title(c).isEmpty()) return c;
        for (MediaController c : players) if (elsewhere(c) && !title(c).isEmpty()) return c;
        for (MediaController c : players) if (c.getPackageName().equals(Hub.SPOTIFY) && !title(c).isEmpty()) return c;
        for (MediaController c : players) if (!title(c).isEmpty()) return c;
        return null;
    }
    private void tellPlayer() {
        listen();
        note();
        boolean running = anythingRuns();
        if (running || ran) Hub.of(this).playing();
        ran = running;
        MediaController c = current();
        main.removeCallbacks(tell);
        try {
            JSONObject o = new JSONObject().put("news", "playing");
            if (c != null) {
                MediaMetadata m = c.getMetadata(); PlaybackState s = c.getPlaybackState();
                String artist = m.getString(MediaMetadata.METADATA_KEY_ARTIST), album = m.getString(MediaMetadata.METADATA_KEY_ALBUM);
                if (artist == null) artist = m.getString(MediaMetadata.METADATA_KEY_ALBUM_ARTIST);
                long at = times.get(c.getPackageName()).at(SystemClock.elapsedRealtime()), length = Math.max(0, m.getLong(MediaMetadata.METADATA_KEY_DURATION));
                boolean on = runs(c);
                // if no other song comes, it has ended
                if (on && !plays(c) && length > 0) main.postDelayed(tell, length - at + Elsewhere.OVER + 100);
                o.put("app", name(c.getPackageName())).put("title", title(c)).put("artist", artist == null ? "" : artist).put("album", album == null ? "" : album)
                    .put("length", length).put("on", on).put("away", elsewhere(c)).put("seek", s != null && (s.getActions() & PlaybackState.ACTION_SEEK_TO) != 0);
                if (s != null) for (PlaybackState.CustomAction x : s.getCustomActions()) extra(o, x.getAction());
                List<MediaSession.QueueItem> next = c.getQueue();
                o.put("queue", next != null && !next.isEmpty());
                // players often give the song first and its cover a moment later
                o.put("cover", look(cover(m)));
                String same = o + " " + (at / 1500 - (on ? SystemClock.elapsedRealtime() / 1500 : 0));
                if (same.equals(told)) return;
                told = same;
                o.put("at", at);
            } else { if (told.equals("none")) return; told = "none"; }
            Hub.of(this).tell(o);
        } catch (JSONException e) { throw new AssertionError(e); }
    }
    /**
     * The buttons that a player adds to the usual ones. Their names say what a press would do, so they also
     * say how things stand. These are the names that Spotify gives them; players that use others show no
     * such button on the Car Thing.
     */
    private static void extra(JSONObject o, String name) throws JSONException {
        String n = name.toUpperCase(Locale.ROOT);
        if (n.contains("SHUFFLE")) { if (n.endsWith("ON")) o.put("shuffle", false); else if (n.endsWith("OFF")) o.put("shuffle", true); }
        else if (n.contains("REPEAT")) { if (n.endsWith("ALL_ON")) o.put("repeat", "off"); else if (n.endsWith("ONE_ON")) o.put("repeat", "context"); else if (n.endsWith("OFF")) o.put("repeat", "track"); }
        else if (n.contains("ADD_TO_COLLECTION")) o.put("liked", false);
        else if (n.contains("REMOVE_FROM_COLLECTION")) o.put("liked", true);
    }
    /** Presses the player's own button. */
    private boolean press(MediaController c, String... names) {
        PlaybackState s = c.getPlaybackState();
        if (s != null) for (PlaybackState.CustomAction x : s.getCustomActions()) for (String n : names) if (x.getAction().toUpperCase(Locale.ROOT).contains(n)) { c.getTransportControls().sendCustomAction(x, x.getExtras()); return true; }
        return false;
    }
    /** What the Car Thing asks of the player that is on. */
    void player(JSONObject n) {
        String what = n.optString("do");
        MediaController c = current();
        if (c == null) return;
        switch (what) {
            case "shuffle": press(c, "SHUFFLE"); break;
            // its button goes around in the same order as the Car Thing's
            case "repeat": press(c, "REPEAT"); break;
            case "like": press(c, n.optBoolean("on") ? "ADD_TO_COLLECTION" : "REMOVE_FROM_COLLECTION"); break;
            // pressed there, and passed on by Spotify itself
            case "elsewhere": { Elsewhere e = times.get(c.getPackageName()); if (e != null) e.pressed(n.optBoolean("on"), n.optLong("ms"), SystemClock.elapsedRealtime()); soon(); break; }
            case "queue": c.getTransportControls().skipToQueueItem(n.optLong("id")); break;
            default: control(null, what, n.optLong("ms"));
        }
    }
    JSONArray upNext() {
        JSONArray out = new JSONArray();
        MediaController c = current();
        List<MediaSession.QueueItem> q = c == null ? null : c.getQueue();
        if (q == null) return out;
        long now = c.getPlaybackState() == null ? -1 : c.getPlaybackState().getActiveQueueItemId();
        // some players list what was before as well
        int from = 0;
        for (int i = 0; i < q.size(); i++) if (q.get(i).getQueueId() == now) from = i + 1;
        try {
            for (int i = from; i < q.size() && out.length() < 50; i++) {
                MediaDescription d = q.get(i).getDescription();
                if (d.getTitle() != null) out.put(new JSONObject().put("id", q.get(i).getQueueId()).put("title", cut(d.getTitle().toString(), 100)).put("artist", d.getSubtitle() == null ? "" : cut(d.getSubtitle().toString(), 100)));
            }
        } catch (JSONException e) { throw new AssertionError(e); }
        return out;
    }
    /** Whether it says anything of the song that is on now, here or on another device. */
    boolean follows(String app) { return players.stream().anyMatch(c -> c.getPackageName().equals(app) && !title(c).isEmpty() && (plays(c) || elsewhere(c))); }
    private final List<String> songs = new ArrayList<>();
    /** For the report: how every player stands, with a number in place of the song. */
    private void note() {
        StringBuilder b = new StringBuilder("players:");
        for (MediaController c : players) {
            PlaybackState s = c.getPlaybackState(); MediaMetadata m = c.getMetadata();
            String t = title(c);
            if (!t.isEmpty() && !songs.contains(t)) songs.add(t);
            b.append(' ').append(c.getPackageName()).append(t.isEmpty() ? " no song" : " song " + (songs.indexOf(t) + 1)).append(away(c) ? " elsewhere" : elsewhere(c) ? " here, but it seems elsewhere" : " here").append(" state ").append(s == null ? "none" : String.valueOf(s.getState()));
            if (s != null) b.append(" at ").append(s.getPosition() / 1000).append(s.getLastPositionUpdateTime() > 0 ? " s, set " + (SystemClock.elapsedRealtime() - s.getLastPositionUpdateTime()) / 1000 + " s ago" : " s");
            if (m != null) b.append(", length ").append(m.getLong(MediaMetadata.METADATA_KEY_DURATION) / 1000).append(runs(c) ? ", runs;" : ", stands;"); else b.append(';');
        }
        Hub.of(this).diary.add(players.isEmpty() ? "players: none" : b.toString());
    }
    boolean has(String app) { return players.stream().anyMatch(c -> c.getPackageName().equals(app) && !title(c).isEmpty()); }
    Bitmap cover(String title) {
        for (MediaController c : players) if (title(c).equals(title)) return cover(c.getMetadata());
        return null;
    }
    /** A few of its points, to notice when it changes. */
    private static int look(Bitmap b) {
        if (b == null) return 0;
        int h = 31 * b.getWidth() + b.getHeight();
        for (int i = 1; i < 8; i++) for (int j = 1; j < 8; j++) h = 31 * h + b.getPixel(b.getWidth() * i / 8, b.getHeight() * j / 8);
        return h;
    }
    private static Bitmap cover(MediaMetadata m) {
        for (String k : new String[] { MediaMetadata.METADATA_KEY_ALBUM_ART, MediaMetadata.METADATA_KEY_ART, MediaMetadata.METADATA_KEY_DISPLAY_ICON }) { Bitmap b = m == null ? null : m.getBitmap(k); if (b != null) return b.getConfig() == Bitmap.Config.HARDWARE ? b.copy(Bitmap.Config.ARGB_8888, false) : b; }
        return null;
    }
    /** `app` picks the player; without it, the current one is meant. */
    boolean control(String app, String what, long ms) {
        MediaController c = null;
        if (app == null) c = current(); else for (MediaController x : players) if (x.getPackageName().equals(app) && x.getPlaybackState() != null) { c = x; break; }
        if (c == null) return false;
        // Spotify playing on a speaker is a player here too, but then its own service has to be asked
        if (app != null && c.getPlaybackInfo().getPlaybackType() != MediaController.PlaybackInfo.PLAYBACK_TYPE_LOCAL) return false;
        MediaController.TransportControls t = c.getTransportControls();
        switch (what) {
            case "play": t.play(); break;
            case "pause": t.pause(); break;
            case "next": t.skipToNext(); break;
            case "previous": t.skipToPrevious(); break;
            case "seek": t.seekTo(ms); break;
            default: return false;
        }
        return true;
    }

    // ---- notifications --------------------------------------------------------------------

    @Override public void onNotificationPosted(StatusBarNotification s, RankingMap map) {
        Notification n = s.getNotification();
        if (isCall(n)) { call(s); return; }
        counted();
        Hub h = Hub.of(this);
        if (h.link == null || s.getPackageName().equals(getPackageName()) || !h.apps().contains(s.getPackageName())) return;
        if (s.isOngoing() || (n.flags & (Notification.FLAG_GROUP_SUMMARY | Notification.FLAG_LOCAL_ONLY)) != 0 || n.extras.containsKey(Notification.EXTRA_MEDIA_SESSION)) return;
        Ranking r = new Ranking();
        // what the phone itself would keep quiet about, such as in Do Not Disturb, stays quiet here too
        if (map != null && map.getRanking(s.getKey(), r) && (r.getImportance() < NotificationManager.IMPORTANCE_DEFAULT || !r.matchesInterruptionFilter() || r.isSuspended())) return;
        String title = text(n.extras, Notification.EXTRA_TITLE), text = text(n.extras, Notification.EXTRA_TEXT);
        if (title.isEmpty() && text.isEmpty()) return;
        String same = title + "\n" + text;
        if (same.equals(shown.put(s.getKey(), same))) return;
        if (h.flag("hide_text", false)) text = "";
        try {
            JSONObject o = new JSONObject().put("news", "note").put("key", s.getKey()).put("app", name(s.getPackageName())).put("title", title.isEmpty() ? name(s.getPackageName()) : cut(title, 60)).put("text", cut(text, 120));
            h.tell(new Link.Message(o, icon(s.getPackageName(), 50)));
        } catch (JSONException e) { throw new AssertionError(e); }
    }
    @Override public void onNotificationRemoved(StatusBarNotification s) {
        counted();
        try {
            if (calls.remove(s.getKey()) != null) Hub.of(this).tell(new JSONObject().put("news", "call.gone").put("key", s.getKey()));
            else if (shown.remove(s.getKey()) != null) Hub.of(this).tell(new JSONObject().put("news", "note.gone").put("key", s.getKey()));
        } catch (JSONException e) { throw new AssertionError(e); }
    }
    /** Several often come or go together. The Car Thing asks for the list itself once its page is open. */
    private void counted() { main.removeCallbacks(count); main.postDelayed(count, 400); }
    private String counted = "";
    private final Runnable count = () -> {
        Hub h = Hub.of(this);
        JSONArray a = h.link == null ? null : all();
        // a player or a download changes its own notification all the time, which is nothing new here
        if (a == null || a.toString().equals(counted)) return;
        counted = a.toString();
        try { h.tell(new JSONObject().put("news", "notes").put("count", a.length())); } catch (JSONException e) { throw new AssertionError(e); }
    };
    /**
     * What waits on the phone, newest first, from every app, whether it may pop up or not. Left out is what only
     * says that something is running: music, a call, a download. A summary counts if there is nothing under it.
     */
    private List<StatusBarNotification> waiting() {
        List<StatusBarNotification> l = new ArrayList<>();
        StatusBarNotification[] all;
        try { all = getActiveNotifications(); } catch (RuntimeException e) { return l; /* not connected yet */ }
        if (all == null) return l;
        java.util.Set<String> groups = new java.util.HashSet<>();
        for (StatusBarNotification s : all) if ((s.getNotification().flags & Notification.FLAG_GROUP_SUMMARY) == 0) groups.add(s.getGroupKey());
        for (StatusBarNotification s : all) {
            Notification n = s.getNotification();
            if (s.getPackageName().equals(getPackageName()) || s.isOngoing() || (n.flags & Notification.FLAG_FOREGROUND_SERVICE) != 0 || isCall(n) || n.extras.containsKey(Notification.EXTRA_MEDIA_SESSION)) continue;
            if ((n.flags & Notification.FLAG_GROUP_SUMMARY) != 0 && groups.contains(s.getGroupKey())) continue;
            if (text(n.extras, Notification.EXTRA_TITLE).isEmpty() && said(n.extras).isEmpty()) continue;
            l.add(s);
        }
        l.sort((a, b) -> Long.compare(b.getPostTime(), a.getPostTime()));
        return l.size() > 60 ? l.subList(0, 60) : l;
    }
    /** The long form where there is one: the whole mail, or its lines. */
    private static String said(Bundle b) {
        String whole = text(b, Notification.EXTRA_BIG_TEXT);
        CharSequence[] lines = b.getCharSequenceArray(Notification.EXTRA_TEXT_LINES);
        return !whole.isEmpty() ? whole : lines != null && lines.length > 0 ? String.join(". ", lines) : text(b, Notification.EXTRA_TEXT);
    }
    JSONArray all() {
        JSONArray a = new JSONArray();
        boolean hide = Hub.of(this).flag("hide_text", false);
        try {
            for (StatusBarNotification s : waiting()) {
                String app = name(s.getPackageName()), title = text(s.getNotification().extras, Notification.EXTRA_TITLE);
                a.put(new JSONObject().put("key", s.getKey()).put("from", s.getPackageName()).put("app", app).put("title", title.isEmpty() ? app : cut(title, 120)).put("text", hide ? "" : cut(said(s.getNotification().extras), 600)).put("at", s.getPostTime()));
            }
        } catch (JSONException e) { throw new AssertionError(e); }
        return a;
    }
    /** Only for an app that something waits from. */
    byte[] iconOf(String pkg) { for (StatusBarNotification s : waiting()) if (s.getPackageName().equals(pkg)) return icon(pkg, 56); return Link.Message.NONE; }
    private static String text(Bundle b, String k) { CharSequence c = b.getCharSequence(k); return c == null ? "" : c.toString().trim(); }
    private static String cut(String s, int n) { s = s.replaceAll("\\s+", " "); return s.codePointCount(0, s.length()) <= n ? s : s.substring(0, s.offsetByCodePoints(0, n)) + "…"; }
    private String name(String pkg) { try { return getPackageManager().getApplicationLabel(getPackageManager().getApplicationInfo(pkg, 0)).toString(); } catch (android.content.pm.PackageManager.NameNotFoundException e) { return ""; } }
    private byte[] icon(String pkg, int size) {
        try {
            Drawable d = getPackageManager().getApplicationIcon(pkg);
            Bitmap b = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888);
            d.setBounds(0, 0, size, size);
            d.draw(new Canvas(b));
            ByteArrayOutputStream o = new ByteArrayOutputStream();
            b.compress(Bitmap.CompressFormat.PNG, 100, o);
            return o.toByteArray();
        } catch (android.content.pm.PackageManager.NameNotFoundException e) { return Link.Message.NONE; }
    }

    // ---- calls ----------------------------------------------------------------------------

    private static boolean isCall(Notification n) { return Notification.CATEGORY_CALL.equals(n.category) && (n.extras.containsKey(Notification.EXTRA_CALL_TYPE) || n.fullScreenIntent != null || (n.flags & Notification.FLAG_ONGOING_EVENT) != 0); }
    private void call(StatusBarNotification s) {
        Notification n = s.getNotification();
        int type = n.extras.getInt(Notification.EXTRA_CALL_TYPE, n.fullScreenIntent != null ? Notification.CallStyle.CALL_TYPE_INCOMING : Notification.CallStyle.CALL_TYPE_ONGOING);
        boolean running = type == Notification.CallStyle.CALL_TYPE_ONGOING;
        Hub h = Hub.of(this);
        if (!h.flag("calls", true)) return;
        calls.put(s.getKey(), s);
        String who = text(n.extras, Notification.EXTRA_TITLE);
        android.app.Person p = n.extras.getParcelable(Notification.EXTRA_CALL_PERSON, android.app.Person.class);
        if (p != null && p.getName() != null) who = p.getName().toString();
        try { h.tell(new JSONObject().put("news", "call").put("key", s.getKey()).put("app", name(s.getPackageName())).put("name", who.isEmpty() ? "Unknown caller" : cut(who, 40)).put("running", running)); } catch (JSONException e) { throw new AssertionError(e); }
    }
    /** `what` is answer, decline or end. */
    boolean call(String key, String what) {
        StatusBarNotification s = calls.get(key);
        if (s == null) return false;
        TelecomManager t = getSystemService(TelecomManager.class);
        boolean answer = what.equals("answer");
        // for the phone's own calls
        if (t != null && s.getPackageName().equals(t.getDefaultDialerPackage()) && Hub.of(this).may(Manifest.permission.ANSWER_PHONE_CALLS)) {
            try { if (answer) { t.acceptRingingCall(); return true; } if (t.endCall()) return true; } catch (RuntimeException e) { /* then as below */ }
        }
        // for the calls of other apps: the button on the notification
        Bundle x = s.getNotification().extras;
        String k = answer ? Notification.EXTRA_ANSWER_INTENT : what.equals("end") ? Notification.EXTRA_HANG_UP_INTENT : Notification.EXTRA_DECLINE_INTENT;
        PendingIntent i = x.getParcelable(k, PendingIntent.class);
        if (i == null) return false;
        try {
            // from Android 14 on, answering in another app has to be allowed to open that app
            Bundle o = Build.VERSION.SDK_INT < 34 ? null : ActivityOptions.makeBasic().setPendingIntentBackgroundActivityStartMode(ActivityOptions.MODE_BACKGROUND_ACTIVITY_START_ALLOWED).toBundle();
            i.send(this, 0, null, null, null, null, o);
            return true;
        } catch (PendingIntent.CanceledException e) { return false; }
    }
}
