package thing.revived;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.app.NotificationManager;
import android.bluetooth.BluetoothAdapter;
import android.bluetooth.BluetoothDevice;
import android.companion.AssociationInfo;
import android.companion.AssociationRequest;
import android.companion.BluetoothDeviceFilter;
import android.companion.CompanionDeviceManager;
import android.content.ActivityNotFoundException;
import android.content.BroadcastReceiver;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.IntentSender;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Bundle;
import android.provider.Settings;
import android.text.InputType;
import android.util.Log;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import java.util.Locale;
import java.util.regex.Pattern;
import thing.revived.core.Spotify;

/** The one screen: the Car Thing, Spotify, what the app may do, and what pops up. */
public final class MainActivity extends Activity {
    private static final String[] ASKED = { Manifest.permission.BLUETOOTH_CONNECT, Manifest.permission.POST_NOTIFICATIONS };
    private Hub hub;
    private Look look;
    private LinearLayout page;
    private EditText id;
    /** What to go on with once a permission has been given. */
    private Runnable after;
    private boolean wentForAccess, busy;
    private final BroadcastReceiver paired = new BroadcastReceiver() {
        @Override public void onReceive(Context c, Intent i) {
            if (i.getIntExtra(BluetoothDevice.EXTRA_BOND_STATE, 0) == BluetoothDevice.BOND_BONDED) LinkService.start(c);
            draw();
        }
    };

    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        hub = Hub.of(this);
        look = new Look(this);
        page = look.column();
        look.clear(page);
        ScrollView s = new ScrollView(this);
        s.setFillViewport(true); s.setClipToPadding(false);
        s.addView(page, new ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT));
        setContentView(s);
        if (b == null) back(getIntent()); else wentForAccess = b.getBoolean("access");
    }
    @Override protected void onSaveInstanceState(Bundle b) { super.onSaveInstanceState(b); b.putBoolean("access", wentForAccess); }
    @Override protected void onNewIntent(Intent i) { super.onNewIntent(i); setIntent(i); back(i); }
    @Override protected void onStart() {
        super.onStart();
        hub.screen = this::draw;
        registerReceiver(paired, new IntentFilter(BluetoothDevice.ACTION_BOND_STATE_CHANGED), RECEIVER_EXPORTED);
        LinkService.start(this);
        Update.look(hub);
        draw();
    }
    @Override protected void onStop() { hub.screen = null; unregisterReceiver(paired); super.onStop(); }

    // ---- what is on it --------------------------------------------------------------------

    private void draw() {
        // not while something is typed
        if (id != null && id.hasFocus() && !busy) return;
        page.removeAllViews();
        id = null;
        look.text(page, "ThingRevived", 28, Look.TEXT);
        String say = hub.say; hub.say = null;
        if (say != null) say(say);
        update();
        carThing(look.card(page, "Car Thing"));
        spotify(look.card(page, hub.questions.spotify.linked() ? "Spotify" : "Spotify library, if you want it"));
        permissions(look.card(page, "Permissions"));
        popUps(look.card(page, "On the Car Thing"));
        LinearLayout u = look.card(page, "Updates");
        look.toggle(u, "Update this app by itself", "New versions go in while the Car Thing is off, or has long been quiet. If Android wants a tap for one, a silent notification says so.", hub.flag(Update.ALONE, true), (v, on) -> { hub.set(Update.ALONE, on); Updater.plan(hub); draw(); });
        LinearLayout c = look.card(page, "Something not right?");
        look.text(c, "A report says what the players on this phone did lately and what the Car Thing asked for. Song names, sign-ins and notification texts are not in it. You see it first and choose where it goes.", 15, Look.DIM);
        look.button(c, "Look at the report", false, this::report);
        String car = hub.keep("car_version");
        look.text(page, "App " + hub.version() + (car == null ? "" : ", Car Thing " + car) + ". What your notifications say goes to the Car Thing and nowhere else, and is never saved.", 13, Look.DIM);
    }

    private void update() {
        thing.revived.core.Release r = Update.found;
        if (r != null) {
            LinearLayout c = look.card(page, "Version " + r.version + " is out");
            look.text(c, (Update.alone(hub, r) ? "It goes in by itself once the Car Thing is off. " : "") + "It brings the Car Thing’s update along. This app closes for a moment while Android puts it in.", 15, Look.DIM);
            look.button(c, Update.busy == null ? "Update this app" : Update.busy, true, () -> Update.install(hub)).setEnabled(Update.busy == null);
        }
        if (hub.link != null && hub.carIsBehind()) {
            String v = hub.car().optString("version");
            LinearLayout c = look.card(page, "Car Thing " + v + " is ready");
            look.text(c, "It goes over Bluetooth while the music plays, and the Car Thing restarts at the end. If the new version doesn’t start, the one it has now comes back.", 15, Look.DIM);
            look.button(c, "Update the Car Thing", true, () -> { try { hub.tell(new org.json.JSONObject().put("news", "update.start").put("car", hub.car())); say("Your Car Thing shows how far it is. Keep it plugged in and near the phone."); } catch (org.json.JSONException e) { throw new AssertionError(e); } });
        }
    }

    private void carThing(LinearLayout c) {
        boolean may = hub.may(Manifest.permission.BLUETOOTH_CONNECT);
        BluetoothAdapter a = hub.bluetooth();
        if (hub.link != null) {
            look.text(c, "Connected", 16, Look.GOOD);
            if (!hub.matches) look.text(c, "The app and the Car Thing come from different versions. Update both to the newest.", 15, Look.WARM);
        } else if (a == null) look.text(c, "This phone has no Bluetooth.", 15, Look.WARM);
        else if (may && !a.isEnabled()) {
            look.text(c, "Bluetooth is off.", 15, Look.WARM);
            look.button(c, "Turn it on", true, () -> startActivityForResult(new Intent(BluetoothAdapter.ACTION_REQUEST_ENABLE), 2));
        } else if (may && hub.carThing() != null && known()) {
            look.text(c, "Paired. It connects by itself when the Car Thing is on and near.", 15, Look.DIM);
            look.button(c, "Look for it now", false, () -> LinkService.start(this));
            look.button(c, "Set it up again", false, this::connect);
        } else {
            look.text(c, "Turn the Car Thing on and keep it near the phone. If both show a number, check that it is the same and accept it on the phone.", 15, Look.DIM);
            look.button(c, "Connect the Car Thing", true, this::connect);
        }
    }

    private void spotify(LinearLayout c) {
        Spotify s = hub.questions.spotify;
        if (!hub.installed(Hub.SPOTIFY)) look.text(c, "The Spotify app isn’t on this phone. You can still control Spotify elsewhere, but to play here, install it.", 15, Look.WARM);
        if (s.linked()) {
            look.text(c, "Linked", 16, Look.GOOD);
            long days = s.daysLeft();
            look.text(c, days > 0 ? "Spotify asks you to approve it again in about " + days + " days." : "Spotify may ask you to link it again soon.", 14, Look.DIM);
            look.button(c, "Link again", false, this::link);
            look.button(c, "Unlink", false, () -> new AlertDialog.Builder(this).setTitle("Unlink Spotify?").setMessage("The Car Thing can’t show your library until you link it again.").setPositiveButton("Unlink", (d, w) -> new Thread(s::unlink).start()).setNegativeButton("Keep it", null).show());
            return;
        }
        look.text(c, "Not needed for the player: songs, covers, lyrics and buttons already come from the Spotify app on this phone. Linking adds what Spotify gives only to its own developers’ apps: your playlists and their songs, albums, search, and choosing the device.", 15, Look.TEXT);
        look.text(c, "It signs in with your own free app on Spotify’s developer page. If you made one for this Car Thing before, use the same one.", 15, Look.DIM);
        look.text(c, "1.  Open the page and make an app with the Web API ticked.\n2.  Paste the return address into Redirect URIs, press Add, then Save.\n3.  Copy its Client ID, not the secret, into the box here.", 15, Look.TEXT);
        look.button(c, "Open Spotify’s developer page", false, () -> open("https://developer.spotify.com/dashboard"));
        look.button(c, "Copy the return address", false, () -> { getSystemService(ClipboardManager.class).setPrimaryClip(ClipData.newPlainText("Return address", Spotify.RETURN)); });
        id = new EditText(this);
        id.setHint("Client ID"); id.setText(s.clientId()); id.setTextColor(Look.TEXT); id.setHintTextColor(Look.DIM); id.setTextSize(16); id.setSingleLine(true); id.setMinHeight(look.dp(52));
        id.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS | InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD);
        id.setBackground(look.round(Look.LINE, 12)); id.setPadding(look.dp(14), 0, look.dp(14), 0);
        LinearLayout.LayoutParams p = Look.wide(); p.topMargin = look.dp(12);
        c.addView(id, p);
        look.button(c, busy ? "Linking…" : "Link Spotify", true, this::link).setEnabled(!busy);
    }

    private void permissions(LinearLayout c) {
        permission(c, "Nearby devices", "To talk to the Car Thing.", hub.may(Manifest.permission.BLUETOOTH_CONNECT), () -> ask(null, Manifest.permission.BLUETOOTH_CONNECT));
        permission(c, "Notification access", "For the song that is on in any app, calls, your notifications, and the pop-ups you choose.", access(), this::giveAccess);
        permission(c, "Phone calls", "To answer and hang up from the Car Thing. It can’t place calls or see your call list.", hub.may(Manifest.permission.ANSWER_PHONE_CALLS), () -> ask(null, Manifest.permission.ANSWER_PHONE_CALLS));
        permission(c, "Notifications", "For a quiet note while it is connected.", hub.may(Manifest.permission.POST_NOTIFICATIONS), () -> ask(null, Manifest.permission.POST_NOTIFICATIONS));
        permission(c, "Start by itself", "To connect when the Car Thing turns on, without opening this app.", known(), this::connect);
        if (!access() && wentForAccess) {
            look.text(c, "If Android called notification access a restricted setting: open App info below, tap the three dots at the top, choose Allow restricted settings, then come back and try again. Android does this with apps that aren’t from a store.", 14, Look.WARM);
            look.button(c, "Open App info", false, this::appInfo);
        }
        look.text(c, "Given when you installed it: the internet, and running while the Car Thing is connected. It never asks for your location, contacts, messages or files.", 13, Look.DIM);
    }
    private void permission(LinearLayout c, String name, String why, boolean given, Runnable fix) {
        if (given) { TextView t = new TextView(this); t.setText("On"); t.setTextColor(Look.GOOD); t.setTextSize(16); look.row(c, name, why, t); return; }
        LinearLayout hold = look.column();
        Button b = look.button(hold, "Fix", true, fix);
        b.setContentDescription("Fix " + name);
        hold.removeView(b);
        look.row(c, name, why, b);
    }

    private void popUps(LinearLayout c) {
        look.toggle(c, "Get Spotify ready", "When the Car Thing connects and nothing plays. Spotify may open on the phone.", hub.flag("wake_spotify", true), (v, on) -> hub.set("wake_spotify", on));
        look.toggle(c, "Show calls", "Who is calling, with Answer and Decline.", hub.flag("calls", true), (v, on) -> hub.set("calls", on));
        look.toggle(c, "Show what messages say", "Off, a pop-up and the notifications page only name the app and who wrote.", !hub.flag("hide_text", false), (v, on) -> hub.set("hide_text", !on));
        int n = hub.apps().size();
        look.button(c, "Choose which apps pop up (" + n + ")", false, () -> startActivity(new Intent(this, AppsActivity.class)));
    }

    private void report() {
        String r = hub.report();
        new AlertDialog.Builder(this).setTitle("Report").setMessage(r).setNegativeButton("Close", null)
            .setPositiveButton("Share", (d, w) -> startActivity(Intent.createChooser(new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, r), null))).show();
    }

    // ---- permissions ----------------------------------------------------------------------

    private boolean access() { return getSystemService(NotificationManager.class).isNotificationListenerAccessGranted(new ComponentName(this, Notes.class)); }
    private void giveAccess() {
        wentForAccess = true;
        ComponentName me = new ComponentName(this, Notes.class);
        try { startActivity(new Intent(Settings.ACTION_NOTIFICATION_LISTENER_DETAIL_SETTINGS).putExtra(Settings.EXTRA_NOTIFICATION_LISTENER_COMPONENT_NAME, me.flattenToString())); }
        catch (ActivityNotFoundException e) { startActivity(new Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS)); }
    }
    private void appInfo() { startActivity(new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", getPackageName(), null))); }
    private void ask(Runnable then, String... which) { after = then; requestPermissions(which, 1); }
    @Override public void onRequestPermissionsResult(int n, String[] names, int[] given) {
        Runnable then = after; after = null;
        for (int i = 0; i < names.length; i++)
            // Android no longer asks after two refusals, so the way there is through Settings
            if (given[i] != PackageManager.PERMISSION_GRANTED && !shouldShowRequestPermissionRationale(names[i]) && hub.flag("refused " + names[i], false)) { appInfo(); break; }
            else if (given[i] != PackageManager.PERMISSION_GRANTED) hub.set("refused " + names[i], true);
        if (then != null && hub.may(Manifest.permission.BLUETOOTH_CONNECT)) then.run(); else LinkService.start(this);
        draw();
    }

    // ---- the Car Thing --------------------------------------------------------------------

    private CompanionDeviceManager companions() { return getSystemService(CompanionDeviceManager.class); }
    /** Whether Android knows it as this app's companion, which lets the app start by itself. */
    private boolean known() { return companions() != null && !companions().getMyAssociations().isEmpty(); }
    private void connect() {
        if (!hub.may(Manifest.permission.BLUETOOTH_CONNECT)) { ask(this::connect, ASKED); return; }
        if (!hub.bluetooth().isEnabled()) { startActivityForResult(new Intent(BluetoothAdapter.ACTION_REQUEST_ENABLE), 2); return; }
        BluetoothDeviceFilter.Builder f = new BluetoothDeviceFilter.Builder();
        BluetoothDevice have = hub.carThing();
        // one that is paired already is not searched for, but asked for by its address
        if (have != null) f.setAddress(have.getAddress()); else f.setNamePattern(Pattern.compile("ThingRevived.*"));
        AssociationRequest r = new AssociationRequest.Builder().addDeviceFilter(f.build()).setSingleDevice(have != null).build();
        companions().associate(r, getMainExecutor(), new CompanionDeviceManager.Callback() {
            @Override public void onAssociationPending(IntentSender s) { try { startIntentSenderForResult(s, 3, null, 0, 0, 0); } catch (IntentSender.SendIntentException e) { Log.w("ThingRevived", "no chooser"); } }
            @Override public void onAssociationCreated(AssociationInfo i) { chosen(i); }
            @Override public void onFailure(CharSequence why) { draw(); }
        });
    }
    private void chosen(AssociationInfo i) {
        if (i.getDeviceMacAddress() == null) return;
        String at = i.getDeviceMacAddress().toString().toUpperCase(Locale.ROOT);
        for (AssociationInfo old : companions().getMyAssociations()) if (old.getId() != i.getId()) companions().disassociate(old.getId());
        hub.keep("car_thing", at);
        try { companions().startObservingDevicePresence(at); } catch (RuntimeException e) { Log.w("ThingRevived", "presence: " + e.getClass().getSimpleName()); }
        BluetoothDevice d = hub.bluetooth().getRemoteDevice(at);
        if (d.getBondState() == BluetoothDevice.BOND_NONE) d.createBond(); else LinkService.start(this);
        draw();
    }
    @Override protected void onActivityResult(int n, int result, Intent i) {
        super.onActivityResult(n, result, i);
        if (n == 2 && result == RESULT_OK) { if (hub.carThing() == null) connect(); else LinkService.start(this); }
        draw();
    }

    // ---- Spotify --------------------------------------------------------------------------

    private void open(String page) { try { startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(page))); } catch (ActivityNotFoundException e) { say("There is no browser on this phone."); } }
    private void say(String s) { if (!isFinishing()) new AlertDialog.Builder(this).setMessage(s).setPositiveButton("OK", null).show(); }
    private void link() {
        Spotify s = hub.questions.spotify;
        if (id != null) {
            String t = id.getText().toString().trim();
            if (!Spotify.validId(t)) { say("A Client ID has 32 letters and digits. It is on your app’s page, under Settings."); return; }
            id.clearFocus();
            s.setClientId(t);
        }
        open(s.begin());
    }
    /** Spotify's answer, by way of the return page. */
    private void back(Intent i) {
        Uri u = i == null ? null : i.getData();
        if (u == null || !"thingrevived".equals(u.getScheme())) return;
        i.setData(null);
        String state = u.getQueryParameter("state"), code = u.getQueryParameter("code"), error = u.getQueryParameter("error");
        busy = true;
        new Thread(() -> {
            String wrong = hub.questions.spotify.finish(state, code, error);
            runOnUiThread(() -> { busy = false; if (wrong != null) say(wrong); else getSystemService(NotificationManager.class).cancel(2); if (id != null) id.clearFocus(); draw(); });
        }).start();
    }
}
