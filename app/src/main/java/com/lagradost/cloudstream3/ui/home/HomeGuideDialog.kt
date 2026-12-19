package com.lagradost.cloudstream3.ui.home

import android.os.Build
import android.view.WindowManager
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import androidx.compose.ui.window.DialogWindowProvider
import com.lagradost.cloudstream3.CloudStreamApp.Companion.getKey
import com.lagradost.cloudstream3.CloudStreamApp.Companion.setKey
import com.lagradost.cloudstream3.R
import com.lagradost.cloudstream4.compose.BlackButton
import com.lagradost.cloudstream4.compose.WhiteButton
import com.lagradost.cloudstream4.compose.liquidDialogContainerColor
import com.lagradost.cloudstream4.compose.liquidGlassPress
import com.lagradost.cloudstream4.compose.liquidGlassRimBrush
import com.lagradost.cloudstream4.compose.liquidGlassSheenBrush

const val HOME_GUIDE_SEEN_KEY = "streamany_home_guide_seen_v1"

data class HomeGuideStep(
    val iconRes: Int,
    val badge: String,
    val title: String,
    val description: String,
    val tip: String,
    val accentHex: Long,
    val isBrandIcon: Boolean = false,
)

object HomeGuideController {
    val steps: List<HomeGuideStep> = listOf(
        HomeGuideStep(
            iconRes = R.drawable.stream_any_logo,
            badge = "Welcome",
            title = "Welcome to Stream Any",
            description = "Everything is set up in a pure Liquid Glass interface. Use the floating bottom bar to jump between Home, Search, Library, Downloads, and Settings.",
            tip = "You can tap Skip anytime to start watching right away.",
            accentHex = 0xFF0091FF,
            isBrandIcon = true,
        ),
        HomeGuideStep(
            iconRes = R.drawable.extension_24px,
            badge = "Providers",
            title = "Megix Repo Pre-installed",
            description = "Bollyflix, CineStream, MoviesDrive, Moviesmod, and VegaMovies are ready out of the box. Tap the floating provider button on Home to switch sources anytime.",
            tip = "Add or manage 30+ built-in repositories under Settings → Extensions.",
            accentHex = 0xFF34C759,
        ),
        HomeGuideStep(
            iconRes = R.drawable.search_icon,
            badge = "Discover",
            title = "Search & Explore Titles",
            description = "Search movies, series, and anime across your active providers. Open any movie page to view ratings, synopsis, cast, trailers, and episodes with one tap.",
            tip = "Save favorites or resume where you left off right from the movie page.",
            accentHex = 0xFF38BDF8,
        ),
        HomeGuideStep(
            iconRes = R.drawable.netflix_download,
            badge = "Offline",
            title = "Library & Downloads",
            description = "Track Watching, Plan to Watch, and Completed titles in Library. Tap the download icon on any movie or episode to watch offline from Downloads.",
            tip = "Enable auto-resume and subtitle preferences in Settings → Player.",
            accentHex = 0xFFA855F7,
        ),
        HomeGuideStep(
            iconRes = R.drawable.format_paint_24px,
            badge = "Personalize",
            title = "Profiles, Themes & Updates",
            description = "Customize your Liquid Glass profile avatar and accent theme in Settings. Check Updates for stable releases and backups anytime.",
            tip = "Replay this walkthrough anytime from Settings → Updates → Home Screen Guide.",
            accentHex = 0xFFFF9F0A,
        ),
    )

    var isVisible by mutableStateOf(false)
        private set

    fun maybeShowFirstLaunch() {
        if (getKey<Boolean>(HOME_GUIDE_SEEN_KEY) != true) {
            isVisible = true
        }
    }

    fun show() {
        isVisible = true
    }

    fun dismiss(markSeen: Boolean = true) {
        if (markSeen) {
            setKey(HOME_GUIDE_SEEN_KEY, true)
        }
        isVisible = false
    }
}

