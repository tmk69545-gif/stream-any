package com.lagradost.cloudstream4.compose

import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.ProvidableCompositionLocal
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.chrisbanes.haze.ExperimentalHazeApi
import dev.chrisbanes.haze.HazeInput
import dev.chrisbanes.haze.HazePerformanceMode
import dev.chrisbanes.haze.HazeState
import dev.chrisbanes.haze.glass.GlassReducedMotionPolicy
import dev.chrisbanes.haze.glass.GlassStyle
import dev.chrisbanes.haze.glass.SurfaceProfile
import dev.chrisbanes.haze.glass.hazeGlass

@Immutable
data class LiquidGlassCapabilities(
    val supportsBackdropBlur: Boolean,
    val supportsRefraction: Boolean,
    val reduceMotion: Boolean,
    val reduceTransparency: Boolean,
    val increaseContrast: Boolean,
)

@Composable
expect fun rememberLiquidGlassCapabilities(): LiquidGlassCapabilities

val LocalLiquidGlassCapabilities: ProvidableCompositionLocal<LiquidGlassCapabilities> =
    compositionLocalOf {
        LiquidGlassCapabilities(
            supportsBackdropBlur = true,
            supportsRefraction = true,
            reduceMotion = false,
            reduceTransparency = false,
            increaseContrast = false,
        )
    }

/**
 * Shared [HazeState] provided by the active screen's opaque content container so
 * chrome-layer bars, pills, and floating controls refract real scrolling content.
 */
val LocalHazeState: ProvidableCompositionLocal<HazeState?> =
    compositionLocalOf { null }

/**
 * Asymmetric diagonal specular rim gradient (brightest upper-left, soft along the sides,
 * catching light again lower-right) that separates Apple Liquid Glass from flat 1px borders.
 */
fun liquidGlassRimBrush(
    isLight: Boolean,
    increaseContrast: Boolean = false,
): Brush {
    return when {
        increaseContrast && isLight -> Brush.linearGradient(
            0f to Color.Black.copy(alpha = 0.55f),
            0.5f to Color.Black.copy(alpha = 0.25f),
            1f to Color.Black.copy(alpha = 0.45f),
        )
        increaseContrast -> Brush.linearGradient(
            0f to Color.White.copy(alpha = 0.90f),
            0.5f to Color.White.copy(alpha = 0.45f),
            1f to Color.White.copy(alpha = 0.72f),
        )
        isLight -> Brush.linearGradient(
            0f to Color.White.copy(alpha = 0.92f),
            0.45f to Color.White.copy(alpha = 0.20f),
            1f to Color.White.copy(alpha = 0.58f),
        )
        else -> Brush.linearGradient(
            0f to Color.White.copy(alpha = 0.46f),
            0.45f to Color.White.copy(alpha = 0.09f),
            1f to Color.White.copy(alpha = 0.24f),
        )
    }
}

fun liquidGlassSheenBrush(isLight: Boolean): Brush {
    return if (isLight) {
        Brush.verticalGradient(
            0f to Color.White.copy(alpha = 0.36f),
            0.38f to Color.White.copy(alpha = 0.08f),
            1f to Color.Transparent,
        )
    } else {
        Brush.verticalGradient(
            0f to Color.White.copy(alpha = 0.16f),
            0.38f to Color.White.copy(alpha = 0.03f),
            1f to Color.Transparent,
        )
    }
}

/**
 * Applies Apple Liquid Glass to chrome/navigation-layer elements (tab bars, toolbars,
 * floating pills, search fields, overlays). Never apply to content-layer cards or rows.
 *
 * Uses Haze 2.0.1 [hazeGlass] with Android 13+ RuntimeShader refraction when a [HazeState]
 * backdrop is available, and falls back to a calibrated translucent frosted surface + specular
 * sheen + asymmetric rim on older devices or when reduced transparency is enabled.
 */
