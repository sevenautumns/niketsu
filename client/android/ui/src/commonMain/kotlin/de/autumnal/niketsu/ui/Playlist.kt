package de.autumnal.niketsu.ui

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.hoverable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsHoveredAsState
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
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.backhandler.BackHandler
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import kotlinx.coroutines.launch

/**
 * The videos of the room. A touch plays one. Holding one picks it, and the
 * finger that holds it drags it elsewhere. While one is picked a touch picks
 * more: they are removed, or dragged together. A pointer over a video finds
 * its grip, which picks it as well, and drags it at once.
 */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
internal fun Playlist(
    shown: Shown,
    words: Words,
    asks: Asks,
    add: () -> Unit,
    modifier: Modifier,
) = Column(modifier) {
    var touched by rememberSaveable { mutableStateOf(emptyList<String>()) }
    var named by rememberSaveable { mutableStateOf<String?>(null) }
    // in the order of the playlist; a video that is gone is picked no more
    val picked = shown.playlist.map { it.name }.filter { it in touched }
    val leave = { touched = emptyList() }
    // what is searched for, while something is
    var query by rememberSaveable { mutableStateOf<String?>(null) }
    // the found video, until the list is there again and has gone to it
    var goal by remember { mutableStateOf<String?>(null) }
    BackHandler(query != null) { query = null }
    query?.let { typed ->
        Search(shown, words, asks, typed, { query = it }) { found ->
            // as a cursor is put on it elsewhere
            touched = listOf(found)
            goal = found
            query = null
        }
        return@Column
    }
    BackHandler(picked.isNotEmpty()) { leave() }

    if (picked.isEmpty()) {
        Steps(shown, words, asks, { query = "" }, add)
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
        goal = { goal.also { goal = null } },
        play = asks::play,
        pick = { touched = if (it in picked) picked - it else picked + it },
        move = { before ->
            asks.move(picked, before)
            // with one there is nothing left to do
            if (picked.size == 1) leave()
        },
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
    named?.let { FullName(it, words) { named = null } }
}

/** What the playlist says of itself, the steps along its changes, and the way to add to it. */
@Composable
private fun Steps(
    shown: Shown,
    words: Words,
    asks: Asks,
    search: () -> Unit,
    add: () -> Unit,
) = Row(
    Modifier.padding(start = Size.L, end = Size.S),
    verticalAlignment = Alignment.CenterVertically,
) {
    Box(Modifier.weight(1f)) {
        shown.playlistNote?.let { Toned(it, style = MaterialTheme.typography.labelMedium) }
    }
    GlyphButton(Glyphs.Search, words.searchPlaylist, search)
    GlyphButton(Glyphs.Undo, words.undo, asks::undo, enabled = shown.canUndo)
    GlyphButton(Glyphs.Redo, words.redo, asks::redo, enabled = shown.canRedo)
    GlyphButton(Glyphs.Add, words.addToPlaylist, add, colour = Tone.Accent.colour())
}

/** What is typed, and the videos of the playlist it fits: a touch goes to one. */
@Composable
private fun Search(
    shown: Shown,
    words: Words,
    asks: Asks,
    typed: String,
    type: (String?) -> Unit,
    goTo: (String) -> Unit,
) {
    val field = remember { FocusRequester() }
    LaunchedEffect(Unit) { field.requestFocus() }
    Row(Modifier.padding(end = Size.L), verticalAlignment = Alignment.CenterVertically) {
        GlyphButton(Glyphs.Close, words.back, { type(null) })
        Pill(
            typed,
            type,
            words.playlistSearch.placeholder,
            Modifier.weight(1f).focusRequester(field),
            ImeAction.Search,
            glyph = Glyphs.Search,
        )
    }
    val found = remember(typed, shown.playlist) { asks.searchPlaylist(typed) }
    words.foundNote(found.size)?.let { Toned(it, Modifier.padding(horizontal = Size.L, vertical = Size.S)) }
    LazyColumn(Modifier.fillMaxWidth()) {
        items(found) { video -> FoundRow(video, words) { goTo(video.name) } }
    }
}

/**
 * Something that can be done to what is picked. It stands in its share of
 * the bar, and answers a touch on its glyph and name, which it shows on a
 * rounded ground.
 */
@Composable
private fun Deed(
    glyph: ImageVector,
    name: String,
    enabled: Boolean,
    tone: Tone,
    modifier: Modifier,
    press: () -> Unit,
) = Box(modifier.padding(vertical = Size.S), Alignment.Center) {
    Column(
        Modifier.clip(RoundedCornerShape(Size.Round))
            .clickable(enabled, role = Role.Button, onClick = press)
            .padding(horizontal = Size.M, vertical = Size.S),
        Arrangement.spacedBy(Size.XS),
        Alignment.CenterHorizontally,
    ) {
        val colour = if (enabled) tone.colour() else tone.colour().faded()
        Icon(glyph, null, Modifier.size(Size.Glyph), colour)
        Text(name, color = colour, style = MaterialTheme.typography.labelMedium, maxLines = 1)
    }
}

@Composable
private fun Videos(
    shown: Shown,
    words: Words,
    picked: List<String>,
    modifier: Modifier,
    goal: () -> String?,
    play: (String) -> Unit,
    pick: (String) -> Unit,
    move: (before: String?) -> Unit,
) = Box(modifier) {
    val list = rememberLazyListState()
    val scope = rememberCoroutineScope()
    val playing = shown.playlist.indexOfFirst { it.playing }
    LaunchedEffect(shown.playing) {
        val found = goal()
        val row = if (found == null) playing else shown.playlist.indexOfFirst { it.name == found }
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
    // the video a pointer is over, which shows its grip: a finger is over none
    var pointed by remember { mutableStateOf<String?>(null) }
    val held by rememberUpdatedState { row: Int -> shown.playlist.getOrNull(row)?.name in picked }
    val shows by rememberUpdatedState { row: Int -> held(row) || shown.playlist.getOrNull(row)?.name == pointed }
    val grab by rememberUpdatedState { row: Int -> shown.playlist.getOrNull(row)?.name?.let(pick) }
    val drags = Modifier.dragsRows(list, edge, { held(it) }, { shows(it) }, { grab(it) }, { finger = it }) { drop(it) }
    LazyColumn(Modifier.fillMaxSize().then(drags), list) {
        itemsIndexed(shown.playlist) { row, video ->
            val line = MaterialTheme.colorScheme.primary
            val last = row == shown.playlist.lastIndex
            // a picked one is held to be dragged
            val hold = { if (video.name !in picked) pick(video.name) }
            Video(
                video,
                words,
                video.name in picked,
                Modifier.dropLine(line, above = gap == row, below = last && gap == row + 1),
                touch = { if (picked.isEmpty()) play(video.name) else pick(video.name) },
                hold = hold,
                point = { over -> if (over) pointed = video.name else if (pointed == video.name) pointed = null },
            )
        }
    }
    // only while the list was scrolled away from it, and not over a grip
    val away by remember(playing) {
        derivedStateOf {
            val rows = list.layoutInfo.visibleItemsInfo
            playing >= 0 && rows.isNotEmpty() && rows.none { it.index == playing }
        }
    }
    if (away && picked.isEmpty()) {
        GlyphButton(
            Glyphs.Target,
            words.goToPlaying,
            { scope.launch { list.goTo(playing) } },
            Modifier.align(Alignment.BottomEnd)
                .padding(Size.M)
                .background(MaterialTheme.colorScheme.surfaceContainerHighest, CircleShape),
            colour = Tone.Accent.colour(),
        )
    }
}

/**
 * A video of the playlist. Its grip shows while it is picked, and while a
 * pointer is over it, which it tells [point] of; a finger is over nothing.
 * The grip picks it as holding does: by a click, which the list hears of
 * first, and for who does not see it.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun Video(
    video: PlaylistVideo,
    words: Words,
    picked: Boolean,
    modifier: Modifier,
    touch: () -> Unit,
    hold: () -> Unit,
    point: (Boolean) -> Unit,
) {
    val ground = MaterialTheme.colorScheme.run { if (picked) secondaryContainer else surface }
    val pointer = remember { MutableInteractionSource() }
    val over by pointer.collectIsHoveredAsState()
    val tell by rememberUpdatedState(point)
    DisposableEffect(over) {
        tell(over)
        // a row that goes while the pointer is over it has it no more
        onDispose { if (over) tell(false) }
    }
    Row(
        modifier.fillMaxWidth()
            .background(ground)
            .hoverable(pointer)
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
        if (picked || over) {
            val grip = Modifier.size(Size.Glyph).semantics(mergeDescendants = true) {
                onClick(words.move) {
                    hold()
                    true
                }
            }
            Named(words.move) { Icon(Glyphs.Grip, words.move, grip, Tone.Muted.colour()) }
        }
    }
}

/** Where what is dragged lands. */
private fun Modifier.dropLine(colour: Color, above: Boolean, below: Boolean) = drawWithContent {
    drawContent()
    val thick = Size.XS.toPx()
    if (above) drawLine(colour, Offset.Zero, Offset(size.width, 0f), thick)
    if (below) drawLine(colour, Offset(0f, size.height), Offset(size.width, size.height), thick)
}
