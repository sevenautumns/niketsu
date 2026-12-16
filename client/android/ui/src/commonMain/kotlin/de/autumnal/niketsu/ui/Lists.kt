package de.autumnal.niketsu.ui

import androidx.compose.foundation.lazy.LazyListState

/** Puts the row in the middle, as far as the list goes, wherever it was. */
internal suspend fun LazyListState.goTo(row: Int) {
    scrollToItem(row)
    val shown = layoutInfo.visibleItemsInfo.firstOrNull { it.index == row } ?: return
    val room = layoutInfo.viewportEndOffset - layoutInfo.viewportStartOffset
    scrollToItem(row, (shown.size - room) / 2)
}
