package android.net;

import java.net.URI;
import java.net.URLDecoder;
import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;
import java.util.*;

public class Uri {
    private final URI uri;
    private final String raw;

    private Uri(String raw) {
        this.raw = raw == null ? "" : raw;
        URI parsed = null;
        try {
            parsed = URI.create(this.raw);
        } catch (IllegalArgumentException ignored) {}
        this.uri = parsed;
    }

    public static Uri parse(String uriString) {
        return new Uri(uriString);
    }

    public static String encode(String s) {
        return s == null ? null : URLEncoder.encode(s, StandardCharsets.UTF_8);
    }

    public static String decode(String s) {
        return s == null ? null : URLDecoder.decode(s, StandardCharsets.UTF_8);
    }

    public String getScheme() { return uri != null ? uri.getScheme() : null; }
    public String getHost() { return uri != null ? uri.getHost() : null; }
    public String getPath() { return uri != null ? uri.getPath() : null; }
    public String getQuery() { return uri != null ? uri.getRawQuery() : null; }
    public String getLastPathSegment() {
        String p = getPath();
        if (p == null || p.isEmpty()) return null;
        int idx = p.lastIndexOf('/');
        return idx >= 0 ? p.substring(idx + 1) : p;
    }

    public String getQueryParameter(String key) {
        String q = getQuery();
        if (q == null || key == null) return null;
        for (String pair : q.split("&")) {
            int eq = pair.indexOf('=');
            String k = eq >= 0 ? decode(pair.substring(0, eq)) : decode(pair);
            if (key.equals(k)) {
                return eq >= 0 ? decode(pair.substring(eq + 1)) : "";
            }
        }
        return null;
    }

    public Set<String> getQueryParameterNames() {
        Set<String> names = new LinkedHashSet<>();
        String q = getQuery();
        if (q == null || q.isEmpty()) return names;
        for (String pair : q.split("&")) {
            int eq = pair.indexOf('=');
            names.add(eq >= 0 ? decode(pair.substring(0, eq)) : decode(pair));
        }
        return names;
    }

    public Builder buildUpon() { return new Builder(this.raw); }

    @Override
    public String toString() { return raw; }

    public static class Builder {
        private String base;
        private final List<String> params = new ArrayList<>();
        Builder(String base) { this.base = base; }
        public Builder appendQueryParameter(String key, String val) {
            params.add(encode(key) + "=" + encode(val));
            return this;
        }
        public Uri build() {
            if (params.isEmpty()) return Uri.parse(base);
            String sep = base.contains("?") ? "&" : "?";
            return Uri.parse(base + sep + String.join("&", params));
        }
    }
}
