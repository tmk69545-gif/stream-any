package com.lagradost.cloudstream3

import com.lagradost.cloudstream4.viewmodels.GithubViewModel
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class GithubVersionControlTest {
    @Test
    fun parseSemVerExtractsVersionFromTagsAndApkNames() {
        assertEquals(Triple(5, 0, 0), GithubViewModel.parseSemVer("v5.0.0"))
        assertEquals(Triple(5, 0, 0), GithubViewModel.parseSemVer("StreamAny-5.0.0"))
        assertEquals(Triple(5, 1, 2), GithubViewModel.parseSemVer("5.1.2"))
        assertNull(GithubViewModel.parseSemVer("latest"))
    }

    @Test
    fun isNewerReleaseHandlesUpgradesMatchesAndDowngrades() {
        assertFalse(GithubViewModel.isNewerRelease("v5.0.0", "StreamAny-5.0.0", "5.0.0"))
        assertTrue(GithubViewModel.isNewerRelease("v5.0.1", "StreamAny-5.0.1", "5.0.0"))
        assertTrue(GithubViewModel.isNewerRelease("v5.1.0", "StreamAny-5.1.0", "5.0.9"))
        assertTrue(GithubViewModel.isNewerRelease("v6.0.0", "StreamAny-6.0.0", "5.9.9"))
        assertFalse(GithubViewModel.isNewerRelease("v4.9.1", "StreamAny-4.9.1", "5.0.0"))
        assertTrue(GithubViewModel.isNewerRelease("v5.0.2", "v5.0.2", "5.0.1"))
    }
}
