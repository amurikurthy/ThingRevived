package thing.revived.core;

/** What only the phone itself can do. The tests stand in for it. */
public interface Phone {
    /** Kept in this app's own storage. */
    String keep(String key);
    void keep(String key, String value);

    /** A square JPEG of the asked size. */
    byte[] fit(byte[] picture, int size) throws Trouble;

    /** The cover that the phone's own player shows for this song, or null. */
    byte[] coverNow(String title, String artist);

    /** Spotify's own player on this phone: play, pause, next, previous or seek. False if it isn't there. */
    boolean control(String what, long ms);

    /** Gets a sleeping Spotify app going, so that it can be told what to play. First quietly, then by opening it. */
    void wakeSpotify(boolean open);

    /** Answers, declines or ends a call. */
    void call(String key, String what) throws Trouble;

    /** Whether Spotify is linked changed. */
    void linkChanged();

    /** Where the services are. Tests put their own here. */
    default String base(String name, String real) { return real; }
}