@OptIn(ExperimentalHazeApi::class)
fun Modifier.liquidGlass(
    backdrop: HazeState?,
    shape: RoundedCornerShape = RoundedCornerShape(50),
    clear: Boolean = false,
    tintColor: Color? = null,
    elevation: Dp = 0.dp,
    borderWidth: Dp = 1.dp,
    interactionSource: InteractionSource? = null,
): Modifier = composed {
    val capabilities = LocalLiquidGlassCapabilities.current
    val isLight = MaterialTheme.colorScheme.background.luminance() > 0.5f
    val pageColor = MaterialTheme.colorScheme.background
    val elevatedColor = MaterialTheme.colorScheme.surfaceVariant
    val rimBrush = liquidGlassRimBrush(isLight = isLight, increaseContrast = capabilities.increaseContrast)

    val baseModifier = if (elevation > 0.dp) {
        this.shadow(
            elevation = elevation,
            shape = shape,
            ambientColor = Color.Black.copy(alpha = if (isLight) 0.16f else 0.55f),
            spotColor = Color.Black.copy(alpha = if (isLight) 0.18f else 0.65f),
        )
    } else {
        this
    }

    if (capabilities.reduceTransparency) {
        val opaqueFill = tintColor ?: if (isLight) Color.White.copy(alpha = 0.96f) else elevatedColor.copy(alpha = 0.96f)
        return@composed baseModifier
            .clip(shape)
            .background(opaqueFill, shape)
            .border(borderWidth, rimBrush, shape)
    }

    if (backdrop != null && capabilities.supportsBackdropBlur) {
        val baseTint = tintColor ?: when {
            clear && isLight -> Color.White.copy(alpha = 0.08f)
            clear -> Color.Black.copy(alpha = 0.16f)
            isLight -> Color(0xFFFCFCFE).copy(alpha = 0.16f)
            else -> Color(0xFF242429).copy(alpha = 0.24f)
        }
        val perfMode = if (capabilities.supportsRefraction) {
            HazePerformanceMode.Quality
        } else {
            HazePerformanceMode.Balanced
        }

        return@composed baseModifier
            .clip(shape)
            .hazeGlass(
                input = HazeInput.Sources(backdrop),
                performanceMode = perfMode,
                interactionSource = interactionSource,
                interactionReducedMotionPolicy = if (capabilities.reduceMotion) {
                    GlassReducedMotionPolicy.Reduced
                } else {
                    GlassReducedMotionPolicy.System
                },
                style = GlassStyle {
                    backgroundColor(pageColor)
                    tint(baseTint)
                    whitePoint(if (clear) 0f else if (isLight) 0.12f else -0.14f)
                    chromaMultiplier(if (clear) 1.1f else 1.25f)
                    optics(
                        blurRadius = if (clear) 2.dp else 28.dp,
                        refractionStrength = if (capabilities.supportsRefraction) 0.95f else 0f,
                        refractionHeightFraction = if (clear) 0.45f else 0.618f,
                        refractionDisplacement = if (clear) 13.dp else 22.dp,
                        refractionFoldStrength = if (capabilities.supportsRefraction) 0.75f else 0f,
                        depth = 0.9f,
                    )
                    specularIntensity(if (isLight) 0.68f else 0.46f)
                    ambientResponse(0.32f)
                    edgeSoftness(1.dp)
                    shape(shape)
                    surfaceProfile(SurfaceProfile.Squircle)
                    chromaticAberrationStrength(if (capabilities.supportsRefraction) 0.10f else 0f)
                    pressed {
                        scale(0.96f)
                        lightingIntensity(1f)
                        whitePointDelta(0.08f)
                    }
                    focused {
                        lightingIntensity(0.85f)
                        whitePointDelta(0.05f)
                    }
                },
            )
            .border(borderWidth, rimBrush, shape)
    }

    // Fallback when no Compose Haze backdrop is present (e.g. sibling overlay or pre-Android 12)
    val fallbackFill = tintColor ?: when {
        clear && isLight -> Color(0xFFF6F9FF).copy(alpha = 0.42f)
        clear -> Color(0xFF111522).copy(alpha = 0.38f)
        isLight -> Color(0xFFFCFDFE).copy(alpha = 0.74f)
        else -> Color(0xFF161B28).copy(alpha = 0.56f)
    }
    val sheenBrush = liquidGlassSheenBrush(isLight = isLight)

    baseModifier
        .clip(shape)
        .background(fallbackFill, shape)
        .background(sheenBrush, shape)
        .border(borderWidth, rimBrush, shape)
}

/**
 * Pure Liquid frosted glass card surface for content panels, profile hero cards,
 * support banners, and grouped settings containers.
 */
fun Modifier.liquidGlassSurface(
    shape: Shape = RoundedCornerShape(22.dp),
    tintColor: Color? = null,
    elevation: Dp = 0.dp,
    borderWidth: Dp = 0.75.dp,
): Modifier = composed {
    val capabilities = LocalLiquidGlassCapabilities.current
    val isLight = MaterialTheme.colorScheme.background.luminance() > 0.5f
    val rimBrush = liquidGlassRimBrush(isLight = isLight, increaseContrast = capabilities.increaseContrast)
    val fill = when {
        capabilities.reduceTransparency ->
            tintColor?.copy(alpha = 0.96f)
                ?: if (isLight) Color.White.copy(alpha = 0.97f)
                else MaterialTheme.colorScheme.surface.copy(alpha = 0.96f)
        tintColor != null -> tintColor
        isLight -> Color.White.copy(alpha = 0.72f)
        else -> Color.White.copy(alpha = 0.075f)
    }
    val sheenBrush = liquidGlassSheenBrush(isLight = isLight)

    this
        .let { m ->
            if (elevation > 0.dp) {
                m.shadow(
                    elevation = elevation,
                    shape = shape,
                    ambientColor = Color.Black.copy(alpha = if (isLight) 0.12f else 0.45f),
                    spotColor = Color.Black.copy(alpha = if (isLight) 0.14f else 0.55f),
                )
            } else m
        }
        .clip(shape)
        .background(fill, shape)
        .background(sheenBrush, shape)
        .border(borderWidth, rimBrush, shape)
}

