package thing.revived.core;

/** Tells a cover from the sign that a player shows while it has none, such as a white disc on black. */
public final class Plain {
    private Plain() {}
    /** No color anywhere, and nearly all of it in two flat tones. A photograph in black and white has many. */
    public static boolean is(int[] argb) {
        int[] tones = new int[16];
        for (int c : argb) {
            int r = c >> 16 & 255, g = c >> 8 & 255, b = c & 255;
            if (Math.max(r, Math.max(g, b)) - Math.min(r, Math.min(g, b)) > 24) return false;
            tones[(r + g + b) / 3 >> 4]++;
        }
        // the edge of a flat tone may fall between two steps
        int first = 0; for (int i = 0; i < 16; i++) if (near(tones, i) > near(tones, first)) first = i;
        int second = -1; for (int i = 0; i < 16; i++) if (Math.abs(i - first) > 2 && (second < 0 || near(tones, i) > near(tones, second))) second = i;
        return near(tones, first) + near(tones, second) > argb.length * 0.72 && near(tones, first) > argb.length * 0.3;
    }
    private static int near(int[] t, int i) { return (i > 0 ? t[i - 1] : 0) + t[i] + (i < 15 ? t[i + 1] : 0); }
}
