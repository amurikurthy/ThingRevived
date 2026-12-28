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
    private boolean on, here, moved, played;
    private long at, since, length, said = -1, saidAt, stopped = -MOVE - 1;
    /** Since when the player itself says that it plays elsewhere, or -1. */
    private long honest = -1;

    /**
     * What the player says. `away` is whether it says that it plays on another device, and `stamp` when it set
     * `ms`. `guess`: take it to play elsewhere if that is what it looks like, though it says that it is paused.
     * All times are in milliseconds.
     */
    public void says(String now, boolean away, boolean plays, long ms, long stamp, long whole, long time, boolean guess) {
        boolean other = !now.equals(song), first = song == null;
        long old = at(time), set = stamp > 0 && stamp <= time ? stamp : time;
        boolean ran = on(time), wasHere = here;
        length = whole;
        // songs that change, or a place that moves on with the clock, from one time that it says it is paused here
        // to the next: then it plays, and not here. Right after it played here it is just a pause, or the end
        // of a playlist
        if (plays) moved = false;
        else if (guess && !away && !first && !played && (other || (ms - said > 1500 && Math.abs((ms - said) - (set - saidAt)) < 3000))) moved = true;
        played = plays;
        here = !away && !moved;
        // one that has said so for a while means it when it says that it is paused
        boolean trust = honest >= 0 && time - honest > MOVE;
        if (!(away && plays)) honest = -1; else if (honest < 0) honest = time;
        // where it is by now, if it has gone on since the player said so
        long going = ms + (time - set);
        if (whole > 0 && going >= whole) going = ms < whole ? ms : 0;
        if (plays || here) {
            // here it is always right
            if (!plays && ran && !other) stopped = time; else if (plays || other) stopped = time - MOVE - 1;
            set(plays, ms, time);
        } else if (trust && !other) set(false, ms, time);
        else if (first) set(guess, guess ? going : ms, time);
        // the place that stands still may be left over from the song before
        else if (other) set(true, ms == said ? 0 : going, time);
        else if (wasHere && (ran || time - stopped <= MOVE)) set(true, old, time);
        else if (ms != said) set(ran || moved, moved ? going : ms, time);
        song = now;
        if (ms != said || other) { said = ms; saidAt = set; }
    }
    /** What was pressed on the Car Thing, for a song that is elsewhere. */
    public void pressed(boolean plays, long ms, long time) { if (!here) set(plays, ms, time); }
    private void set(boolean plays, long ms, long time) { on = plays; at = ms; since = time; }

    public boolean elsewhere() { return song != null && !here; }
    public boolean on(long time) { return on && (here || length <= 0 || at + time - since < length + OVER); }
    public long at(long time) { long t = at + (on ? time - since : 0); return length > 0 ? Math.min(t, length) : t; }
}