/**
 * Deep multi-orb atmospheric canvas behind Pure Liquid Glass screens so translucent glass
 * surfaces, bars, and Haze shaders visibly refract luminous gradients.
 */
fun Modifier.liquidAtmosphericCanvas(
    accentColor: Color? = null,
    secondaryColor: Color? = null,
): Modifier = composed {
    val base = MaterialTheme.colorScheme.background
    val isLight = base.luminance() > 0.5f
    val primary = accentColor ?: MaterialTheme.colorScheme.primary
    val secondary = secondaryColor ?: Color(0xFF38BDF8)

    this.drawWithCache {
        val canvasBase = if (isLight) Color(0xFFEEF3FC) else base
        val topOrb = Brush.radialGradient(
            colors = listOf(
                primary.copy(alpha = if (isLight) 0.16f else 0.24f),
                Color.Transparent,
            ),
            center = Offset(size.width * 0.18f, size.height * 0.10f),
            radius = size.maxDimension * 0.65f,
        )
        val rightOrb = Brush.radialGradient(
            colors = listOf(
                secondary.copy(alpha = if (isLight) 0.14f else 0.18f),
                Color.Transparent,
            ),
            center = Offset(size.width * 0.86f, size.height * 0.42f),
            radius = size.maxDimension * 0.58f,
        )
        val bottomOrb = Brush.radialGradient(
            colors = listOf(
                primary.copy(alpha = if (isLight) 0.10f else 0.16f),
                Color.Transparent,
            ),
            center = Offset(size.width * 0.42f, size.height * 0.90f),
            radius = size.maxDimension * 0.62f,
        )
        onDrawBehind {
            drawRect(canvasBase)
            drawRect(topOrb)
            drawRect(rightOrb)
            drawRect(bottomOrb)
        }
    }
}

@Composable
fun liquidDialogContainerColor(): Color {
    val capabilities = LocalLiquidGlassCapabilities.current
    val isLight = MaterialTheme.colorScheme.background.luminance() > 0.5f
    return when {
        capabilities.reduceTransparency && isLight -> Color(0xFFFDFEFF)
        capabilities.reduceTransparency -> Color(0xFF171A24)
        isLight -> Color(0xFFF8FAFF).copy(alpha = 0.90f)
        else -> Color(0xFF141824).copy(alpha = 0.86f)
    }
}

/**
 * Tactile press state required by Apple HIG for custom glass controls.
 */
fun Modifier.liquidGlassPress(
    interactionSource: MutableInteractionSource,
    enabled: Boolean = true,
    pressedScale: Float = 0.96f,
): Modifier = composed {
    val capabilities = LocalLiquidGlassCapabilities.current
    val isPressed by interactionSource.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (enabled && isPressed) pressedScale else 1f,
        animationSpec = if (capabilities.reduceMotion) {
            snap()
        } else {
            tween(durationMillis = 120, easing = FastOutSlowInEasing)
        },
        label = "liquidGlassPressScale",
    )
    graphicsLayer {
        scaleX = scale
        scaleY = scale
    }
}

/**
 * Hairline separator following Apple HIG: 0.5dp at ~12% opacity instead of heavy 1dp borders.
 */
@Composable
fun liquidGlassHairlineColor(): Color {
    val isLight = MaterialTheme.colorScheme.background.luminance() > 0.5f
    return if (isLight) {
        Color(0xFF3C3C43).copy(alpha = 0.13f)
    } else {
        Color.White.copy(alpha = 0.11f)
    }
}

/**
 * Soft scroll-edge dissolve placed directly under floating chrome bars so scrolling content
 * visibly feathers beneath the Liquid Glass rather than stopping abruptly.
 */
@Composable
fun LiquidGlassScrollEdgeFade(
    isTop: Boolean,
    modifier: Modifier = Modifier,
    height: Dp = 24.dp,
    edgeColor: Color = MaterialTheme.colorScheme.background,
) {
    val colors = if (isTop) {
        listOf(edgeColor.copy(alpha = 0.88f), edgeColor.copy(alpha = 0.42f), Color.Transparent)
    } else {
        listOf(Color.Transparent, edgeColor.copy(alpha = 0.42f), edgeColor.copy(alpha = 0.88f))
    }
    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(height)
            .background(Brush.verticalGradient(colors))
    )
}
