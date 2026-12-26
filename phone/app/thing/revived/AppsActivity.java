package thing.revived;

import android.app.Activity;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.graphics.drawable.Drawable;
import android.os.Bundle;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.ArrayAdapter;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ListView;
import android.widget.Switch;
import android.widget.TextView;
import java.text.Collator;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Set;
import java.util.TreeMap;

/** Which apps' notifications pop up on the Car Thing. */
public final class AppsActivity extends Activity {
    private record App(String pkg, String name, Drawable icon) {}
    private Hub hub;
    private Look look;

    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        hub = Hub.of(this);
        look = new Look(this);
        LinearLayout page = look.column();
        look.clear(page);
        look.text(page, "Which apps pop up", 24, Look.TEXT);
        look.text(page, "The notifications page on the Car Thing has all of them, from every app.", 14, Look.DIM);
        look.text(page, "A pop-up is a small card for a few seconds. What your phone keeps quiet about stays quiet here too, and Android hides sign-in codes.", 14, Look.DIM);
        ListView list = new ListView(this);
        list.setDivider(null);
        list.setPadding(0, look.dp(10), 0, 0);
        page.addView(list, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));
        setContentView(page);
        new Thread(() -> { List<App> a = all(); runOnUiThread(() -> list.setAdapter(new Rows(a))); }).start();
    }
    /** The ones that are on come first, then by name. */
    private List<App> all() {
        PackageManager p = getPackageManager();
        Set<String> on = hub.apps();
        TreeMap<String, App> found = new TreeMap<>();
        for (ResolveInfo r : p.queryIntentActivities(new Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER), PackageManager.ResolveInfoFlags.of(0))) {
            String k = r.activityInfo.packageName;
            if (!k.equals(getPackageName()) && !found.containsKey(k)) found.put(k, new App(k, r.activityInfo.applicationInfo.loadLabel(p).toString(), r.activityInfo.applicationInfo.loadIcon(p)));
        }
        List<App> l = new ArrayList<>(found.values());
        l.sort(Comparator.comparing((App x) -> !on.contains(x.pkg)).thenComparing(App::name, Collator.getInstance()));
        return l;
    }

    private final class Rows extends ArrayAdapter<App> {
        Rows(List<App> l) { super(AppsActivity.this, 0, l); }
        @Override public View getView(int n, View old, ViewGroup in) {
            App a = getItem(n);
            LinearLayout r = (LinearLayout) old;
            if (r == null) {
                r = new LinearLayout(getContext());
                r.setGravity(Gravity.CENTER_VERTICAL); r.setMinimumHeight(look.dp(60));
                r.addView(new ImageView(getContext()), new LinearLayout.LayoutParams(look.dp(36), look.dp(36)));
                TextView t = new TextView(getContext());
                t.setTextSize(16); t.setTextColor(Look.TEXT); t.setPadding(look.dp(14), 0, look.dp(14), 0);
                r.addView(t, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
                Switch s = new Switch(getContext());
                s.setClickable(false); s.setFocusable(false);
                r.addView(s);
            }
            Switch s = (Switch) r.getChildAt(2);
            ((ImageView) r.getChildAt(0)).setImageDrawable(a.icon);
            ((TextView) r.getChildAt(1)).setText(a.name);
            s.setChecked(hub.apps().contains(a.pkg)); s.setContentDescription(a.name);
            r.setOnClickListener(v -> {
                Set<String> on = hub.apps();
                boolean now = !on.remove(a.pkg);
                if (now) on.add(a.pkg);
                hub.apps(on);
                s.setChecked(now);
            });
            return r;
        }
    }
}
