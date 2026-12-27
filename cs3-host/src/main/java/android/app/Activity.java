package android.app;

import android.content.Context;

/** Minimal headless desktop stub so plugins referencing `CommonActivity.activity` verify cleanly. */
public class Activity extends Context {
    public Activity() {
        super(new java.io.File("."));
    }
}
