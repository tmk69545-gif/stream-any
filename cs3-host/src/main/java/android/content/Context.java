package android.content;

import android.content.res.Resources;
import java.io.File;
import java.util.*;
import java.util.concurrent.ConcurrentHashMap;

public class Context {
    public static final int MODE_PRIVATE = 0;

    private final File filesDir;
    private final File cacheDir;
    private final Resources resources = new Resources();
    private final Map<String, SharedPreferences> prefs = new ConcurrentHashMap<>();

    public Context(File dataRoot) {
        this.filesDir = new File(dataRoot, "files");
        this.cacheDir = new File(dataRoot, "cache");
        this.filesDir.mkdirs();
        this.cacheDir.mkdirs();
    }

    public Context getApplicationContext() { return this; }
    public File getFilesDir() { return filesDir; }
    public File getCacheDir() { return cacheDir; }
    public File getExternalFilesDir(String type) { return type == null ? filesDir : new File(filesDir, type); }
    public String getPackageName() { return "com.streamany.desktop"; }
    public Resources getResources() { return resources; }
    public ClassLoader getClassLoader() { return getClass().getClassLoader(); }
    public Object getSystemService(String name) { return null; }

    public SharedPreferences getSharedPreferences(String name, int mode) {
        return prefs.computeIfAbsent(name == null ? "default" : name, k -> new InMemoryPrefs());
    }

    private static final class InMemoryPrefs implements SharedPreferences {
        private final Map<String, Object> store = new ConcurrentHashMap<>();

        @Override public Map<String, ?> getAll() { return new HashMap<>(store); }
        @Override public String getString(String key, String def) { Object v = store.get(key); return v instanceof String ? (String) v : def; }
        @SuppressWarnings("unchecked")
        @Override public Set<String> getStringSet(String key, Set<String> def) { Object v = store.get(key); return v instanceof Set ? (Set<String>) v : def; }
        @Override public int getInt(String key, int def) { Object v = store.get(key); return v instanceof Number ? ((Number) v).intValue() : def; }
        @Override public long getLong(String key, long def) { Object v = store.get(key); return v instanceof Number ? ((Number) v).longValue() : def; }
        @Override public float getFloat(String key, float def) { Object v = store.get(key); return v instanceof Number ? ((Number) v).floatValue() : def; }
        @Override public boolean getBoolean(String key, boolean def) { Object v = store.get(key); return v instanceof Boolean ? (Boolean) v : def; }
        @Override public boolean contains(String key) { return store.containsKey(key); }

        @Override public Editor edit() {
            return new Editor() {
                private final Map<String, Object> pending = new HashMap<>();
                private final Set<String> removals = new HashSet<>();
                private boolean clearAll = false;

                @Override public Editor putString(String k, String v) { pending.put(k, v); return this; }
                @Override public Editor putStringSet(String k, Set<String> v) { pending.put(k, new HashSet<>(v)); return this; }
                @Override public Editor putInt(String k, int v) { pending.put(k, v); return this; }
                @Override public Editor putLong(String k, long v) { pending.put(k, v); return this; }
                @Override public Editor putFloat(String k, float v) { pending.put(k, v); return this; }
                @Override public Editor putBoolean(String k, boolean v) { pending.put(k, v); return this; }
                @Override public Editor remove(String k) { removals.add(k); pending.remove(k); return this; }
                @Override public Editor clear() { clearAll = true; pending.clear(); removals.clear(); return this; }
                @Override public boolean commit() {
                    if (clearAll) store.clear();
                    for (String r : removals) store.remove(r);
                    for (Map.Entry<String, Object> e : pending.entrySet()) {
                        if (e.getValue() == null) store.remove(e.getKey());
                        else store.put(e.getKey(), e.getValue());
                    }
                    return true;
                }
                @Override public void apply() { commit(); }
            };
        }
    }
}
