package com.lagradost.cloudstream3

import android.app.Activity
import com.lagradost.cloudstream3.utils.Event

/**
 * Headless JVM ABI shims matching CloudStream APK's `CommonActivity` and `MainActivity`.
 * Returns `null` for Android `Activity` and provides a safe no-op `reloadHomeEvent` so plugins
 * like CineStream, AnimeCloud, and AllMovieLandProvider load without `NoClassDefFoundError`.
 */
object CommonActivity {
    @JvmStatic
    val activity: Activity? = null
}

open class MainActivity {
    companion object {
        @JvmStatic
        val reloadHomeEvent: Event<Boolean> = Event()
    }
}
