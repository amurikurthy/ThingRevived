package thing.revived.core;

/**
 * Where a song is that plays on another device. A player on the phone still names such a song, but Spotify's
 * says that it is paused, at a place that stands still. So the time is kept here: a song that comes up while
 * the one before played elsewhere starts at that moment, and one that moves there goes on from where it was on
 * the phone. A press on the Car Thing is known. A pause on the other device is not, so then the time runs on to
 * the end of the song.
 */
public final class Elsewhere {
    /** How long a song may take to start on the device that it moves to. */
    private static final long MOVE = 15_000;
    /** The next song takes a moment to come up. */
    public static final long OVER = 5_000;
    private String song;
    private boolean on, here;
    private long at, since, length, said = -1, stopped = -MOVE - 1;
    /** Since when the player itself says that it plays elsewhere, or -1. */
    private long honest = -1;

    /** What the player says. `away` is whether it plays on another device. All times are in milliseconds. */
    public void says(String now, boolean away, boolean plays, long ms, long whole, long time) {
        boolean other = !now.equals(song), first = song == null;
        long old = at(time);
        boolean ran = on(time);
        length = whole;
        // one that has said so for a while means it when it says that it is paused
        boolean trust = honest >= 0 && time - honest > MOVE;
        if (!(away && plays)) honest = -1; else if (honest < 0) honest = time;
        if (plays || !away) {
            // here it is always right
            if (!plays && ran && !other) stopped = time; else if (plays || other) stopped = time - MOVE - 1;
            set(plays, ms, time);
        } else if (first || (trust && !other)) set(false, ms, time);
        // the place that stands still may be left over from the song before
        else if (other) set(true, ms == said || ms >= whole ? 0 : ms, time);
        else if (here && (ran || time - stopped <= MOVE)) set(true, old, time);
        else if (ms != said) set(ran, ms, time);
        here = !away; song = now; said = ms;
    }
    /** What was pressed on the Car Thing, for a song that is elsewhere. */
    public void pressed(boolean plays, long ms, long time) { if (!here) set(plays, ms, time); }
    private void set(boolean plays, long ms, long time) { on = plays; at = ms; since = time; }

    public boolean on(long time) { return on && (here || length <= 0 || at + time - since < length + OVER); }
    public long at(long time) { long t = at + (on ? time - since : 0); return length > 0 ? Math.min(t, length) : t; }
}
