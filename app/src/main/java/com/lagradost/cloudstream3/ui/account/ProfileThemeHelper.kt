package com.lagradost.cloudstream3.ui.account

import android.content.Context
import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import com.lagradost.cloudstream3.utils.DataStoreHelper
import com.lagradost.cloudstream4.AppSettings
import kotlin.math.abs

@Immutable
data class ProfileThemePreset(
    val index: Int,
    val name: String,
    val primaryColor: Color,
    val secondaryColor: Color,
    val appPrimaryColorKey: String,
)

object ProfileThemeHelper {
    val presets: List<ProfileThemePreset> = listOf(
        ProfileThemePreset(
            index = 0,
            name = "Midnight Sapphire",
            primaryColor = Color(0xFF0091FF),
            secondaryColor = Color(0xFF64D2FF),
            appPrimaryColorKey = "Normal",
        ),
        ProfileThemePreset(
            index = 1,
            name = "Ocean Glass",
            primaryColor = Color(0xFF00B4D8),
            secondaryColor = Color(0xFF90E0EF),
            appPrimaryColorKey = "Blue",
        ),
        ProfileThemePreset(
            index = 2,
            name = "Solar Amber",
            primaryColor = Color(0xFFFF9F0A),
            secondaryColor = Color(0xFFFFD60A),
            appPrimaryColorKey = "Orange",
        ),
        ProfileThemePreset(
            index = 3,
            name = "Sakura Prism",
            primaryColor = Color(0xFFFF375F),
            secondaryColor = Color(0xFFFF85A1),
            appPrimaryColorKey = "Pink",
        ),
        ProfileThemePreset(
            index = 4,
            name = "Royal Amethyst",
            primaryColor = Color(0xFFBF5AF2),
            secondaryColor = Color(0xFFDDD6FE),
            appPrimaryColorKey = "Purple",
        ),
        ProfileThemePreset(
            index = 5,
            name = "Crimson Ember",
            primaryColor = Color(0xFFFF453A),
            secondaryColor = Color(0xFFFF948A),
            appPrimaryColorKey = "Red",
        ),
        ProfileThemePreset(
            index = 6,
            name = "Glacier Teal",
            primaryColor = Color(0xFF30D158),
            secondaryColor = Color(0xFF67E8F9),
            appPrimaryColorKey = "Green",
        ),
        ProfileThemePreset(
            index = 7,
            name = "Obsidian Cyan",
            primaryColor = Color(0xFF38BDF8),
            secondaryColor = Color(0xFFC084FC),
            appPrimaryColorKey = "CoolBlue",
        ),
    )

    fun getPreset(index: Int): ProfileThemePreset {
        val safeIndex = abs(index) % presets.size
        return presets[safeIndex]
    }

    fun DataStoreHelper.Account.resolveProfileTheme(): ProfileThemePreset {
        return getPreset(profileThemeIndex ?: defaultImageIndex)
    }

    fun applyProfileThemeToApp(context: Context, preset: ProfileThemePreset) {
        AppSettings(context).ui.primaryColor.set(preset.appPrimaryColorKey)
    }
}
