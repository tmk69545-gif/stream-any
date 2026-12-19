package com.lagradost.cloudstream4.compose

import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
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
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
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
 * Colorless pure optical glass rim gradient matching crystal-clear thick Liquid Glass:
 * razor-bright pure white specular highlight upper-left and lower-right with ultra-clean sides.
 */
fun liquidGlassRimBrush(
    isLight: Boolean,
    increaseContrast: Boolean = false,
): Brush {
    return when {
        increaseContrast && isLight -> Brush.linearGradient(
            0f to Color.Black.copy(alpha = 0.65f),
            0.5f to Color.Black.copy(alpha = 0.30f),
            1f to Color.Black.copy(alpha = 0.55f),
        )
        increaseContrast -> Brush.linearGradient(
            0f to Color.White.copy(alpha = 0.98f),
            0.5f to Color.White.copy(alpha = 0.60f),
            1f to Color.White.copy(alpha = 0.90f),
        )
        isLight -> Brush.linearGradient(
            0f to Color.White.copy(alpha = 0.98f),
            0.28f to Color.White.copy(alpha = 0.72f),
            0.52f to Color.White.copy(alpha = 0.24f),
            0.78f to Color.White.copy(alpha = 0.68f),
            1f to Color.White.copy(alpha = 0.95f),
        )
        else -> Brush.linearGradient(
            0f to Color.White.copy(alpha = 0.92f),
            0.24f to Color.White.copy(alpha = 0.52f),
            0.50f to Color.White.copy(alpha = 0.14f),
            0.78f to Color.White.copy(alpha = 0.44f),
            1f to Color.White.copy(alpha = 0.84f),
        )
    }
}

/**
 * Pure colorless dome sheen: broad bright translucent white reflection across the top curve,
 * crystal-clear hollow center, and crisp white upward light bounce along the bottom lip.
 */
fun liquidGlassSheenBrush(isLight: Boolean): Brush {
    return if (isLight) {
        Brush.verticalGradient(
            0f to Color.White.copy(alpha = 0.68f),
            0.24f to Color.White.copy(alpha = 0.22f),
            0.52f to Color.Transparent,
            0.86f to Color.White.copy(alpha = 0.08f),
            1f to Color.White.copy(alpha = 0.44f),
        )
    } else {
        Brush.verticalGradient(
            0f to Color.White.copy(alpha = 0.42f),
            0.22f to Color.White.copy(alpha = 0.10f),
            0.52f to Color.Transparent,
            0.86f to Color.Black.copy(alpha = 0.14f),
            1f to Color.White.copy(alpha = 0.30f),
        )
    }
}

/**
 * Signature thick-glass double-rim overlay matching crystal-clear optical lens pills and orbs:
 * soft broad upper dome gloss, dark translucent inner total-internal-reflection band, and a
 * crisp white specular reflection line along the top and bottom curves.
 */
