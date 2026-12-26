package thing.revived;

import android.Manifest;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.Notification;
import android.app.PendingIntent;
import android.content.Intent;
import android.media.AudioFormat;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.ParcelFileDescriptor;
import android.speech.RecognitionListener;
import android.speech.RecognizerIntent;
import android.speech.SpeechRecognizer;
import android.util.Base64;
import android.util.Log;
import java.io.IOException;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.Locale;
import java.util.Map;
import org.json.JSONException;
import org.json.JSONObject;

/**
 * Turns what the Car Thing's microphones hear into words, with the phone's own speech service. The sound
 * comes over Bluetooth in tenths of a second, is held in memory until the words are there, and is never saved.
 *
 * The service on the phone itself is tried first, then the phone's usual one, which may use the internet.
 * Android lets an app out of sight have neither on some phones. Then a small window opens on the phone for as
 * long as it listens.
 */
final class Ears implements RecognitionListener {
    private static final int RATE = 16_000, MOST = 2 * RATE * 25;
    private static Ears now;

    private final Hub hub;
    private final long id;
    private final Handler main = new Handler(Looper.getMainLooper());
    /** Pieces that overtook an earlier one. */
    private final Map<Integer, byte[]> early = new HashMap<>();
    private int next, last = -1;
    private byte[] sound = new byte[2 * RATE * 5];
    private int size;
    private boolean whole, over;
    private SpeechRecognizer service;
    private ParcelFileDescriptor ear;
    private int turn = -1;
    private Listen window;

    private Ears(Hub hub, long id) { this.hub = hub; this.id = id; }

    /** {"id", "n", "pcm"}, then {"id", "n", "end"}, or {"id", "stop"} when nobody waits for the words any more. */
    static void news(Hub hub, JSONObject n) {
        long id = n.optLong("id");
        Ears e;
        synchronized (Ears.class) {
            if (n.has("stop")) { e = now; if (e != null && e.id == id) e.main.post(e::end); return; }
            e = now;
            if (e == null || e.id != id) {
                Ears old = e;
                if (old != null) old.main.post(old::end);
                now = e = new Ears(hub, id);
                e.main.post(e::begin);
            }
        }
        e.take(n.optInt("n"), n.has("end") ? null : Base64.decode(n.optString("pcm"), Base64.DEFAULT));
    }
    private synchronized void take(int n, byte[] b) {
        if (b == null) last = n; else early.put(n, b);
        for (byte[] p; (p = early.remove(next)) != null; next++) {
            int m = Math.min(p.length, MOST - size);
            if (size + m > sound.length) sound = Arrays.copyOf(sound, Math.min(MOST, 2 * sound.length));
            System.arraycopy(p, 0, sound, size, m);
            size += m;
        }
        if (next == last || size == MOST) whole = true;
        notifyAll();
    }

