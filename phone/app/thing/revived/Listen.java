package thing.revived;

import android.app.Activity;
import android.os.Bundle;
import android.view.Gravity;
import android.widget.LinearLayout;

/** Shown while the phone turns what the Car Thing hears into words, on phones that need to show it. See Ears. */
public final class Listen extends Activity {
    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        setShowWhenLocked(true);
        setTurnScreenOn(true);
        Look look = new Look(this);
        LinearLayout page = look.column();
        page.setGravity(Gravity.BOTTOM);
        look.clear(page);
        LinearLayout c = look.card(page, "Listening through your Car Thing");
        look.text(c, "This closes by itself.", 15, Look.DIM);
        setContentView(page);
        page.setOnClickListener(v -> finish());
    }
    @Override protected void onResume() { super.onResume(); Ears.seen(this); }
}
