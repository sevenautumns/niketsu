package de.autumnal.niketsu.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.hoverable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.semantics.clearAndSetSemantics
import kotlin.math.roundToInt
import kotlin.time.Duration.Companion.milliseconds
import kotlinx.coroutines.delay

/** How long a pointer rests on a glyph before it is told its name. */
private val REST = 500.milliseconds

/** The one hint that shows: whose it is, what it says, and where its control lies in the window. */
private class Hint(val of: Any, val name: String, val at: Rect)

private class Hints {
    var shown by mutableStateOf<Hint?>(null)

    fun leave(of: Any) {
        if (shown?.of === of) shown = null
    }
}

private val LocalHints = staticCompositionLocalOf<Hints?> { null }

/**
 * What shows only a glyph says its [name] to a pointer that rests on it: the
 * name it has for who does not see it, and nothing more. A press takes the
 * hint away. A finger rests on nothing, so a phone shows none.
 */
@Composable
internal fun Named(name: String, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    val hints = LocalHints.current
    val mine = remember { Any() }
    val pointer = remember { MutableInteractionSource() }
    val over by pointer.collectIsHoveredAsState()
    var at by remember { mutableStateOf(Rect.Zero) }
    LaunchedEffect(over, name) {
        if (over) {
            delay(REST)
            hints?.shown = Hint(mine, name, at)
        } else {
            hints?.leave(mine)
        }
    }
    DisposableEffect(Unit) { onDispose { hints?.leave(mine) } }
    val pressed = Modifier.pointerInput(Unit) {
        awaitEachGesture {
            // seen before its control has it, and left to it
            awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
            hints?.leave(mine)
        }
    }
    Box(modifier.hoverable(pointer).onGloballyPositioned { at = it.boundsInWindow() }.then(pressed)) { content() }
}

/**
 * Where the hints of what lies in [content] are drawn: over it, in the same
 * picture, so that a hint takes no touch and no key from anything.
 */
@Composable
internal fun WithHints(content: @Composable () -> Unit) {
    val hints = remember { Hints() }
    var origin by remember { mutableStateOf(Offset.Zero) }
    CompositionLocalProvider(LocalHints provides hints) {
        Box(Modifier.fillMaxSize().onGloballyPositioned { origin = it.positionInWindow() }) {
            content()
            hints.shown?.let { Told(it.name, it.at.translate(-origin.x, -origin.y)) }
        }
    }
}

/** Below its control, or above it where there is no room below, and never over the edge. */
@Composable
private fun Told(name: String, at: Rect) = Layout(
    {
        val colours = MaterialTheme.colorScheme
        Text(
            name,
            // the control says the same to who does not see it, once
            Modifier.clearAndSetSemantics {}
                .clip(RoundedCornerShape(Size.Round))
                .background(colours.surfaceContainerHighest)
                .padding(horizontal = Size.M, vertical = Size.S),
            color = colours.onSurface,
            style = MaterialTheme.typography.labelMedium,
            maxLines = 1,
        )
    },
    Modifier.fillMaxSize(),
) { measurables, constraints ->
    val hint = measurables.first().measure(constraints.copy(minWidth = 0, minHeight = 0))
    val gap = Size.S.roundToPx()
    val x = (at.center.x - hint.width / 2f).roundToInt()
        .coerceIn(0, (constraints.maxWidth - hint.width).coerceAtLeast(0))
    val below = at.bottom.roundToInt() + gap
    val y = if (below + hint.height <= constraints.maxHeight) below else at.top.roundToInt() - gap - hint.height
    layout(constraints.maxWidth, constraints.maxHeight) { hint.place(x, y.coerceAtLeast(0)) }
}
