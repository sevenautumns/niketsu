package de.autumnal.niketsu.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.backhandler.BackHandler
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.coerceAtLeast
import androidx.compose.ui.unit.min

/** What lies below the room's bar. The chat does until another is chosen. */
internal enum class Pane { Chat, Playlist, Users }

/**
 * The room: the video, the row below it, the room's bar and what it chose.
 * Whether the [options] of the playback are open is apart from the [pane]
 * chosen: they lie in its place for a while.
 */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
internal fun Room(
    shown: Shown,
    words: Words,
    asks: Asks,
    player: Player,
    display: Display,
    pane: Pane,
    options: Boolean,
    show: (Pane) -> Unit,
    open: (options: Boolean) -> Unit,
    joinRoom: () -> Unit,
    add: () -> Unit,
    menu: () -> Unit,
) = BoxWithConstraints(Modifier.fillMaxSize()) {
    var filled by remember { mutableStateOf(false) }
    // a phone held sideways has no room for anything but the video
    val low = maxWidth > maxHeight && maxHeight < Size.Low
    val alone = shown.playing != null && (filled || low || display.small)
    val phone = min(maxWidth, maxHeight) < Size.Phone
    val fill = { on: Boolean ->
        filled = on
        if (phone) display.turn(sideways = on)
    }
    LaunchedEffect(alone) { display.bars(shown = !alone) }
    // the user's own doing, which a window that is merely low is not
    val whole = shown.playing != null && filled
    LaunchedEffect(whole) { display.fill(whole) }
    BackHandler(alone) { fill(false) }

    val wide = !alone && maxWidth >= Size.Wide
    // A wide screen has the playlist below the video, always, and the chat or
    // the users beside it: the playlist chosen on a narrow one is the chat
    // there, and the playlist again once it is narrow.
    val chosen = if (wide && pane == Pane.Playlist) Pane.Chat else pane
    // the options close first, then the chat is what lies there
    BackHandler(options || (!alone && chosen != Pane.Chat)) {
        if (options) open(false) else show(Pane.Chat)
    }
    // the same button opens the options of the playback and closes them
    val playback = { open(!options) }
    val below = @Composable { modifier: Modifier, opened: Pane ->
        when (opened) {
            Pane.Chat -> Chat(shown.chat, words, asks, modifier)
            Pane.Playlist -> Playlist(shown, words, asks, add, modifier)
            Pane.Users -> Users(shown.users, modifier)
        }
    }
    // narrow, the options lie where the chosen one did, and no glyph is marked meanwhile
    val marked = chosen.takeUnless { options && !wide }
    val bar = @Composable { panes: List<Pane> -> RoomBar(shown, words, joinRoom) { Tabs(words, panes, marked, show) } }
    // The video is at one place of this tree, whatever lies around it: where
    // it came to another, Android would make its surface anew, and mpv begin
    // to draw all over again.
    BoxWithConstraints(if (alone) Modifier else Modifier.safeDrawingPadding()) {
        // a keyboard leaves room for the picture and what is written
        val typing = !wide && WindowInsets.ime.getBottom(LocalDensity.current) > 0
        val size = when {
            alone -> Modifier.fillMaxSize()
            wide -> {
                val height = min(maxWidth * Size.VIDEO_SIDE / Size.PICTURE, maxHeight * Size.VIDEO_HEIGHT)
                Modifier.fillMaxWidth().height(height)
            }
            else -> Modifier.fillMaxWidth().height(pictureHeight(maxWidth, maxHeight, typing))
        }
        Column {
            if (!alone) NameBar(words, menu)
            Row(Modifier.weight(1f)) {
                Column(Modifier.weight(if (wide) Size.VIDEO_SIDE else 1f)) {
                    if (shown.playing != null) {
                        val placed = Modifier.onGloballyPositioned { display.picture(it.boundsInWindow()) }
                        // alone and not filled by the user: the window is low, and the menu is reached from here
                        val menuHere = menu.takeIf { alone && !filled }
                        Video(shown, words, asks, player, alone, display.small, fill, playback, menuHere, size.then(placed))
                    }
                    if (!alone) {
                        if (!typing) {
                            VideoRow(shown, words, asks, playback.takeIf { shown.playing != null })
                            if (!wide) bar(listOf(Pane.Chat, Pane.Playlist, Pane.Users))
                        }
                        val rest = Modifier.weight(1f)
                        if (options) Playback(shown, words, asks, player, rest)
                        else below(rest, if (wide) Pane.Playlist else chosen)
                    }
                }
                if (wide) {
                    VerticalDivider()
                    // the room's bar stands over what tells of the room
                    Column(Modifier.weight(1f - Size.VIDEO_SIDE)) {
                        bar(listOf(Pane.Chat, Pane.Users))
                        below(Modifier.weight(1f), chosen)
                    }
                } else if (alone && options && !display.small) {
                    Playback(shown, words, asks, player, Modifier.fillMaxHeight().width(Size.Form))
                }
            }
        }
    }
}

