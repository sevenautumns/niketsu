package de.autumnal.niketsu.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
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

/** What lies below the video. The chat does until another is chosen. */
internal enum class Pane { Chat, Playlist, Users, Playback }

@OptIn(ExperimentalComposeUiApi::class)
@Composable
internal fun Room(
    shown: Shown,
    words: Words,
    asks: Asks,
    player: Player,
    display: Display,
    pane: Pane,
    show: (Pane) -> Unit,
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
    // a wide screen has the chat beside the video, and the playlist in its place below
    val first = if (wide) Pane.Playlist else Pane.Chat
    val lies = if (pane == Pane.Chat) first else pane
    BackHandler(lies != first) { show(Pane.Chat) }
    // the same button opens the options of the playback and closes them
    val playback = { show(if (pane == Pane.Playback) Pane.Chat else Pane.Playback) }
    val below = @Composable { modifier: Modifier, opened: Pane ->
        when (opened) {
            Pane.Chat -> Chat(shown.chat, words, asks, modifier)
            Pane.Playlist -> Playlist(shown, words, asks, add, modifier)
            Pane.Users -> Users(shown.users, modifier)
            Pane.Playback -> Playback(shown, words, asks, player, modifier)
        }
    }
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
                            NowPlaying(shown.playing) { Tabs(words, chat = !wide, lies, show) }
                            RoomRow(shown, words, asks, playback.takeIf { shown.playing != null }) {
                                if (shown.inRoom) show(Pane.Users) else joinRoom()
                            }
                        }
                        below(Modifier.weight(1f), lies)
                    }
                }
                if (wide) {
                    VerticalDivider()
                    below(Modifier.weight(1f - Size.VIDEO_SIDE), Pane.Chat)
                } else if (alone && pane == Pane.Playback && !display.small) {
                    below(Modifier.fillMaxHeight().width(Size.Form), pane)
                }
            }
        }
    }
}

/** As wide as the screen is, unless too little is left for the chat then. */
private fun pictureHeight(width: Dp, height: Dp, typing: Boolean): Dp {
    val bars = Size.Touch * if (typing) 2 else 4
    val left = (height - bars - Size.LeastChat).coerceAtLeast(Size.LeastPicture)
    return min(width / Size.PICTURE, left)
}

/** The name of the playing video, and at its [end] the choice of what lies below it. */
@Composable
private fun NowPlaying(name: String?, end: @Composable () -> Unit) = Row(
    Modifier.fillMaxWidth()
        .background(MaterialTheme.colorScheme.surfaceVariant)
        .heightIn(min = Size.Touch)
        .padding(start = Size.L, end = Size.S),
    verticalAlignment = Alignment.CenterVertically,
) {
    Text(
        name.orEmpty(),
        Modifier.weight(1f).padding(end = Size.M),
        style = MaterialTheme.typography.titleSmall,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
    )
    end()
}

/**
 * What can lie below the video, each a glyph that says its name to who does
 * not see it. The [chat] is not among them where it has a place of its own.
 */
@Composable
private fun Tabs(words: Words, chat: Boolean, chosen: Pane, choose: (Pane) -> Unit) =
    Row(Modifier.selectableGroup()) {
        val tabs = listOfNotNull(
            Triple(Pane.Chat, Glyphs.Chat, words.chat).takeIf { chat },
            Triple(Pane.Playlist, Glyphs.List, words.playlist),
            Triple(Pane.Users, Glyphs.Users, words.users),
        )
        for ((tab, glyph, name) in tabs) {
            val on = tab == chosen
            val touch = Modifier.size(Size.Touch).clip(CircleShape).selectable(on, role = Role.Tab) { choose(tab) }
            Box(touch, Alignment.Center) {
                val ground = MaterialTheme.colorScheme.secondaryContainer
                if (on) Box(Modifier.size(Size.XL).background(ground, CircleShape))
                Icon(glyph, name, Modifier.size(Size.Glyph), (if (on) Tone.Accent else Tone.Muted).colour())
            }
        }
    }

/**
 * The room, who it waits for, and whether the user is ready; before that the
 * way to the options of the [playback], while a video plays.
 */
@Composable
private fun RoomRow(shown: Shown, words: Words, asks: Asks, playback: (() -> Unit)?, open: () -> Unit) = Column {
    Row(
        Modifier.padding(end = Size.M),
        Arrangement.spacedBy(Size.M),
        Alignment.CenterVertically,
    ) {
        val opens = if (shown.inRoom) words.users else words.joinRoom
        Column(
            Modifier.weight(1f)
                .clickable(onClickLabel = opens, onClick = open)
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
        playback?.let { GlyphButton(Glyphs.Tune, words.playback, it) }
        ReadySwitch(shown.ready, words, asks)
    }
    HorizontalDivider()
}
