package com.lagradost.cloudstream4.compose

import android.app.ActivityManager
import android.content.Context
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext

@Composable
actual fun rememberLiquidGlassCapabilities(): LiquidGlassCapabilities {
    val context = LocalContext.current
    return remember(context) {
        val powerManager = context.getSystemService(Context.POWER_SERVICE) as? PowerManager
        val activityManager = context.getSystemService(Context.ACTIVITY_SERVICE) as? ActivityManager

        val isPowerSave = powerManager?.isPowerSaveMode == true
        val isLowRam = activityManager?.isLowRamDevice == true
        val animatorScale = runCatching {
            Settings.Global.getFloat(
                context.contentResolver,
                Settings.Global.ANIMATOR_DURATION_SCALE,
                1f,
            )
        }.getOrDefault(1f)
        val highTextContrast = runCatching {
            Settings.Secure.getInt(
                context.contentResolver,
                "high_text_contrast_enabled",
                0,
            ) == 1
        }.getOrDefault(false)

        val reduceMotion = animatorScale == 0f
        val reduceTransparency = isPowerSave || isLowRam

        LiquidGlassCapabilities(
            supportsBackdropBlur = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && !reduceTransparency,
            supportsRefraction = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && !reduceTransparency,
            reduceMotion = reduceMotion,
            reduceTransparency = reduceTransparency,
            increaseContrast = highTextContrast,
        )
    }
}