@Composable
fun HomeGuideDialogOverlay() {
    if (!HomeGuideController.isVisible) return
    HomeGuideDialog(onFinish = { HomeGuideController.dismiss(markSeen = true) })
}

@Composable
private fun HomeGuideDialog(onFinish: () -> Unit) {
    val steps = HomeGuideController.steps
    var currentIndex by remember { mutableIntStateOf(0) }
    val step = steps[currentIndex]
    val accent = Color(step.accentHex)
    val isLight = MaterialTheme.colorScheme.background.luminance() > 0.5f
    val cardShape = RoundedCornerShape(30.dp)
    val isLast = currentIndex == steps.lastIndex

    Dialog(
        onDismissRequest = onFinish,
        properties = DialogProperties(
            usePlatformDefaultWidth = false,
            dismissOnBackPress = true,
            dismissOnClickOutside = false,
        ),
    ) {
        val view = LocalView.current
        SideEffect {
            val window = (view.parent as? DialogWindowProvider)?.window ?: return@SideEffect
            window.setDimAmount(0.56f)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                runCatching {
                    window.addFlags(WindowManager.LayoutParams.FLAG_BLUR_BEHIND)
                    window.attributes = window.attributes.apply {
                        blurBehindRadius = 42
                    }
                }
            }
        }

        Box(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 20.dp),
            contentAlignment = Alignment.Center,
        ) {
            Column(
                modifier = Modifier
                    .widthIn(max = 420.dp)
                    .fillMaxWidth()
                    .clip(cardShape)
                    .background(liquidDialogContainerColor())
                    .background(
                        Brush.verticalGradient(
                            0f to accent.copy(alpha = if (isLight) 0.14f else 0.22f),
                            0.55f to Color.Transparent,
                        )
                    )
                    .background(liquidGlassSheenBrush(isLight = isLight))
                    .border(0.9.dp, liquidGlassRimBrush(isLight = isLight), cardShape)
                    .padding(horizontal = 22.dp, vertical = 20.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                // Header: step badge + prominent Skip button
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Box(
                        modifier = Modifier
                            .clip(CircleShape)
                            .background(accent.copy(alpha = if (isLight) 0.14f else 0.20f))
                            .border(0.6.dp, accent.copy(alpha = 0.45f), CircleShape)
                            .padding(horizontal = 12.dp, vertical = 5.dp),
                    ) {
                        Text(
                            text = "${currentIndex + 1} / ${steps.size} • ${step.badge}",
                            style = MaterialTheme.typography.labelMedium.copy(
                                fontWeight = FontWeight.SemiBold,
                            ),
                            color = if (isLight) accent.copy(alpha = 0.95f) else accent,
                        )
                    }

                    val skipInteraction = remember { MutableInteractionSource() }
                    Box(
                        modifier = Modifier
                            .liquidGlassPress(skipInteraction)
                            .clip(CircleShape)
                            .background(
                                if (isLight) Color.Black.copy(alpha = 0.06f) else Color.White.copy(alpha = 0.10f)
                            )
                            .border(0.6.dp, liquidGlassRimBrush(isLight = isLight), CircleShape)
                            .clickable(
                                interactionSource = skipInteraction,
                                indication = null,
                                onClick = onFinish,
                            )
                            .padding(horizontal = 14.dp, vertical = 6.dp),
                    ) {
                        Text(
                            text = stringResource(R.string.home_guide_skip),
                            style = MaterialTheme.typography.labelMedium.copy(
                                fontWeight = FontWeight.SemiBold,
                            ),
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }

                Spacer(modifier = Modifier.height(22.dp))

                AnimatedContent(
                    targetState = currentIndex,
                    transitionSpec = {
                        val forward = targetState >= initialState
                        (fadeIn(tween(220)) + slideInHorizontally(tween(240)) { w ->
                            if (forward) w / 4 else -w / 4
                        }) togetherWith (fadeOut(tween(180)) + slideOutHorizontally(tween(220)) { w ->
                            if (forward) -w / 4 else w / 4
                        })
                    },
                    label = "home_guide_step",
                ) { targetIdx ->
                    val s = steps[targetIdx]
                    val sAccent = Color(s.accentHex)
                    Column(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        Box(
                            modifier = Modifier
                                .size(76.dp)
                                .clip(CircleShape)
                                .background(sAccent.copy(alpha = if (isLight) 0.14f else 0.22f))
                                .border(1.dp, sAccent.copy(alpha = 0.55f), CircleShape),
                            contentAlignment = Alignment.Center,
                        ) {
                            Icon(
                                painter = painterResource(s.iconRes),
                                contentDescription = s.title,
                                tint = if (s.isBrandIcon) Color.Unspecified else sAccent,
                                modifier = Modifier.size(if (s.isBrandIcon) 50.dp else 34.dp),
                            )
                        }

                        Spacer(modifier = Modifier.height(18.dp))

                        Text(
                            text = s.title,
                            style = MaterialTheme.typography.headlineSmall.copy(
                                fontWeight = FontWeight.Bold,
                                letterSpacing = (-0.3).sp,
                            ),
                            color = MaterialTheme.colorScheme.onBackground,
                            textAlign = TextAlign.Center,
                        )

                        Spacer(modifier = Modifier.height(10.dp))

                        Text(
                            text = s.description,
                            style = MaterialTheme.typography.bodyMedium.copy(
                                lineHeight = 21.sp,
                            ),
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            textAlign = TextAlign.Center,
                        )

                        Spacer(modifier = Modifier.height(14.dp))

                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(16.dp))
                                .background(
                                    if (isLight) Color.Black.copy(alpha = 0.05f) else Color.White.copy(alpha = 0.07f)
                                )
                                .border(
                                    0.6.dp,
                                    sAccent.copy(alpha = 0.30f),
                                    RoundedCornerShape(16.dp),
                                )
                                .padding(horizontal = 14.dp, vertical = 10.dp),
                        ) {
                            Text(
                                text = "Tip: ${s.tip}",
                                style = MaterialTheme.typography.bodySmall.copy(
                                    fontWeight = FontWeight.Medium,
                                ),
                                color = MaterialTheme.colorScheme.onBackground.copy(alpha = 0.88f),
                                textAlign = TextAlign.Center,
                                modifier = Modifier.fillMaxWidth(),
                            )
                        }
                    }
                }

                Spacer(modifier = Modifier.height(20.dp))

                // Step progress dots
                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    steps.forEachIndexed { idx, s ->
                        val active = idx == currentIndex
                        val dotWidth by animateDpAsState(
                            targetValue = if (active) 26.dp else 8.dp,
                            animationSpec = tween(220),
                            label = "guide_dot_w",
                        )
                        Box(
                            modifier = Modifier
                                .height(8.dp)
                                .width(dotWidth)
                                .clip(CircleShape)
                                .background(
                                    if (active) Color(s.accentHex)
                                    else MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.30f)
                                )
                                .clickable { currentIndex = idx },
                        )
                    }
                }

                Spacer(modifier = Modifier.height(20.dp))

                // Navigation buttons
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    if (currentIndex > 0) {
                        BlackButton(
                            text = stringResource(R.string.home_guide_back),
                            modifier = Modifier.weight(1f),
                            onClick = { currentIndex -= 1 },
                        )
                    } else {
                        BlackButton(
                            text = stringResource(R.string.home_guide_skip),
                            modifier = Modifier.weight(1f),
                            onClick = onFinish,
                        )
                    }
                    WhiteButton(
                        text = if (isLast) {
                            stringResource(R.string.home_guide_done)
                        } else {
                            stringResource(R.string.home_guide_next)
                        },
                        modifier = Modifier.weight(1.25f),
                        onClick = {
                            if (isLast) {
                                onFinish()
                            } else {
                                currentIndex += 1
                            }
                        },
                    )
                }
            }
        }
    }
}
