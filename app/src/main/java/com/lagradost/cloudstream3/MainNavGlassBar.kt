package com.lagradost.cloudstream3

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.spring
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.lagradost.cloudstream4.compose.LiquidGlassScrollEdgeFade
import com.lagradost.cloudstream4.compose.LocalLiquidGlassCapabilities
import com.lagradost.cloudstream4.compose.liquidGlass
import com.lagradost.cloudstream4.compose.liquidGlassPress

val TOP_LEVEL_GLASS_NAV_DESTINATIONS = setOf(
    R.id.navigation_home,
    R.id.navigation_search,
    R.id.navigation_library,
    R.id.navigation_downloads,
    R.id.navigation_settings,
)

@Immutable
private data class GlassNavTab(
    val destinationId: Int,
    @param:StringRes val labelRes: Int,
    @param:DrawableRes val iconRes: Int,
    @param:DrawableRes val selectedIconRes: Int,
)

private val phoneGlassTabs = listOf(
    GlassNavTab(
        destinationId = R.id.navigation_home,
        labelRes = R.string.title_home,
        iconRes = R.drawable.home_icon_outline_24,
        selectedIconRes = R.drawable.home_icon_filled_24,
    ),
    GlassNavTab(
        destinationId = R.id.navigation_search,
        labelRes = R.string.title_search,
        iconRes = R.drawable.search_icon,
        selectedIconRes = R.drawable.search_icon,
    ),
    GlassNavTab(
        destinationId = R.id.navigation_library,
        labelRes = R.string.library,
        iconRes = R.drawable.library_icon,
        selectedIconRes = R.drawable.library_icon_filled,
    ),
    GlassNavTab(
        destinationId = R.id.navigation_downloads,
        labelRes = R.string.title_downloads,
        iconRes = R.drawable.netflix_download,
        selectedIconRes = R.drawable.netflix_download,
    ),
    GlassNavTab(
        destinationId = R.id.navigation_settings,
        labelRes = R.string.title_settings,
        iconRes = R.drawable.settings_icon_outline,
        selectedIconRes = R.drawable.settings_icon_filled,
    ),
)

/**
 * Floating Apple Liquid Glass capsule tab bar shown on top-level phone destinations.
 * Keeps touches outside the capsule transparent to underlying fragment content while
 * placing a soft scroll-edge fade beneath the bar so scrolling lists dissolve cleanly.
 */