/**
 * As wide as the screen is, unless too little is left for the chat then: the
 * bars are the program's name, the video's row, the room's bar and the line a
 * message is written in, and while a keyboard is open the first and the last.
 */
private fun pictureHeight(width: Dp, height: Dp, typing: Boolean): Dp {
    val bars = Size.Touch * if (typing) 2 else 4
    val left = (height - bars - Size.LeastChat).coerceAtLeast(Size.LeastPicture)
    return min(width / Size.PICTURE, left)
}

/**
 * The name of the playing video, and at its end whether the user is ready;
 * before that the way to the options of the [playback], while a video plays.
 */
@Composable
private fun VideoRow(shown: Shown, words: Words, asks: Asks, playback: (() -> Unit)?) = Row(
    Modifier.fillMaxWidth()
        .background(MaterialTheme.colorScheme.surfaceVariant)
        .heightIn(min = Size.Touch)
        .padding(start = Size.L, end = Size.M),
    Arrangement.spacedBy(Size.M),
    Alignment.CenterVertically,
) {
    Text(
        shown.playing.orEmpty(),
        Modifier.weight(1f),
        style = MaterialTheme.typography.titleSmall,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
    )
    playback?.let { GlyphButton(Glyphs.Tune, words.playback, it) }
    ReadySwitch(shown.ready, words, asks)
}

/**
 * The room, with "Sharing" beside it, and below who it waits for or why there
 * is none; at its end the way into one while there is none, and the [tabs].
 * The words answer no touch.
 */
@Composable
private fun RoomBar(shown: Shown, words: Words, joinRoom: () -> Unit, tabs: @Composable () -> Unit) = Column {
    Row(
        Modifier.padding(end = Size.S),
        Arrangement.spacedBy(Size.S),
        Alignment.CenterVertically,
    ) {
        Column(
            Modifier.weight(1f)
                .heightIn(min = Size.Touch)
                .padding(start = Size.L, top = Size.S, bottom = Size.S),
            Arrangement.Center,
        ) {
            Row(horizontalArrangement = Arrangement.spacedBy(Size.M)) {
                val style = MaterialTheme.typography.labelLarge
                Toned(shown.room, Modifier.weight(1f, fill = false), style)
                shown.sharingNote?.let { Toned(it, style = style) }
            }
            val note = if (shown.inRoom) shown.roomNote else shown.roomFailure
            note?.let { Toned(it, style = MaterialTheme.typography.labelMedium, lines = 3) }
        }
        if (!shown.inRoom) TextButton(joinRoom) { Text(words.joinRoom) }
        tabs()
    }
    HorizontalDivider()
}

/** What can lie below the room's bar, each a glyph that says its name to who does not see it. */
@Composable
private fun Tabs(words: Words, panes: List<Pane>, chosen: Pane?, choose: (Pane) -> Unit) =
    Row(Modifier.selectableGroup()) {
        for (tab in panes) {
            val (glyph, name) = when (tab) {
                Pane.Chat -> Glyphs.Chat to words.chat
                Pane.Playlist -> Glyphs.List to words.playlist
                Pane.Users -> Glyphs.Users to words.users
            }
            val on = tab == chosen
            val touch = Modifier.size(Size.Touch).clip(CircleShape).selectable(on, role = Role.Tab) { choose(tab) }
            Named(name) {
                Box(touch, Alignment.Center) {
                    val ground = MaterialTheme.colorScheme.secondaryContainer
                    if (on) Box(Modifier.size(Size.XL).background(ground, CircleShape))
                    Icon(glyph, name, Modifier.size(Size.Glyph), (if (on) Tone.Accent else Tone.Muted).colour())
                }
            }
        }
    }
