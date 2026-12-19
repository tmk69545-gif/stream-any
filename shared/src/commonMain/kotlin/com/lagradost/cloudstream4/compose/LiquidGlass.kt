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
 * Asymmetric pure-water diagonal specular rim gradient (razor-bright specular white upper-left,
 * shimmering crystal cyan along the meniscus, near-invisible hollow sides, and a refracted
 * aqua caustic bounce lower-right).
 */
fun liquidGlassRimBrush(
    isLight: Boolean,
    increaseContrast: Boolean = false,
): Brush {
    return when {
        increaseContrast && isLight -> Brush.linearGradient(
            0f to Color.Black.copy(alpha = 0.62f),
            0.5f to Color.Black.copy(alpha = 0.28f),
            1f to Color.Black.copy(alpha = 0.50f),
        )
        increaseContrast -> Brush.linearGradient(
            0f to Color.White.copy(alpha = 0.96f),
            0.5f to Color(0xFFB3F0FF).copy(alpha = 0.58f),
            1f to Color.White.copy(alpha = 0.84f),
        )
        isLight -> Brush.linearGradient(
            0f to Color.White.copy(alpha = 0.98f),
            0.22f to Color(0xFFD2F5FF).copy(alpha = 0.80f),
            0.48f to Color.White.copy(alpha = 0.22f),
            0.78f to Color(0xFF7CE8FF).copy(alpha = 0.44f),
            1f to Color.White.copy(alpha = 0.78f),
        )
        else -> Brush.linearGradient(
            0f to Color.White.copy(alpha = 0.78f),
            0.22f to Color(0xFFA8ECFF).copy(alpha = 0.46f),
            0.50f to Color.White.copy(alpha = 0.08f),
            0.78f to Color(0xFF67E8F9).copy(alpha = 0.28f),
            1f to Color(0xFFE0F9FF).copy(alpha = 0.54f),
        )
    }
}

/**
 * Pure water meniscus sheen: bright specular top curve, crystal-clear translucent center,
 * and a soft luminous aqua caustic bounce rising along the lower edge.
 */
fun liquidGlassSheenBrush(isLight: Boolean): Brush {
    return if (isLight) {
        Brush.verticalGradient(
            0f to Color.White.copy(alpha = 0.62f),
            0.16f to Color(0xFFE2F7FF).copy(alpha = 0.28f),
            0.48f to Color.Transparent,
            0.84f to Color(0xFF7DD3FC).copy(alpha = 0.12f),
            1f to Color.White.copy(alpha = 0.34f),
        )
    } else {
        Brush.verticalGradient(
            0f to Color.White.copy(alpha = 0.32f),
            0.16f to Color(0xFFA8ECFF).copy(alpha = 0.12f),
            0.48f to Color.Transparent,
            0.82f to Color(0xFF38BDF8).copy(alpha = 0.09f),
            1f to Color(0xFF7DD3FC).copy(alpha = 0.22f),
        )
    }
}

/**
 * Draws crisp pure-water optical surface highlights: a thin specular meniscus band across
 * the upper crest and a soft refracted aqua caustic pool along the bottom rim.
 */
