package android.util;

public final class Base64 {
    public static final int DEFAULT = 0;
    public static final int NO_PADDING = 1;
    public static final int NO_WRAP = 2;
    public static final int CRLF = 4;
    public static final int URL_SAFE = 8;
    public static final int NO_CLOSE = 16;

    private Base64() {}

    public static byte[] decode(String str, int flags) {
        if (str == null) return new byte[0];
        String cleaned = str.trim();
        if ((flags & URL_SAFE) != 0) {
            cleaned = cleaned.replaceAll("\\s+", "");
        }
        return decode(cleaned.getBytes(java.nio.charset.StandardCharsets.UTF_8), flags);
    }

    public static byte[] decode(byte[] input, int flags) {
        if (input == null || input.length == 0) return new byte[0];
        java.util.Base64.Decoder dec = (flags & URL_SAFE) != 0
                ? java.util.Base64.getUrlDecoder()
                : java.util.Base64.getMimeDecoder();
        return dec.decode(input);
    }

    public static String encodeToString(byte[] input, int flags) {
        java.util.Base64.Encoder enc = (flags & URL_SAFE) != 0
                ? java.util.Base64.getUrlEncoder()
                : java.util.Base64.getEncoder();
        if ((flags & NO_PADDING) != 0) enc = enc.withoutPadding();
        String s = enc.encodeToString(input);
        return (flags & NO_WRAP) != 0 ? s.replace("\n", "").replace("\r", "") : s;
    }

    public static byte[] encode(byte[] input, int flags) {
        return encodeToString(input, flags).getBytes(java.nio.charset.StandardCharsets.UTF_8);
    }
}
