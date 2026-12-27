package com.lagradost.cloudstream3.utils

import android.content.Context

/** Headless JVM ABI shim for CloudStream APK's `Event<T>`. */
class Event<T> {
    operator fun invoke(value: T) {
        // No UI listeners on headless JVM host.
    }
}

/** Headless JVM ABI shim for CloudStream APK's `UiText`. */
open class UiText(private val fallback: String = "") {
    open fun asString(context: Context): String = fallback
}
