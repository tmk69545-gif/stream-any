package android.text;

import org.jsoup.Jsoup;

public final class Html {
    public static final int FROM_HTML_MODE_LEGACY = 0;
    public static final int FROM_HTML_MODE_COMPACT = 63;

    private Html() {}

    public static String fromHtml(String source) {
        return source == null ? "" : Jsoup.parse(source).text();
    }

    public static String fromHtml(String source, int flags) {
        return fromHtml(source);
    }
}
