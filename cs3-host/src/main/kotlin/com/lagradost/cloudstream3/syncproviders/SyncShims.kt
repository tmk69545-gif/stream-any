package com.lagradost.cloudstream3.syncproviders

import com.lagradost.cloudstream3.SearchResponse
import com.lagradost.cloudstream3.syncproviders.providers.SimklApi
import com.lagradost.cloudstream3.utils.UiText

/**
 * Minimal headless JVM ABI shims for CloudStream APK's `syncproviders` classes so
 * multi-provider plugins like CineStream load and serve catalogs/streams cleanly on Desktop.
 * Optional account login / cloud watchlist sync is inactive (`authUser() == null`).
 */
data class AuthUser(
    val id: Int = 0,
    val name: String = "",
    val profilePicture: String? = null,
)

abstract class SyncAPI {
    open val name: String = "SyncAPI"
    open val idPrefix: String = "sync"
    open val mainUrl: String = "NONE"
    open val syncIdName: SyncIdName? = null

    data class LibraryMetadata(
        val allLibraryLists: List<LibraryList> = emptyList(),
        val supportedListSorting: Set<Any> = emptySet(),
    )

    data class LibraryList(
        val name: UiText = UiText(""),
        val items: List<SearchResponse> = emptyList(),
    )
}

class SyncRepo(val api: SyncAPI) {
    fun authUser(): AuthUser? = null

    suspend fun library(): Result<SyncAPI.LibraryMetadata> =
        Result.success(SyncAPI.LibraryMetadata(emptyList()))
}

class AccountManager {
    companion object {
        @JvmStatic
        val simklApi: SimklApi = SimklApi()
    }
}
