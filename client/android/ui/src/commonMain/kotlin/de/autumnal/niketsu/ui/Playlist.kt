package de.autumnal.niketsu.ui

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.backhandler.BackHandler
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics

/**
 * The videos of the room. A touch plays one. Holding one picks it, and while
 * one is picked a touch picks more: they are removed, or dragged elsewhere.
 */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
internal fun Playlist(shown: Shown, words: Words, asks: Asks, modifier: Modifier) = Column(modifier) {
    var touched by rememberSaveable { mutableStateOf(emptyList<String>()) }
    var named by rememberSaveable { mutableStateOf<String?>(null) }
    // in the order of the playlist; a video that is gone is picked no more
    val picked = shown.playlist.map { it.name }.filter { it in touched }
    val leave = { touched = emptyList() }
    BackHandler(picked.isNotEmpty()) { leave() }

    if (picked.isEmpty()) {
        Steps(shown, words, asks)
    } else {
        Row(Modifier.heightIn(min = Size.Touch), verticalAlignment = Alignment.CenterVertically) {
            GlyphButton(Glyphs.Close, words.back, leave)
            Text(words.videoCount(picked.size), style = MaterialTheme.typography.titleSmall)
        }
    }
    Videos(
        shown,
        words,
        picked,
        Modifier.weight(1f),
        play = asks::play,
        pick = { touched = if (it in picked) picked - it else picked + it },
        move = { before -> asks.move(picked, before) },
    )
    if (picked.isNotEmpty()) {
        val one = picked.singleOrNull()
        Row(Modifier.fillMaxWidth().background(MaterialTheme.colorScheme.surfaceVariant)) {
            val each = Modifier.weight(1f)
            Deed(Glyphs.Play, words.play, one != null, Tone.Normal, each) {
                one?.let(asks::play)
                leave()
            }
            Deed(Glyphs.Name, words.showFullName, one != null, Tone.Normal, each) { named = one }
            Deed(Glyphs.Remove, words.remove, true, Tone.Error, each) {
                asks.remove(picked)
                leave()
            }
        }
    }
    named?.let { name ->
        AlertDialog(
            { named = null },
            confirmButton = { TextButton({ named = null }) { Text(words.back) } },
            text = { Text(name) },
        )
    }
}

/** What the playlist says of itself, and the steps along its changes. */
@Composable
private fun Steps(shown: Shown, words: Words, asks: Asks) = Row(
    Modifier.padding(start = Size.L, end = Size.S),
    verticalAlignment = Alignment.CenterVertically,
) {
    Box(Modifier.weight(1f)) {
        shown.playlistNote?.let { Toned(it, style = MaterialTheme.typography.labelMedium) }
    }
    GlyphButton(Glyphs.Undo, words.undo, asks::undo, enabled = shown.canUndo)
    GlyphButton(Glyphs.Redo, words.redo, asks::redo, enabled = shown.canRedo)
}

/** Something that can be done to what is picked. */
@Composable
private fun Deed(
    glyph: ImageVector,
    name: String,
    enabled: Boolean,
    tone: Tone,
    modifier: Modifier,
    press: () -> Unit,
) = Column(
    modifier.clickable(enabled, role = Role.Button, onClick = press).padding(vertical = Size.M),
    Arrangement.spacedBy(Size.XS),
    Alignment.CenterHorizontally,
) {
    val colour = if (enabled) tone.colour() else tone.colour().faded()
    Icon(glyph, null, Modifier.size(Size.Glyph), colour)
    Text(name, color = colour, style = MaterialTheme.typography.labelMedium, maxLines = 1)
}

@Composable
private fun Videos(
    shown: Shown,
    words: Words,
    picked: List<String>,
    modifier: Modifier,
    play: (String) -> Unit,
    pick: (String) -> Unit,
    move: (before: String?) -> Unit,
) {
    val list = rememberLazyListState()
    LaunchedEffect(shown.playing) {
        val row = shown.playlist.indexOfFirst { it.playing }
        if (row >= 0) list.goTo(row)
    }
    // where the finger is that drags the picked videos, and what it is over
    var finger by remember { mutableStateOf<Float?>(null) }
    val gap = finger?.let(list::gapAt)
    val edge = with(LocalDensity.current) { Size.Touch.toPx() }
    LaunchedEffect(finger != null) {
        while (true) {
            val by = list.pullAt(finger ?: break, edge)
            withFrameNanos {}
            if (by != 0f) list.scrollBy(by)
        }
    }
    val drop by rememberUpdatedState { at: Int ->
        // in front of the next video that stays where it is
        move(shown.playlist.drop(at).firstOrNull { it.name !in picked }?.name)
    }
    val held by rememberUpdatedState { row: Int -> shown.playlist.getOrNull(row)?.name in picked }
    val drags = Modifier.dragsRows(list, edge, { held(it) }, { finger = it }) { drop(it) }
    LazyColumn(modifier.fillMaxWidth().then(drags), list) {
        itemsIndexed(shown.playlist) { row, video ->
            val line = MaterialTheme.colorScheme.primary
            val last = row == shown.playlist.lastIndex
            Video(
                video,
                words,
                video.name in picked,
                Modifier.dropLine(line, above = gap == row, below = last && gap == row + 1),
                touch = { if (picked.isEmpty()) play(video.name) else pick(video.name) },
                hold = { pick(video.name) },
            )
        }
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun Video(
    video: PlaylistVideo,
    words: Words,
    picked: Boolean,
    modifier: Modifier,
    touch: () -> Unit,
    hold: () -> Unit,
) {
    val ground = MaterialTheme.colorScheme.run { if (picked) secondaryContainer else surface }
    Row(
        modifier.fillMaxWidth()
            .background(ground)
            .combinedClickable(onClick = touch, onLongClick = hold)
            .semantics { selected = picked }
            .heightIn(min = Size.Row)
            .padding(horizontal = Size.M + Size.S),
        Arrangement.spacedBy(Size.M),
        Alignment.CenterVertically,
    ) {
        // drawn: a phone's font makes a coloured picture of core's mark
        val mark = Modifier.size(Size.Mark)
        if (video.playing) Icon(Glyphs.Play, words.playingMark, mark, video.tone.colour())
        else Spacer(mark)
        Toned(Said(video.name, video.tone), Modifier.weight(1f))
        video.mark?.let { Toned(it) }
        if (picked) Icon(Glyphs.Grip, null, Modifier.size(Size.Glyph), Tone.Muted.colour())
    }
}

/** Where what is dragged lands. */
private fun Modifier.dropLine(colour: Color, above: Boolean, below: Boolean) = drawWithContent {
    drawContent()
    val thick = Size.XS.toPx()
    if (above) drawLine(colour, Offset.Zero, Offset(size.width, 0f), thick)
    if (below) drawLine(colour, Offset(0f, size.height), Offset(size.width, size.height), thick)
}