private fun Modifier.waterMeniscusOverlay(isLight: Boolean): Modifier = this.drawWithCache {
    val topGlint = Brush.verticalGradient(
        colors = listOf(
            Color.White.copy(alpha = if (isLight) 0.52f else 0.28f),
            Color(0xFFB8F0FF).copy(alpha = if (isLight) 0.16f else 0.08f),
            Color.Transparent,
        ),
        startY = 0f,
        endY = (size.height * 0.34f).coerceAtLeast(1f),
    )
    val bottomCaustic = Brush.radialGradient(
        colors = listOf(
            Color(0xFF67E8F9).copy(alpha = if (isLight) 0.22f else 0.18f),
            Color.Transparent,
        ),
        center = Offset(size.width * 0.5f, size.height * 1.06f),
        radius = (size.width * 0.62f).coerceAtLeast(1f),
    )
    val specularStrip = Brush.horizontalGradient(
        colors = listOf(
            Color.Transparent,
            Color.White.copy(alpha = if (isLight) 0.85f else 0.50f),
            Color(0xFFCFF7FF).copy(alpha = if (isLight) 0.65f else 0.36f),
            Color.Transparent,
        ),
        startX = size.width * 0.10f,
        endX = size.width * 0.90f,
    )
    val stripHeight = (1.5f * density).coerceAtLeast(1.5f)
    onDrawWithContent {
        drawContent()
        drawRect(brush = topGlint, size = Size(size.width, size.height * 0.34f))
        drawRect(brush = bottomCaustic)
        drawRoundRect(
            brush = specularStrip,
            topLeft = Offset(size.width * 0.12f, (1f * density)),
            size = Size(size.width * 0.76f, stripHeight),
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
            clear && isLight -> Color(0xFFE8F8FF).copy(alpha = 0.06f)
            clear -> Color(0xFF0A2438).copy(alpha = 0.12f)
            isLight -> Color(0xFFEBF9FF).copy(alpha = 0.14f)
            else -> Color(0xFF0C2236).copy(alpha = 0.18f)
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
                    whitePoint(if (clear) 0.04f else if (isLight) 0.16f else -0.02f)
                    chromaMultiplier(if (clear) 1.32f else 1.48f)
                    optics(
                        blurRadius = if (clear) 1.5.dp else 22.dp,
                        refractionStrength = if (capabilities.supportsRefraction) 1.0f else 0f,
                        refractionHeightFraction = if (clear) 0.60f else 0.72f,
                        refractionDisplacement = if (clear) 18.dp else 28.dp,
                        refractionFoldStrength = if (capabilities.supportsRefraction) 0.95f else 0f,
                        depth = 1.0f,
                    )
                    specularIntensity(if (isLight) 0.92f else 0.78f)
                    ambientResponse(0.55f)
                    edgeSoftness(0.75.dp)
                    shape(shape)
                    surfaceProfile(SurfaceProfile.Squircle)
                    chromaticAberrationStrength(if (capabilities.supportsRefraction) 0.18f else 0f)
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
            .waterMeniscusOverlay(isLight = isLight)
            .border(borderWidth, rimBrush, shape)
    }

    // Fallback when no Compose Haze backdrop is present (e.g. sibling overlay or pre-Android 12)
    val fallbackFill = tintColor ?: when {
        clear && isLight -> Color(0xFFEAF7FF).copy(alpha = 0.34f)
        clear -> Color(0xFF0A1D2F).copy(alpha = 0.32f)
        isLight -> Color(0xFFEEF9FF).copy(alpha = 0.62f)
        else -> Color(0xFF0D2033).copy(alpha = 0.44f)
    }
    val sheenBrush = liquidGlassSheenBrush(isLight = isLight)

    baseModifier
        .clip(shape)
        .background(fallbackFill, shape)
        .background(sheenBrush, shape)
        .waterMeniscusOverlay(isLight = isLight)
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
        isLight -> Color(0xFFEAF7FF).copy(alpha = 0.60f)
        else -> Color(0xFF0E2538).copy(alpha = 0.30f)
    }
    val sheenBrush = liquidGlassSheenBrush(isLight = isLight)

    this
        .let { m ->
            if (elevation > 0.dp) {
                m.shadow(
                    elevation = elevation,
                    shape = shape,
                    ambientColor = Color(0xFF0091FF).copy(alpha = if (isLight) 0.14f else 0.24f),
                    spotColor = Color.Black.copy(alpha = if (isLight) 0.16f else 0.55f),
                )
            } else m
        }
        .clip(shape)
        .background(fill, shape)
        .background(sheenBrush, shape)
        .waterMeniscusOverlay(isLight = isLight)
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
        val canvasBase = if (isLight) Color(0xFFE7F3FF) else Color(0xFF050B14)
        val topOrb = Brush.radialGradient(
            colors = listOf(
                primary.copy(alpha = if (isLight) 0.28f else 0.36f),
                Color(0xFF00D4FF).copy(alpha = if (isLight) 0.10f else 0.14f),
                Color.Transparent,
            ),
            center = Offset(size.width * 0.16f, size.height * 0.08f),
            radius = size.maxDimension * 0.68f,
        )
        val rightOrb = Brush.radialGradient(
            colors = listOf(
                Color(0xFF00D4FF).copy(alpha = if (isLight) 0.24f else 0.28f),
                secondary.copy(alpha = if (isLight) 0.12f else 0.16f),
                Color.Transparent,
            ),
            center = Offset(size.width * 0.88f, size.height * 0.40f),
            radius = size.maxDimension * 0.62f,
        )
        val midCaustic = Brush.radialGradient(
            colors = listOf(
                Color(0xFF7DD3FC).copy(alpha = if (isLight) 0.18f else 0.14f),
                Color.Transparent,
            ),
            center = Offset(size.width * 0.30f, size.height * 0.55f),
            radius = size.maxDimension * 0.45f,
        )
        val bottomOrb = Brush.radialGradient(
            colors = listOf(
                primary.copy(alpha = if (isLight) 0.20f else 0.26f),
                Color.Transparent,
            ),
            center = Offset(size.width * 0.50f, size.height * 0.92f),
            radius = size.maxDimension * 0.64f,
        )
        onDrawBehind {
            drawRect(canvasBase)
            drawRect(topOrb)
            drawRect(rightOrb)
            drawRect(midCaustic)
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
        isLight -> Color(0xFFEDF8FF).copy(alpha = 0.84f)
        else -> Color(0xFF0A1B2B).copy(alpha = 0.78f)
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
