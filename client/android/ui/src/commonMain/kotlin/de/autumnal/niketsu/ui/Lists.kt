package de.autumnal.niketsu.ui

import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.AwaitPointerEventScope
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerInputChange
import androidx.compose.ui.input.pointer.pointerInput

/** Puts the row in the middle, as far as the list goes, wherever it was. */
internal suspend fun LazyListState.goTo(row: Int) {
    scrollToItem(row)
    val shown = layoutInfo.visibleItemsInfo.firstOrNull { it.index == row } ?: return
    val room = layoutInfo.viewportEndOffset - layoutInfo.viewportStartOffset
    scrollToItem(row, (shown.size - room) / 2)
}

/** The row what is dropped at [y] goes in front of, counted on past the last. */
internal fun LazyListState.gapAt(y: Float): Int {
    val rows = layoutInfo.visibleItemsInfo
    val below = rows.firstOrNull { y < it.offset + it.size / 2 }
    return below?.index ?: rows.lastOrNull()?.let { it.index + 1 } ?: 0
}

/** How far the list goes on for a finger at [y]: it does near its ends. */
internal fun LazyListState.pullAt(y: Float, edge: Float): Float {
    val end = layoutInfo.viewportEndOffset
    val into = when {
        y < edge -> y - edge
        y > end - edge -> y - (end - edge)
        else -> 0f
    }
    return into / 4
}

/**
 * Drags rows: by the grip at their end, which is as wide as [grip], where a
 * row [shows] one, and from anywhere on a row by the finger that held it
 * until it [has] one, as a picked row has. A grip that is pressed [grabs]
 * its row, which then has one. It says where the [finger] is while it drags,
 * and the row it is [dropped] in front of. The list does not scroll with that
 * finger.
 */
internal fun Modifier.dragsRows(
    list: LazyListState,
    grip: Float,
    has: (Int) -> Boolean,
    shows: (Int) -> Boolean,
    grabs: (Int) -> Unit,
    finger: (Float?) -> Unit,
    dropped: (Int) -> Unit,
) = pointerInput(list, grip) {
    awaitEachGesture {
        // before the rows and the list hear of it
        val down = awaitFirstDown(pass = PointerEventPass.Initial)
        val y = down.position.y.toInt()
        val row = list.layoutInfo.visibleItemsInfo.find { y in it.offset until it.offset + it.size }
            ?: return@awaitEachGesture
        val grips = down.position.x >= size.width - grip && shows(row.index)
        if (grips) {
            down.consume()
            if (!has(row.index)) grabs(row.index)
        } else if (!holds(down)) {
            return@awaitEachGesture
        }
        var at: Float? = null
        try {
            while (true) {
                val changes = awaitPointerEvent(PointerEventPass.Initial).changes
                val change = changes.find { it.id == down.id } ?: break
                // the row hears that it is held at about the same time
                if (!has(row.index)) if (change.pressed) continue else break
                // a finger that only holds does not lie still
                if (!grips && at == null && change.pressed && near(change, down)) continue
                change.consume()
                if (!change.pressed) {
                    at?.let { dropped(list.gapAt(it)) }
                    break
                }
                at = change.position.y
                finger(at)
            }
        } finally {
            finger(null)
        }
    }
}

private fun AwaitPointerEventScope.near(change: PointerInputChange, down: PointerInputChange) =
    (change.position - down.position).getDistance() <= viewConfiguration.touchSlop

/** Whether the finger stays where it came down for as long as it takes to hold something. */
private suspend fun AwaitPointerEventScope.holds(down: PointerInputChange): Boolean {
    val left = withTimeoutOrNull(viewConfiguration.longPressTimeoutMillis) {
        while (true) {
            val changes = awaitPointerEvent(PointerEventPass.Initial).changes
            val change = changes.find { it.id == down.id }
            if (change == null || !change.pressed || !near(change, down)) break
        }
    }
    return left == null
}
