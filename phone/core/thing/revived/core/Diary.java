package thing.revived.core;

import java.text.SimpleDateFormat;
import java.util.ArrayDeque;
import java.util.Date;
import java.util.Locale;

/**
 * What happened lately, for a report that someone chooses to send. It is only in memory. No song names,
 * sign-ins, addresses or notification texts go in here.
 */
public final class Diary {
    private static final int MOST = 250;
    private final ArrayDeque<String> lines = new ArrayDeque<>();
    private String last = "";
    public synchronized void add(String what) {
        // the time that passes is no news
        String same = what.replaceAll("set \\d+ s ago", "");
        if (same.equals(last)) return;
        last = same;
        lines.add(new SimpleDateFormat("HH:mm:ss", Locale.ROOT).format(new Date()) + " " + what);
        if (lines.size() > MOST) lines.remove();
    }
    public synchronized String all() { return String.join("\n", lines); }
}
