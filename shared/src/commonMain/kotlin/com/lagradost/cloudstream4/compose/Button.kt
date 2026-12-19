package com.lagradost.cloudstream4.compose

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonColors
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonColors
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.unit.dp
import com.lagradost.cloudstream4.generated.resources.Res
import com.lagradost.cloudstream4.generated.resources.check
import org.jetbrains.compose.resources.painterResource


@Composable
fun WhiteButton(
    text: String,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    onClick: () -> Unit,
) {
    BaseButton(
        text = text,
        onClick = onClick,
        buttonColors = Colors.whiteButton,
        modifier = modifier,
        enabled = enabled,
    )
}

@Composable
fun BlackButton(
    text: String,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    onClick: () -> Unit,
) {
    BaseButton(
        text = text,
        onClick = onClick,
        buttonColors = Colors.blackButton,
        modifier = modifier,
        enabled = enabled,
    )
}

@Composable
fun WhiteIconButton(
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    colors: IconButtonColors = IconButtonDefaults.iconButtonColors(),
    interactionSource: MutableInteractionSource? = null,
    shape: Shape = IconButtonDefaults.standardShape,
    glass: Boolean = false,
    content: @Composable () -> Unit,
) {
    val resolvedInteraction = interactionSource ?: remember { MutableInteractionSource() }
    val glassModifier = if (glass) {
        Modifier.liquidGlass(
            backdrop = LocalHazeState.current,
            shape = CircleShape,
            interactionSource = resolvedInteraction,
        )
    } else {
        Modifier
    }
    IconButton(
        onClick = onClick,
        modifier = modifier
            .liquidGlassPress(resolvedInteraction, enabled = enabled)
            .then(glassModifier)
            .focusOutline(shape = CircleShape),
        enabled = enabled,
        colors = colors,
        interactionSource = resolvedInteraction,
        shape = shape,
        content = content
    )
}

@Composable
fun BaseButton(
    text: String, onClick: () -> Unit, buttonColors: ButtonColors,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    var hasFocus by remember { mutableStateOf(false) }
    val canHaveFocus = LocalFocusOutlineDefault.current
    val interactionSource = remember { MutableInteractionSource() }
    Button(
        onClick = onClick,
        enabled = enabled,
        colors = buttonColors,
        shape = CircleShape,
        interactionSource = interactionSource,
        modifier = modifier
            .defaultMinSize(minHeight = 44.dp)
            .liquidGlassPress(interactionSource, enabled = enabled)
            .onFocusChanged { newFocus ->
                hasFocus = canHaveFocus && newFocus.hasFocus
            },
        border = if (hasFocus) {
            BorderStroke(1.dp, MaterialTheme.colorScheme.onBackground)
        } else {
            BorderStroke(0.5.dp, liquidGlassHairlineColor())
        }
    ) {
        AnimatedVisibility(hasFocus) {
            Icon(
                painter = painterResource(Res.drawable.check),
                modifier = Modifier.padding(end = 5.dp),
                contentDescription = null
            )
        }
        Text(text = text)
    }
}