@Composable
fun MainNavGlassBarOverlay(
    visible: Boolean,
    selectedDestinationId: Int,
    @DrawableRes libraryCustomIconRes: Int?,
    onSelectTab: (Int) -> Unit,
    onLongPressTab: (Int) -> Unit,
) {
    val capabilities = LocalLiquidGlassCapabilities.current
    val enterTransition = if (capabilities.reduceMotion) {
        fadeIn(animationSpec = snap())
    } else {
        fadeIn() + slideInVertically { it / 2 }
    }
    val exitTransition = if (capabilities.reduceMotion) {
        fadeOut(animationSpec = snap())
    } else {
        fadeOut() + slideOutVertically { it / 2 }
    }

    Box(modifier = Modifier.fillMaxSize()) {
        AnimatedVisibility(
            visible = visible,
            enter = enterTransition,
            exit = exitTransition,
            modifier = Modifier.align(Alignment.BottomCenter),
        ) {
            Box(
                modifier = Modifier.fillMaxWidth(),
                contentAlignment = Alignment.BottomCenter,
            ) {
                LiquidGlassScrollEdgeFade(
                    isTop = false,
                    height = 88.dp,
                    modifier = Modifier.align(Alignment.BottomCenter),
                )

                MainNavGlassCapsule(
                    selectedDestinationId = selectedDestinationId,
                    libraryCustomIconRes = libraryCustomIconRes,
                    onSelectTab = onSelectTab,
                    onLongPressTab = onLongPressTab,
                    modifier = Modifier
                        .navigationBarsPadding()
                        .padding(horizontal = 14.dp, vertical = 10.dp)
                        .widthIn(max = 460.dp)
                        .fillMaxWidth()
                        .height(64.dp),
                )
            }
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun MainNavGlassCapsule(
    selectedDestinationId: Int,
    @DrawableRes libraryCustomIconRes: Int?,
    onSelectTab: (Int) -> Unit,
    onLongPressTab: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    val capabilities = LocalLiquidGlassCapabilities.current
    val haptic = LocalHapticFeedback.current
    val isLight = MaterialTheme.colorScheme.background.luminance() > 0.5f
    val capsuleShape = RoundedCornerShape(50)
    val selectedIndex = remember(selectedDestinationId) {
        phoneGlassTabs.indexOfFirst { it.destinationId == selectedDestinationId }.coerceAtLeast(0)
    }

    val liquidDockTint = if (isLight) {
        Color(0xFFE9F7FF).copy(alpha = 0.44f)
    } else {
        Color(0xFF0A1D2F).copy(alpha = 0.30f)
    }

    BoxWithConstraints(
        modifier = modifier
            .liquidGlass(
                backdrop = null,
                shape = capsuleShape,
                clear = true,
                tintColor = liquidDockTint,
                elevation = 24.dp,
                borderWidth = 1.15.dp,
            ),
    ) {
        val innerHorizontalPadding = 5.dp
        val innerVerticalPadding = 5.dp
        val slotWidth = ((maxWidth - innerHorizontalPadding * 2) / phoneGlassTabs.size).coerceAtLeast(0.dp)
        val indicatorOffset by animateDpAsState(
            targetValue = slotWidth * selectedIndex,
            animationSpec = if (capabilities.reduceMotion) {
                snap()
            } else {
                spring(
                    dampingRatio = 0.62f,
                    stiffness = 380f,
                )
            },
            label = "glassTabIndicatorOffset",
        )

        val pillBrush = if (isLight) {
            Brush.verticalGradient(
                0f to Color.White.copy(alpha = 0.72f),
                0.35f to Color(0xFF67E8F9).copy(alpha = 0.24f),
                0.75f to MaterialTheme.colorScheme.primary.copy(alpha = 0.22f),
                1f to Color(0xFF38BDF8).copy(alpha = 0.32f),
            )
        } else {
            Brush.verticalGradient(
                0f to Color(0xFFB8F0FF).copy(alpha = 0.30f),
                0.35f to MaterialTheme.colorScheme.primary.copy(alpha = 0.24f),
                0.75f to Color(0xFF0091FF).copy(alpha = 0.26f),
                1f to Color(0xFF67E8F9).copy(alpha = 0.32f),
            )
        }
        val pillRimBrush = Brush.linearGradient(
            0f to Color.White.copy(alpha = if (isLight) 0.98f else 0.76f),
            0.30f to Color(0xFFA8ECFF).copy(alpha = if (isLight) 0.70f else 0.42f),
            0.60f to Color.White.copy(alpha = if (isLight) 0.20f else 0.12f),
            1f to Color(0xFF67E8F9).copy(alpha = if (isLight) 0.72f else 0.48f),
        )

        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(horizontal = innerHorizontalPadding, vertical = innerVerticalPadding),
        ) {
            Box(
                modifier = Modifier
                    .offset(x = indicatorOffset)
                    .width(slotWidth)
                    .fillMaxHeight()
                    .clip(capsuleShape)
                    .background(pillBrush, capsuleShape)
                    .border(1.dp, pillRimBrush, capsuleShape),
            )

            Row(
                modifier = Modifier.fillMaxSize(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                phoneGlassTabs.forEachIndexed { index, tab ->
                    val isSelected = index == selectedIndex
                    val interactionSource = remember(tab.destinationId) { MutableInteractionSource() }
                    val tint = if (isSelected) {
                        MaterialTheme.colorScheme.primary
                    } else {
                        MaterialTheme.colorScheme.onSurface.copy(alpha = 0.68f)
                    }
                    val iconId = when {
                        tab.destinationId == R.id.navigation_library && libraryCustomIconRes != null ->
                            libraryCustomIconRes
                        isSelected -> tab.selectedIconRes
                        else -> tab.iconRes
                    }
                    val label = stringResource(tab.labelRes)

                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.Center,
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxHeight()
                            .clip(capsuleShape)
                            .liquidGlassPress(
                                interactionSource = interactionSource,
                                pressedScale = 0.91f,
                            )
                            .semantics {
                                role = Role.Tab
                                selected = isSelected
                            }
                            .combinedClickable(
                                interactionSource = interactionSource,
                                indication = null,
                                onClick = {
                                    haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                    onSelectTab(tab.destinationId)
                                },
                                onLongClick = {
                                    haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                                    onLongPressTab(tab.destinationId)
                                },
                            )
                            .padding(horizontal = 4.dp),
                    ) {
                        Icon(
                            painter = painterResource(iconId),
                            contentDescription = label,
                            tint = tint,
                            modifier = Modifier.size(21.dp),
                        )
                        Spacer(modifier = Modifier.height(2.dp))
                        Text(
                            text = label,
                            color = tint,
                            maxLines = 1,
                            softWrap = false,
                            overflow = TextOverflow.Ellipsis,
                            style = MaterialTheme.typography.labelSmall.copy(
                                fontSize = 10.sp,
                                lineHeight = 12.sp,
                                fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Medium,
                                letterSpacing = 0.sp,
                            ),
                        )
                    }
                }
            }
        }
    }
}
