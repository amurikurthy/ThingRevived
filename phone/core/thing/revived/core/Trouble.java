package thing.revived.core;

/** Why a question has no answer, in a word that the Car Thing knows. */
public final class Trouble extends Exception {
    final String code; final long wait;
    public Trouble(String code, long wait, String text) { super(text); this.code = code; this.wait = wait; }
    public Trouble(String code) { this(code, 0, ""); }
}
