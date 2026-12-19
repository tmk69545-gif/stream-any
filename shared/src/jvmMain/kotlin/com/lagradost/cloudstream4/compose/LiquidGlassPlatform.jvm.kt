package com.lagradost.cloudstream4.compose

import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember

@Composable
actual fun rememberLiquidGlassCapabilities(): LiquidGlassCapabilities {
    return remember {
        LiquidGlassCapabilities(
            supportsBackdropBlur = true,
            supportsRefraction = true,
            reduceMotion = false,
            reduceTransparency = false,
            increaseContrast = false,
        )
    }
}