private fun Modifier.waterMeniscusOverlay(isLight: Boolean): Modifier = this.drawWithCache {
    val topDome = Brush.verticalGradient(
        colors = listOf(
            Color.White.copy(alpha = if (isLight) 0.56f else 0.34f),
            Color.White.copy(alpha = if (isLight) 0.14f else 0.07f),
            Color.Transparent,
        ),
        startY = 0f,
        endY = (size.height * 0.40f).coerceAtLeast(1f),
    )
    val bottomLip = Brush.verticalGradient(
        colors = listOf(
            Color.Transparent,
            Color.Black.copy(alpha = if (isLight) 0.18f else 0.34f),
            Color.White.copy(alpha = if (isLight) 0.45f else 0.28f),
        ),
        startY = (size.height * 0.72f).coerceAtLeast(0f),
        endY = size.height.coerceAtLeast(1f),
    )
    val specularStrip = Brush.horizontalGradient(
        colors = listOf(
            Color.Transparent,
            Color.White.copy(alpha = if (isLight) 0.92f else 0.66f),
            Color.White.copy(alpha = if (isLight) 0.96f else 0.74f),
            Color.Transparent,
        ),
        startX = size.width * 0.08f,
        endX = size.width * 0.92f,
    )
    val stripHeight = (1.2f * density).coerceAtLeast(1.2f)
    onDrawWithContent {
        drawContent()
        drawRect(brush = topDome, size = Size(size.width, size.height * 0.40f))
        drawRect(
            brush = bottomLip,
            topLeft = Offset(0f, size.height * 0.72f),
            size = Size(size.width, size.height * 0.28f),
        )
        drawRoundRect(
            brush = specularStrip,
            topLeft = Offset(size.width * 0.10f, density),
            size = Size(size.width * 0.80f, stripHeight),
            cornerRadius = CornerRadius(stripHeight, stripHeight),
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
            clear && isLight -> Color.White.copy(alpha = 0.03f)
            clear -> Color.Black.copy(alpha = 0.06f)
            isLight -> Color.White.copy(alpha = 0.08f)
            else -> Color.Black.copy(alpha = 0.14f)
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
                    whitePoint(if (clear) 0.02f else if (isLight) 0.10f else -0.04f)
                    chromaMultiplier(if (clear) 1.15f else 1.24f)
                    optics(
                        blurRadius = if (clear) 0.dp else 18.dp,
                        refractionStrength = if (capabilities.supportsRefraction) 1.0f else 0f,
                        refractionHeightFraction = if (clear) 0.72f else 0.78f,
                        refractionDisplacement = if (clear) 26.dp else 30.dp,
                        refractionFoldStrength = if (capabilities.supportsRefraction) 1.0f else 0f,
                        depth = 1.0f,
                    )
                    specularIntensity(1.0f)
                    ambientResponse(0.55f)
                    edgeSoftness(0.5.dp)
                    shape(shape)
                    surfaceProfile(SurfaceProfile.Squircle)
                    chromaticAberrationStrength(if (capabilities.supportsRefraction) 0.14f else 0f)
                    pressed {
                        scale(0.945f)
                        lightingIntensity(1f)
                        whitePointDelta(0.14f)
                    }
                    focused {
                        lightingIntensity(0.95f)
                        whitePointDelta(0.08f)
                    }
                },
            )
            .let { m -> if (borderWidth > 0.dp) m.waterMeniscusOverlay(isLight = isLight) else m }
            .border(borderWidth, rimBrush, shape)
    }

    // Fallback when no Compose Haze backdrop is present (e.g. sibling overlay or pre-Android 12)
    val fallbackFill = tintColor ?: when {
        clear && isLight -> Color.White.copy(alpha = 0.24f)
        clear -> Color.Black.copy(alpha = 0.28f)
        isLight -> Color.White.copy(alpha = 0.72f)
        else -> MaterialTheme.colorScheme.surface.copy(alpha = 0.86f)
    }
    val sheenBrush = liquidGlassSheenBrush(isLight = isLight)

    baseModifier
        .clip(shape)
        .background(fallbackFill, shape)
        .let { m ->
            if (borderWidth > 0.dp) {
                m.background(sheenBrush, shape).waterMeniscusOverlay(isLight = isLight)
            } else {
                m
            }
        }
        .border(borderWidth, rimBrush, shape)
}

/**
 * Subtle colorless glass rim gradient for content-layer cards and grouped settings containers.
 * Keeps dark/AMOLED surfaces clean without bright white stripes across every row.
 */
private fun liquidGlassCardRimBrush(
    isLight: Boolean,
    isPureBlack: Boolean,
    increaseContrast: Boolean = false,
): Brush {
    return when {
        increaseContrast && isLight -> Brush.linearGradient(
            0f to Color.Black.copy(alpha = 0.55f),
            1f to Color.Black.copy(alpha = 0.40f),
        )
        increaseContrast -> Brush.linearGradient(
            0f to Color.White.copy(alpha = 0.72f),
            1f to Color.White.copy(alpha = 0.52f),
        )
        isLight -> Brush.linearGradient(
            0f to Color.Black.copy(alpha = 0.08f),
            0.5f to Color.Black.copy(alpha = 0.05f),
            1f to Color.Black.copy(alpha = 0.09f),
        )
        isPureBlack -> Brush.linearGradient(
            0f to Color.White.copy(alpha = 0.16f),
            0.5f to Color.White.copy(alpha = 0.07f),
            1f to Color.White.copy(alpha = 0.12f),
        )
        else -> Brush.linearGradient(
            0f to Color.White.copy(alpha = 0.22f),
            0.5f to Color.White.copy(alpha = 0.08f),
            1f to Color.White.copy(alpha = 0.15f),
        )
    }
}

/**
 * Gentle top sheen for content-layer glass cards so AMOLED stays pure black and
 * pure dark stays rich neutral dark instead of washing out under heavy white bands.
 */