    private void begin() {
        if (!hub.may(Manifest.permission.RECORD_AUDIO)) { invite(); say("permission"); return; }
        main.postDelayed(() -> { if (!over) say("slow"); }, 40_000);
        turn();
    }
    /** Tries the next way. All of what was said so far is told again from the start. */
    private void turn() {
        let();
        turn++;
        if (turn == 0 && !SpeechRecognizer.isOnDeviceRecognitionAvailable(hub)) turn++;
        if (turn == 1 && !SpeechRecognizer.isRecognitionAvailable(hub)) { say("none"); return; }
        if (turn == 2) {
            try { hub.startActivity(new Intent(hub, Listen.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_NO_ANIMATION)); } catch (RuntimeException e) { say("none"); return; }
            main.postDelayed(() -> { if (!over && turn == 2 && window == null) say("none"); }, 3000);
            return;
        }
        if (turn > 3) { say("none"); return; }
        listen(turn == 0);
    }
    /** The window is there. */
    static void seen(Listen w) {
        Ears e; synchronized (Ears.class) { e = now; }
        if (e == null || e.over || e.turn != 2) { if (e == null || e.window != w) w.finish(); return; }
        e.window = w;
        e.turn();
    }
    private void listen(boolean here) {
        try {
            ParcelFileDescriptor[] p = ParcelFileDescriptor.createPipe();
            ear = p[0];
            service = here ? SpeechRecognizer.createOnDeviceSpeechRecognizer(hub) : SpeechRecognizer.createSpeechRecognizer(hub);
            service.setRecognitionListener(this);
            service.startListening(new Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
                .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_WEB_SEARCH)
                .putExtra(RecognizerIntent.EXTRA_LANGUAGE, Locale.getDefault().toLanguageTag())
                .putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
                .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE, ear)
                .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_CHANNEL_COUNT, 1)
                .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_ENCODING, AudioFormat.ENCODING_PCM_16BIT)
                .putExtra(RecognizerIntent.EXTRA_AUDIO_SOURCE_SAMPLING_RATE, RATE));
            Thread t = new Thread(() -> feed(p[1]), "ears"); t.setDaemon(true); t.start();
        } catch (IOException | RuntimeException e) { Log.w("ThingRevived", "speech: " + e.getClass().getSimpleName()); main.post(this::turn); }
    }
    private void feed(ParcelFileDescriptor to) {
        int at = 0;
        try (OutputStream o = new ParcelFileDescriptor.AutoCloseOutputStream(to)) {
            while (true) {
                byte[] b;
                synchronized (this) {
                    while (size == at && !whole && !over) wait();
                    if (over || size == at) return;
                    b = Arrays.copyOfRange(sound, at, size);
                }
                o.write(b);
                at += b.length;
            }
        } catch (IOException | InterruptedException e) { /* that service has stopped listening */ }
    }
    private void let() {
        if (service != null) { try { service.destroy(); } catch (RuntimeException e) { /* it is gone already */ } service = null; }
        if (ear != null) { try { ear.close(); } catch (IOException e) { /* closed */ } ear = null; }
    }
    /** Over, one way or another. */
    private void end() {
        synchronized (this) { over = true; early.clear(); sound = new byte[0]; size = 0; notifyAll(); }
        let();
        if (window != null) { window.finish(); window = null; }
        synchronized (Ears.class) { if (now == this) now = null; }
    }

    private void tell(JSONObject o) { try { hub.tell(o.put("news", "heard").put("id", id)); } catch (JSONException e) { throw new AssertionError(e); } }
    private void say(String wrong) { try { tell(new JSONObject().put("error", wrong)); } catch (JSONException e) { throw new AssertionError(e); } end(); }
    private void words(Bundle b, boolean done) {
        if (over) return;
        ArrayList<String> w = b == null ? null : b.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION);
        String s = w == null || w.isEmpty() ? "" : w.get(0);
        if (s.isEmpty() && !done) return;
        try { tell(new JSONObject().put("text", s).put("done", done)); } catch (JSONException e) { throw new AssertionError(e); }
        if (done) end();
    }
    private void invite() {
        NotificationManager m = hub.getSystemService(NotificationManager.class);
        m.createNotificationChannel(new NotificationChannel("setup", "Setup", NotificationManager.IMPORTANCE_HIGH));
        PendingIntent open = PendingIntent.getActivity(hub, 0, new Intent(hub, MainActivity.class), PendingIntent.FLAG_IMMUTABLE);
        m.notify(3, new Notification.Builder(hub, "setup").setSmallIcon(R.drawable.small).setContentTitle("Allow typing by voice").setContentText("Tap, then press Fix next to Microphone").setContentIntent(open).setAutoCancel(true).build());
    }

    // ---- what the speech service says ------------------------------------------------------

    @Override public void onPartialResults(Bundle b) { words(b, false); }
    @Override public void onResults(Bundle b) { words(b, true); }
    @Override public void onError(int code) {
        if (over) return;
        Log.i("ThingRevived", "speech: way " + turn + " gave error " + code);
        if (code == SpeechRecognizer.ERROR_NO_MATCH || code == SpeechRecognizer.ERROR_SPEECH_TIMEOUT) words(null, true);
        else if (code == SpeechRecognizer.ERROR_NETWORK || code == SpeechRecognizer.ERROR_NETWORK_TIMEOUT) say("offline");
        else turn();
    }
    @Override public void onReadyForSpeech(Bundle b) { }
    @Override public void onBeginningOfSpeech() { }
    @Override public void onRmsChanged(float v) { }
    @Override public void onBufferReceived(byte[] b) { }
    @Override public void onEndOfSpeech() { try { tell(new JSONObject().put("enough", true)); } catch (JSONException e) { throw new AssertionError(e); } }
    @Override public void onEvent(int n, Bundle b) { }
}
