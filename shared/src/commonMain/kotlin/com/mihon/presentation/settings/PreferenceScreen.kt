package com.mihon.presentation.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.RectangleShape
import androidx.compose.ui.unit.dp
import androidx.compose.ui.util.fastForEachIndexed
import com.lagradost.cloudstream4.compose.liquidGlassHairlineColor
import com.lagradost.cloudstream4.compose.liquidGlassSurface
import com.mihon.presentation.settings.widget.PreferenceGroupHeader
import kotlinx.coroutines.delay
import kotlin.time.Duration.Companion.seconds

/**
 * Preference Screen composable which contains a list of [Preference] items
 * @param items [Preference] items which should be displayed on the preference screen. An item can be a single [PreferenceItem] or a group ([Preference.PreferenceGroup])
 * @param modifier [Modifier] to be applied to the preferenceScreen layout
 */
@Composable
fun PreferenceScreen(
    items: List<Preference>,
    modifier: Modifier = Modifier,
    contentPadding: PaddingValues = PaddingValues(0.dp),
) {
    val state = rememberLazyListState()
    val highlightKey = SearchableSettings.highlightKey
    if (highlightKey != null) {
        LaunchedEffect(Unit) {
            val i = items.findHighlightedIndex(highlightKey)
            if (i >= 0) {
                delay(0.5.seconds)
                state.animateScrollToItem(i)
            }
            SearchableSettings.highlightKey = null
        }
    }

    LazyColumn(
        modifier = modifier,
        state = state,
        contentPadding = contentPadding,
    ) {
        items.fastForEachIndexed { i, preference ->
            when (preference) {
                // Create Preference Group
                is Preference.PreferenceGroup -> {
                    if (!preference.enabled) return@fastForEachIndexed

                    val firstVisibleIdx = preference.preferenceItems.indexOfFirst { it.enabled }
                    val lastVisibleIdx = preference.preferenceItems.indexOfLast { it.enabled }

                    item {
                        Column {
                            PreferenceGroupHeader(title = preference.title)
                        }
                    }
                    itemsIndexed(preference.preferenceItems) { idx, item ->
                        if (item.enabled && firstVisibleIdx != -1) {
                            val isFirst = idx == firstVisibleIdx
                            val isLast = idx == lastVisibleIdx
                            val rowShape = when {
                                isFirst && isLast -> RoundedCornerShape(20.dp)
                                isFirst -> RoundedCornerShape(topStart = 20.dp, topEnd = 20.dp)
                                isLast -> RoundedCornerShape(bottomStart = 20.dp, bottomEnd = 20.dp)
                                else -> RectangleShape
                            }
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(horizontal = 16.dp)
                                    .liquidGlassSurface(
                                        shape = rowShape,
                                        borderWidth = 0.5.dp,
                                        showSheen = isFirst,
                                    )
                            ) {
                                Column {
                                    PreferenceItem(
                                        item = item,
                                        highlightKey = highlightKey,
                                    )
                                    if (!isLast) {
                                        HorizontalDivider(
                                            modifier = Modifier.padding(
                                                start = if (item.icon != null) 56.dp else 16.dp,
                                            ),
                                            thickness = 0.5.dp,
                                            color = liquidGlassHairlineColor(),
                                        )
                                    }
                                }
                            }
                        } else {
                            PreferenceItem(
                                item = item,
                                highlightKey = highlightKey,
                            )
                        }
                    }
                    item {
                        if (i < items.lastIndex) {
                            Spacer(modifier = Modifier.height(10.dp))
                        } else {
                            Spacer(modifier = Modifier.height(96.dp))
                        }
                    }
                }

                // Create Preference Item
                is Preference.PreferenceItem<*, *> -> item {
                    PreferenceItem(
                        item = preference,
                        highlightKey = highlightKey,
                    )
                }
            }
        }
    }
}

private fun List<Preference>.findHighlightedIndex(highlightKey: String): Int {
    return flatMap {
        if (it is Preference.PreferenceGroup) {
            buildList<String?> {
                add(null) // Header
                addAll(it.preferenceItems.map { groupItem -> groupItem.title })
                add(null) // Spacer
            }
        } else {
            listOf(it.title)
        }
    }.indexOfFirst { it == highlightKey }
}