private fun liquidGlassCardSheenBrush(isLight: Boolean, isPureBlack: Boolean): Brush {
    return when {
        isLight -> Brush.verticalGradient(
            0f to Color.White.copy(alpha = 0.28f),
            0.4f to Color.Transparent,
            1f to Color.Black.copy(alpha = 0.02f),
        )
        isPureBlack -> Brush.verticalGradient(
            0f to Color.White.copy(alpha = 0.035f),
            0.35f to Color.Transparent,
            1f to Color.White.copy(alpha = 0.015f),
        )
        else -> Brush.verticalGradient(
            0f to Color.White.copy(alpha = 0.065f),
            0.35f to Color.Transparent,
            1f to Color.White.copy(alpha = 0.025f),
        )
    }
}

/**
 * Theme-faithful frosted glass card surface for content panels, profile hero cards,
 * support banners, and grouped settings containers.
 */
fun Modifier.liquidGlassSurface(
    shape: Shape = RoundedCornerShape(22.dp),
    tintColor: Color? = null,
    elevation: Dp = 0.dp,
    borderWidth: Dp = 0.75.dp,
    showSheen: Boolean = true,
): Modifier = composed {
    val capabilities = LocalLiquidGlassCapabilities.current
    val pageColor = MaterialTheme.colorScheme.background
    val surfaceColor = MaterialTheme.colorScheme.surfaceContainer
    val isLight = pageColor.luminance() > 0.5f
    val isPureBlack = !isLight && pageColor.luminance() < 0.002f
    val rimBrush = liquidGlassCardRimBrush(
        isLight = isLight,
        isPureBlack = isPureBlack,
        increaseContrast = capabilities.increaseContrast,
    )
    val fill = when {
        capabilities.reduceTransparency ->
            tintColor?.copy(alpha = 0.96f)
                ?: if (isLight) Color.White.copy(alpha = 0.98f)
                else surfaceColor.copy(alpha = 0.98f)
        tintColor != null -> tintColor
        isLight -> Color.White.copy(alpha = 0.88f)
        isPureBlack -> surfaceColor.copy(alpha = 0.96f)
        else -> surfaceColor.copy(alpha = 0.92f)
    }
    val sheenBrush = liquidGlassCardSheenBrush(isLight = isLight, isPureBlack = isPureBlack)

    this
        .let { m ->
            if (elevation > 0.dp && !isPureBlack) {
                m.shadow(
                    elevation = elevation,
                    shape = shape,
                    ambientColor = Color.Black.copy(alpha = if (isLight) 0.12f else 0.45f),
                    spotColor = Color.Black.copy(alpha = if (isLight) 0.15f else 0.55f),
                )
            } else m
        }
        .clip(shape)
        .background(fill, shape)
        .let { m ->
            if (showSheen) m.background(sheenBrush, shape) else m
        }
        .border(borderWidth, rimBrush, shape)
}

/**
 * Theme-faithful screen background canvas so Pure Dark, AMOLED (#000000), Light, Dracula,
 * Lavender, Silent Blue, and Material You render their exact background without any forced blue wash.
 */
fun Modifier.liquidAtmosphericCanvas(
    accentColor: Color? = null,
    secondaryColor: Color? = null,
): Modifier = composed {
    val base = MaterialTheme.colorScheme.background
    this.drawWithCache {
        onDrawBehind {
            drawRect(base)
        }
    }
}

@Composable
fun liquidDialogContainerColor(): Color {
    val capabilities = LocalLiquidGlassCapabilities.current
    val pageColor = MaterialTheme.colorScheme.background
    val surfaceColor = MaterialTheme.colorScheme.surface
    val isLight = pageColor.luminance() > 0.5f
    val isPureBlack = !isLight && pageColor.luminance() < 0.002f
    return when {
        capabilities.reduceTransparency && isLight -> Color.White
        capabilities.reduceTransparency -> surfaceColor
        isLight -> Color(0xFFF6F6F6).copy(alpha = 0.94f)
        isPureBlack -> surfaceColor.copy(alpha = 0.94f)
        else -> surfaceColor.copy(alpha = 0.92f)
    }
}

/**
 * Fluid water-droplet spring press state for glass controls.
 */
fun Modifier.liquidGlassPress(
    interactionSource: MutableInteractionSource,
    enabled: Boolean = true,
    pressedScale: Float = 0.945f,
): Modifier = composed {
    val capabilities = LocalLiquidGlassCapabilities.current
    val isPressed by interactionSource.collectIsPressedAsState()
    val scale by animateFloatAsState(
        targetValue = if (enabled && isPressed) pressedScale else 1f,
        animationSpec = if (capabilities.reduceMotion) {
            snap()
        } else if (isPressed) {
            tween(durationMillis = 85, easing = FastOutSlowInEasing)
        } else {
            spring(dampingRatio = 0.52f, stiffness = 420f)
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
