package thing.revived;

import android.app.Activity;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.content.res.ColorStateList;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.widget.Button;
import android.widget.CompoundButton;
import android.widget.LinearLayout;
import android.widget.Switch;
import android.widget.TextView;

/** The few shapes that the app's two screens are made of. */
final class Look {
    static final int TEXT = 0xFFFFFFFF, DIM = 0xFFA7A7A7, CARD = 0xFF181818, GREEN = 0xFF1ED760, WARM = 0xFFF3727F, DARK = 0xFF0B0B0B, LINE = 0xFF2A2A2A, GOOD = 0xFF1ED760;
    private final Activity a;
    Look(Activity a) { this.a = a; }

    int dp(float v) { return Math.round(v * a.getResources().getDisplayMetrics().density); }
    static LinearLayout.LayoutParams wide() { return new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT); }
    LinearLayout column() { LinearLayout l = new LinearLayout(a); l.setOrientation(LinearLayout.VERTICAL); l.setLayoutParams(wide()); return l; }
    /** Keeps `v` clear of the status and navigation bars, and of the keyboard. */
    void clear(View v) {
        int side = dp(16);
        v.setOnApplyWindowInsetsListener((x, i) -> {
            android.graphics.Insets s = i.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
            x.setPadding(s.left + side, s.top + side, s.right + side, s.bottom + side);
            return WindowInsets.CONSUMED;
        });
    }
    GradientDrawable round(int color, float r) { GradientDrawable d = new GradientDrawable(); d.setColor(color); d.setCornerRadius(dp(r)); return d; }
    LinearLayout card(ViewGroup in, String title) {
        LinearLayout l = column();
        l.setBackground(round(CARD, 20));
        l.setPadding(dp(18), dp(16), dp(18), dp(18));
        ((LinearLayout.LayoutParams) l.getLayoutParams()).topMargin = dp(14);
        if (title != null) { TextView t = text(l, title, 19, TEXT); t.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL)); t.setAccessibilityHeading(true); ((LinearLayout.LayoutParams) t.getLayoutParams()).topMargin = 0; }
        in.addView(l);
        return l;
    }
    TextView text(ViewGroup in, String s, float size, int color) {
        TextView t = new TextView(a);
        t.setText(s); t.setTextSize(size); t.setTextColor(color); t.setLineSpacing(0, 1.15f);
        LinearLayout.LayoutParams p = wide(); p.topMargin = dp(6);
        in.addView(t, p);
        return t;
    }
    Button button(ViewGroup in, String s, boolean first, Runnable then) {
        Button b = new Button(a);
        b.setText(s); b.setAllCaps(false); b.setTextSize(16); b.setTextColor(first ? DARK : TEXT); b.setStateListAnimator(null); b.setMinHeight(dp(48)); b.setMinimumHeight(dp(48)); b.setMinWidth(0); b.setMinimumWidth(0);
        b.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        GradientDrawable d = round(first ? GREEN : LINE, 24);
        b.setBackground(new RippleDrawable(ColorStateList.valueOf(0x33FFFFFF), d, null));
        b.setPadding(dp(20), 0, dp(20), 0);
        b.setOnClickListener(v -> then.run());
        LinearLayout.LayoutParams p = wide(); p.topMargin = dp(12);
        in.addView(b, p);
        return b;
    }
    /** What it is and why, with something at the end. */
    LinearLayout row(ViewGroup in, String title, String why, View end) {
        LinearLayout r = new LinearLayout(a);
        r.setGravity(Gravity.CENTER_VERTICAL); r.setMinimumHeight(dp(56));
        LinearLayout w = column();
        text(w, title, 16, TEXT);
        TextView t = text(w, why, 14, DIM); ((LinearLayout.LayoutParams) t.getLayoutParams()).topMargin = dp(1);
        r.addView(w, new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1));
        if (end != null) { LinearLayout.LayoutParams p = new LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT); p.leftMargin = dp(12); r.addView(end, p); }
        LinearLayout.LayoutParams p = wide(); p.topMargin = dp(8);
        in.addView(r, p);
        return r;
    }
    Switch toggle(ViewGroup in, String title, String why, boolean on, CompoundButton.OnCheckedChangeListener then) {
        Switch s = new Switch(a);
        s.setChecked(on); s.setContentDescription(title); s.setOnCheckedChangeListener(then);
        row(in, title, why, s).setOnClickListener(v -> s.toggle());
        return s;
    }
}
