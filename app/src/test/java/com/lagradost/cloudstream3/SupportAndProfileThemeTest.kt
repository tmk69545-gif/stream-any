package com.lagradost.cloudstream3

import com.lagradost.cloudstream3.plugins.RepositoryManager
import com.lagradost.cloudstream3.ui.account.ProfileThemeHelper
import com.lagradost.cloudstream3.ui.account.ProfileThemeHelper.resolveProfileTheme
import com.lagradost.cloudstream3.ui.support.SUPPORT_UPI_ID
import com.lagradost.cloudstream3.ui.support.buildUpiPaymentUri
import com.lagradost.cloudstream3.utils.DataStoreHelper
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.util.zip.ZipFile
import qrcode.QRCode

class SupportAndProfileThemeTest {
    @Test
    fun upiPaymentUriContainsExpectedPayeeAndOptionalAmount() {
        assertEquals("8271390895@ybl", SUPPORT_UPI_ID)
        assertEquals(
            "upi://pay?pa=8271390895@ybl&pn=Stream%20Any&tn=Support%20Stream%20Any&cu=INR",
            buildUpiPaymentUri(),
        )
        assertEquals(
            "upi://pay?pa=8271390895@ybl&pn=Stream%20Any&tn=Support%20Stream%20Any&cu=INR&am=100",
            buildUpiPaymentUri(100),
        )
    }

    @Test
    fun upiQrMatrixEncodesWithoutError() {
        val qr = QRCode.ofRoundedSquares().build(buildUpiPaymentUri(50))
        assertTrue(qr.rawData.isNotEmpty())
        assertEquals(qr.rawData.size, qr.rawData[0].size)
    }

    @Test
    fun profileThemeResolvesExplicitThemeAndSafelyWrapsIndices() {
        assertEquals(8, DataStoreHelper.profileImages.size)
        assertEquals(8, ProfileThemeHelper.presets.size)

        val fallback = DataStoreHelper.Account(
            keyIndex = 0,
            name = "Default",
            defaultImageIndex = 2,
        )
        assertEquals("Solar Amber", fallback.resolveProfileTheme().name)

        val customOverride = DataStoreHelper.Account(
            keyIndex = 1,
            name = "Custom",
            customImage = "content://photo",
            defaultImageIndex = 0,
            profileThemeIndex = 4,
        )
        assertEquals("Royal Amethyst", customOverride.resolveProfileTheme().name)

        assertEquals(
            ProfileThemeHelper.presets.first().index,
            ProfileThemeHelper.getPreset(8).index,
        )
    }

    @Test
    fun inbuiltRepositoriesContain32UniqueEntries() {
        val repos = RepositoryManager.PREBUILT_REPOSITORIES
        assertTrue(repos.size >= 32)
        assertEquals(repos.size, repos.map { it.url }.toSet().size)
        assertTrue(repos.all { it.name.isNotBlank() && it.url.startsWith("https://") })
        assertEquals(RepositoryManager.MEGIX_REPO_URL, repos.first().url)
    }

    @Test
    fun prebuiltMegixAssetsContainValidCs3Archives() {
        val assetDir = listOf(
            File("src/main/assets/prebuilt_megix"),
            File("app/src/main/assets/prebuilt_megix"),
        ).firstOrNull { it.isDirectory }
        requireNotNull(assetDir) { "prebuilt_megix asset directory missing" }

        val manifestFile = File(assetDir, "manifest.json")
        assertTrue("manifest.json must exist", manifestFile.isFile)
        val manifestText = manifestFile.readText()
        assertTrue(manifestText.contains(RepositoryManager.MEGIX_REPO_URL))

        val cs3Files = assetDir.listFiles { _, name -> name.endsWith(".cs3") } ?: emptyArray()
        assertEquals(5, cs3Files.size)
        cs3Files.forEach { file ->
            assertTrue("${file.name} should be non-empty", file.length() > 1024L)
            ZipFile(file).use { zip ->
                assertTrue(
                    "${file.name} must contain manifest.json",
                    zip.getEntry("manifest.json") != null,
                )
            }
        }
    }

    @Test
    fun homeGuideHasFiveCompleteSteps() {
        val steps = com.lagradost.cloudstream3.ui.home.HomeGuideController.steps
        assertEquals(5, steps.size)
        assertTrue(steps.all { it.title.isNotBlank() && it.description.isNotBlank() && it.tip.isNotBlank() })
    }
}
