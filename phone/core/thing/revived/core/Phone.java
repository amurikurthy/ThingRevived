package thing.revived.core;

import java.io.IOException;
import org.json.JSONArray;
import org.json.JSONObject;

/** What only the phone itself can do. The tests stand in for it. */
public interface Phone {
    /** Kept in this app's own storage. */
    String keep(String key);
    void keep(String key, String value);

    /** A square JPEG of the asked size. */
    byte[] fit(byte[] picture, int size) throws Trouble;

    /** The cover that the phone's own player shows for this song, or null. */
    byte[] coverNow(String title, String artist);
    /** Whether that picture is no cover but the sign that a player shows while it has none: a few flat greys. */
    default boolean plain(byte[] jpeg) { return false; }

    /** Spotify's own player on this phone: play, pause, next, previous or seek. False if it isn't there. */
    boolean control(String what, long ms);

    /** Gets a sleeping Spotify app going, so that it can be told what to play. First quietly, then by opening it. */
    void wakeSpotify(boolean open);

    /** What comes next in the phone's own player, as [{"id", "title", "artist"}]. */
    JSONArray upNext();

    /** What waits in the phone's notifications, as [{"key", "from", "app", "title", "text", "at"}], or null without access to them. */
    JSONArray notes();
    /** The picture of an app that something in them is from. */
    byte[] noteIcon(String app);

    /** The Car Thing's system that this app brought along: {"version", "layout", "size"}, or null. */
    JSONObject car();
    /** A piece of it. */
    byte[] carPart(long at, int size) throws IOException;

    /** Answers, declines or ends a call. */
    void call(String key, String what) throws Trouble;

    /** Spotify said that music plays, here or on another device. */
    default void playing() { }

    /** Whether Spotify is linked changed. */
    void linkChanged();

    /** Where the services are. Tests put their own here. */
    default String base(String name, String real) { return real; }
}
