package com.lagradost.cloudstream3.plugins

import android.content.Context
import android.content.res.Resources

/**
 * Desktop JVM shim matching CloudStream Android's `com.lagradost.cloudstream3.plugins.Plugin` ABI.
 * Allows pure-HTTP/HTML/JSON/Rhino `.cs3` plugins translated by dex2jar to load natively on JVM.
 */
abstract class Plugin : BasePlugin() {
    @Throws(Throwable::class)
    open fun load(context: Context) {
        load()
    }

    var resources: Resources? = null
    var openSettings: ((context: Context) -> Unit)? = null
}
