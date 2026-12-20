package de.autumnal.niketsu.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import kotlin.time.Clock
import kotlin.time.Duration
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.seconds
import kotlin.time.ExperimentalTime
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/** How often the player is asked how far it is. */
private val LOOK = 250.milliseconds

/** How long the controls stay while the video plays and nobody touches them. */
private val CONTROLS_STAY = 3.seconds

/** How long a line is said over the video, and one of something that went wrong. */
private val LINE_STAYS = 5.seconds
private val PROBLEM_STAYS = 10.seconds

/**
 * How near the player has to be to where the handle was let go, for the handle
 * to show the player's position again, and how long that is waited for.
 */
private val THERE = 1.seconds
private val SEEK_WAITS = 3.seconds

/** How many lines are said over the video at once. */
private const val LINES_OVER = 3

/**
 * The picture, with the controls on it after a touch. Where it is [alone] on
 * the screen it has those of the room as well, and says what happens there;
 * the [menu] as well, where the window is too low for anything else. In a
 * [small] window it is the picture and no more.
 */
@Composable
internal fun Video(
    shown: Shown,
    words: Words,
    asks: Asks,
    player: Player,
    alone: Boolean,
    small: Boolean,
    fill: (Boolean) -> Unit,
    openPlayback: () -> Unit,
    menu: (() -> Unit)?,
    modifier: Modifier,
) = PictureTheme {
    val playing = player.watched()
    var controls by rememberSaveable { mutableStateOf(false) }
    // counts what is done with the controls: each time they stay anew
    var used by remember { mutableStateOf(0) }
    // where it fills the screen the video is all that is to be seen
    LaunchedEffect(alone) { if (alone) controls = false }
    LaunchedEffect(controls, used, alone, playing?.paused) {
        if (controls && (alone || playing?.paused == false)) {
            delay(CONTROLS_STAY)
            controls = false
        }
    }
    val touch = remember { MutableInteractionSource() }
    val toggles = Modifier.clickable(touch, indication = null, onClickLabel = words.playback) {
        controls = !controls
    }
    CompositionLocalProvider(LocalContentColor provides OnPicture) {
        Box(modifier.background(PictureGround).then(toggles), Alignment.Center) {
            player.Picture(Modifier.fillMaxSize())
            if (small) return@Box
            if (controls) {
                Box(Modifier.fillMaxSize().background(PictureShade))
                val place = if (alone) Modifier.clearOfCorners() else Modifier
                Box(place.fillMaxSize()) {
                    Controls(shown, words, asks, player, playing, alone, fill, openPlayback, menu) { used++ }
                }
            }
            // once it streams there is nothing left to ask for
            if (shown.canStream && playing == null) {
                Button(asks::streamFromUser) { Text(words.streamFromUser) }
            }
            if (alone) {
                val above = if (controls) Size.Touch + Size.M else Size.M
                val place = Modifier.align(Alignment.BottomStart).clearOfCorners()
                Told(shown, place.padding(bottom = above))
            }
        }
    }
}

/** What stands at the edges of a whole screen keeps out of its round corners, which no inset tells of. */
@Composable
private fun Modifier.clearOfCorners() =
    windowInsetsPadding(WindowInsets.safeDrawing.union(WindowInsets(Size.XL, Size.M, Size.XL, Size.M)))

@Composable
private fun BoxScope.Controls(
    shown: Shown,
    words: Words,
    asks: Asks,
    player: Player,
    playing: Playing?,
    alone: Boolean,
    fill: (Boolean) -> Unit,
    openPlayback: () -> Unit,
    menu: (() -> Unit)?,
    use: () -> Unit,
) {
    Row(Modifier.align(Alignment.TopCenter).fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        if (alone) {
            Column(Modifier.weight(1f).padding(horizontal = Size.L)) {
                val style = MaterialTheme.typography.titleSmall
                Text(shown.playing.orEmpty(), style = style, maxLines = 1, overflow = TextOverflow.Ellipsis)
                val waits = shown.roomNote.takeIf { it.tone == Tone.Warning }
                waits?.let { Toned(it, style = MaterialTheme.typography.labelMedium) }
            }
        } else {
            Spacer(Modifier.weight(1f))
        }
        val speed = words.speeds.find { it.speed == playing?.speed }
        if (speed != null && speed.speed != 1.0) {
            Toned(Said(speed.name, Tone.Accent), style = MaterialTheme.typography.labelLarge)
        }
        // what is the room's stands at the top; with things around the video, the video's row has both
        if (alone) {
            ReadySwitch(shown.ready, words, asks, Modifier.padding(horizontal = Size.M))
            if (playing != null) GlyphButton(Glyphs.Tune, words.playback, openPlayback)
        }
        menu?.let { GlyphButton(Glyphs.More, words.menu, it) }
    }
    if (playing != null) {
        Row(
            Modifier.align(Alignment.Center),
            Arrangement.spacedBy(if (alone) Size.XL * 2 else Size.XL),
            Alignment.CenterVertically,
        ) {
            val skip = { by: Duration ->
                use()
                val to = (playing.position + by).coerceAtLeast(Duration.ZERO)
                player.seek(playing.length?.let(to::coerceAtMost) ?: to)
            }
            Skip(Glyphs.SkipBack, words.skipBack, words.skip) { skip(-words.skip) }
            if (playing.paused) {
                GlyphButton(Glyphs.Play, words.resume, player::resume, size = Size.XL)
            } else {
                GlyphButton(Glyphs.Pause, words.pause, player::pause, size = Size.XL)
            }
            Skip(Glyphs.SkipForward, words.skipForward, words.skip) { skip(words.skip) }
        }
    }
    Row(
        Modifier.align(Alignment.BottomCenter).fillMaxWidth().padding(start = Size.L),
        Arrangement.spacedBy(Size.M),
        Alignment.CenterVertically,
    ) {
        if (playing != null) Position(playing, words, player, Modifier.weight(1f), use)
        else Spacer(Modifier.weight(1f))
        // the same corner fills the screen and gives it back; a low window stays low, and has the menu
        if (!alone) GlyphButton(Glyphs.Full, words.fullScreen, { fill(true) })
        else if (menu == null) GlyphButton(Glyphs.LeaveFull, words.leaveFullScreen, { fill(false) })
        else Spacer(Modifier.width(Size.M))
    }
}

