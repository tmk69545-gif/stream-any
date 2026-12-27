package com.lagradost.cloudstream3.syncproviders.providers

import com.lagradost.cloudstream3.syncproviders.SyncAPI
import com.lagradost.cloudstream3.syncproviders.SyncIdName

/** Headless JVM ABI shim for CloudStream APK's `SimklApi` (no logged-in account on Desktop). */
class SimklApi(index: Int = 0) : SyncAPI() {
    override val name: String = "Simkl"
    override val idPrefix: String = "simkl"
    override val mainUrl: String = "https://simkl.com"
    override val syncIdName: SyncIdName = SyncIdName.Simkl
}
