package de.autumnal.niketsu.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.foundation.layout.width
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.backhandler.BackHandler
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.coerceAtLeast
import androidx.compose.ui.unit.min

/** A page, the one behind it being the one that is gone back to. */
internal enum class Page { Room, Menu, JoinRoom, Library, Themes, Settings, Help, Add }

/** All of niketsu: the room, or the form to join one, and what is behind the menu. */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun Niketsu(shown: Shown, words: Words, asks: Asks, player: Player, display: Display, look: Look) =
    Surface(Modifier.fillMaxSize()) {
        var page by rememberSaveable { mutableStateOf(Page.Room) }
        // what is opened below the video still is after another page
        var pane by rememberSaveable { mutableStateOf(Pane.Chat) }
        // the time span of the recently added videos stays as it was picked
        var timespan by rememberSaveable { mutableStateOf(words.usualTimespan) }
        val light = MaterialTheme.colorScheme.surface.luminance() > 0.5f
        LaunchedEffect(light) { display.ground(light) }
        // the settings are also one touch from the form, and lead back to it
        var settingsFrom by rememberSaveable { mutableStateOf(Page.Menu) }
        // what is typed into the form stays while another page is open
        val forms = rememberSaveableStateHolder()
        val back = {
            page = when (page) {
                Page.Settings -> settingsFrom
                Page.Room, Page.Menu, Page.Add -> Page.Room
                else -> Page.Menu
            }
        }
        BackHandler(page != Page.Room) { back() }
        when (if (display.small) Page.Room else page) {
            Page.Menu -> Menu(shown, words, look, {
                settingsFrom = Page.Menu
                page = it
            }, back)
            Page.Library -> Library(shown, words, asks, back)
            Page.Themes -> Themes(words, look, back)
            Page.Settings -> Settings(shown, words, asks, look, back)
            Page.Help -> Help(words, back)
            Page.Add -> Add(shown, words, asks, timespan, { timespan = it }, back)
            Page.JoinRoom -> Column(Modifier.safeDrawingPadding()) {
                PageBar(words.joinRoom, words, back)
                JoinRoom(shown.joinForm, words) {
                    asks.joinRoom(it)
                    page = Page.Room
                }
            }
            // a video goes on to play when its room is lost
            Page.Room -> if (shown.inRoom || shown.playing != null) {
                Room(
                    shown,
                    words,
                    asks,
                    player,
                    display,
                    pane,
                    show = { pane = it },
                    joinRoom = { page = Page.JoinRoom },
                    add = { page = Page.Add },
                    menu = { page = Page.Menu },
                )
            } else {
                // a form that core fills anew is another one
                forms.SaveableStateProvider(shown.joinForm.toString()) {
                    val settings = {
                        settingsFrom = Page.Room
                        page = Page.Settings
                    }
                    NoRoom(shown, words, asks, settings) { page = Page.Menu }
                }
            }
        }
    }

/** The program's name, and the dots the menu is behind. */
@Composable
private fun NameBar(words: Words, menu: () -> Unit) = Row(
    Modifier.fillMaxWidth().padding(start = Size.L),
    Arrangement.SpaceBetween,
    Alignment.CenterVertically,
) {
    val style = MaterialTheme.typography.titleMedium
    Text(words.niketsu, style = style, fontWeight = FontWeight.Bold)
    GlyphButton(Glyphs.More, words.menu, menu)
}

/** What a page is about, and the way back. */
@Composable
internal fun PageBar(title: String, words: Words, back: () -> Unit) =
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        GlyphButton(Glyphs.Back, words.back, back)
        Text(title, style = MaterialTheme.typography.titleMedium)
    }

/** Why the user is in no room, and the way into one. */
@Composable
private fun NoRoom(shown: Shown, words: Words, asks: Asks, settings: () -> Unit, menu: () -> Unit) =
    Column(Modifier.safeDrawingPadding()) {
        NameBar(words, menu)
        JoinRoom(
            shown.joinForm,
            words,
            shown.joining,
            heading = {
                Toned(shown.room, style = MaterialTheme.typography.titleLarge)
                shown.roomFailure?.let { Toned(it, lines = 5) }
            },
            // the relay, which a room is reached through, is set there
            below = { TextButton(settings, Modifier.fillMaxWidth()) { Text(words.settings) } },
            join = asks::joinRoom,
        )
    }

/** What lies below the video. The chat does while nothing else is opened. */
private enum class Pane { Chat, Playlist, Users, Playback }

@OptIn(ExperimentalComposeUiApi::class)
@Composable
private fun Room(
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
    BackHandler(alone) { fill(false) }
    BackHandler(pane != Pane.Chat) { show(Pane.Chat) }

    val open = { to: Pane -> show(if (pane == to) Pane.Chat else to) }
    val below = @Composable { modifier: Modifier, opened: Pane ->
        when (opened) {
            Pane.Chat -> Chat(shown.chat, words, asks, modifier)
            Pane.Playlist -> Playlist(shown, words, asks, add, modifier)
            Pane.Users -> Users(shown.users, modifier)
            Pane.Playback -> Playback(shown, words, asks, player, modifier)
        }
    }
    val room = @Composable {
        RoomRow(shown, words, asks) { if (shown.inRoom) open(Pane.Users) else joinRoom() }
    }
    val wide = !alone && maxWidth >= Size.Wide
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
                        val playback = { open(Pane.Playback) }
                        Video(shown, words, asks, player, alone, display.small, fill, playback, size.then(placed))
                    }
                    if (wide) {
                        room()
                        below(Modifier.weight(1f), if (pane == Pane.Chat) Pane.Playlist else pane)
                    } else if (!alone) {
                        if (!typing) {
                            NowPlaying(shown, words, pane == Pane.Playlist) { open(Pane.Playlist) }
                            if (pane == Pane.Chat || pane == Pane.Users) room()
                        }
                        below(Modifier.weight(1f), pane)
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

/** The playing video, which its playlist opens from. */
@Composable
private fun NowPlaying(shown: Shown, words: Words, opened: Boolean, open: () -> Unit) = Row(
    Modifier.fillMaxWidth()
        .background(MaterialTheme.colorScheme.surfaceVariant)
        .clickable(onClickLabel = words.playlist, onClick = open)
        .heightIn(min = Size.Touch)
        .padding(start = Size.L, end = Size.M),
    Arrangement.spacedBy(Size.M),
    Alignment.CenterVertically,
) {
    Text(
        shown.playing ?: words.playlist,
        Modifier.weight(1f),
        style = MaterialTheme.typography.titleSmall,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
    )
    Toned(Said(shown.playlistPlace, Tone.Muted), style = MaterialTheme.typography.labelMedium)
    Icon(if (opened) Glyphs.Down else Glyphs.Up, null, tint = Tone.Muted.colour())
}

/** The room, who it waits for, and whether the user is ready. */
@Composable
private fun RoomRow(shown: Shown, words: Words, asks: Asks, open: () -> Unit) = Column {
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
        ReadySwitch(shown.ready, words, asks)
    }
    HorizontalDivider()
}