/** Its glyph goes round the seconds it skips. */
@Composable
private fun Skip(glyph: ImageVector, name: String, by: Duration, press: () -> Unit) =
    Box(contentAlignment = Alignment.Center) {
        GlyphButton(glyph, name, press, size = Size.XL)
        Text(
            by.inWholeSeconds.toString(),
            Modifier.clearAndSetSemantics {},
            style = MaterialTheme.typography.labelSmall,
            fontWeight = FontWeight.Bold,
        )
    }

/** How far the video is, and where it goes when that is dragged. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Position(
    playing: Playing,
    words: Words,
    player: Player,
    modifier: Modifier,
    use: () -> Unit,
) = Row(modifier, Arrangement.spacedBy(Size.M), Alignment.CenterVertically) {
    val time = MaterialTheme.typography.labelMedium
    // where the finger is, while it drags
    var dragged by remember { mutableStateOf<Duration?>(null) }
    // where it let go, until the player is there: it is asked only now and then
    var sent by remember { mutableStateOf<Duration?>(null) }
    val now by rememberUpdatedState(playing.position)
    LaunchedEffect(sent) {
        val target = sent ?: return@LaunchedEffect
        launch {
            delay(SEEK_WAITS)
            sent = null
        }
        snapshotFlow { now }.first { (it - target).absoluteValue < THERE }
        sent = null
    }
    val position = dragged ?: sent ?: playing.position
    Text(player.clock(position), style = time)
    val length = playing.length
    if (length != null && length.isPositive()) {
        val colours = SliderDefaults.colors(inactiveTrackColor = OnPicture.faded())
        Slider(
            (position / length).toFloat().coerceIn(0f, 1f),
            {
                use()
                dragged = length * it.toDouble()
            },
            Modifier.weight(1f).semantics { contentDescription = words.position },
            onValueChangeFinished = {
                dragged?.let {
                    player.seek(it)
                    sent = it
                }
                dragged = null
            },
            thumb = {
                Box(Modifier.size(Size.Thumb).background(MaterialTheme.colorScheme.primary, CircleShape))
            },
            track = {
                SliderDefaults.Track(
                    it,
                    Modifier.height(Size.Track),
                    colors = colours,
                    drawStopIndicator = null,
                    thumbTrackGapSize = Size.None,
                )
            },
        )
        Text(player.clock(length), style = time)
    }
}

/**
 * What is said over a video that is alone on the screen: what another user
 * did to it and what went wrong, each for a while, and that the room is lost
 * for as long as it is.
 */
@Composable
private fun Told(shown: Shown, modifier: Modifier) = Column(
    modifier.widthIn(max = Size.Form),
    Arrangement.spacedBy(Size.S),
) {
    for (line in shown.chat.filter { it.overVideo }.takeLast(LINES_OVER)) key(line) { Fading(line) }
    if (!shown.inRoom) shown.roomFailure?.let { why ->
        Note {
            Toned(shown.room, style = MaterialTheme.typography.titleSmall)
            Toned(why, lines = 3)
        }
    }
}

@OptIn(ExperimentalTime::class)
@Composable
private fun Fading(line: ChatLine) {
    val stays = if (line.tone == Tone.Muted) LINE_STAYS else PROBLEM_STAYS
    val left = remember { line.written + stays - Clock.System.now() }
    var there by remember { mutableStateOf(left.isPositive()) }
    LaunchedEffect(Unit) {
        delay(left)
        there = false
    }
    AnimatedVisibility(there, enter = fadeIn(), exit = fadeOut()) {
        val tone = if (line.tone == Tone.Muted) Tone.Normal else line.tone
        Note { Toned(Said(line.text, tone), lines = 2) }
    }
}

@Composable
private fun Note(content: @Composable () -> Unit) = Column(
    Modifier.clip(RoundedCornerShape(Size.Round))
        .background(PictureNote)
        .padding(horizontal = Size.M, vertical = Size.S),
) { content() }

@Composable
private fun Player.watched(): Playing? {
    val playing by produceState(playing(), this) {
        while (true) {
            delay(LOOK)
            value = playing()
        }
    }
    return playing
}
