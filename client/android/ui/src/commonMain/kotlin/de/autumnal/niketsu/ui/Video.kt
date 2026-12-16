package de.autumnal.niketsu.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import kotlin.time.Duration
import kotlin.time.Duration.Companion.milliseconds
import kotlinx.coroutines.delay

/** How often the player is asked how far it is. */
private val LOOK = 250.milliseconds

/** The picture, and the controls below it. */
@Composable
internal fun Video(shown: Shown, words: Words, asks: Asks, player: Player) {
    val playing = player.watched()
    Column {
        Picture(shown, words, asks, player, playing, Modifier.fillMaxWidth().aspectRatio(Size.PICTURE))
        if (playing != null) Controls(playing, words, player)
    }
}

/** The picture on the whole screen. A touch shows the controls, or hides them. */
@Composable
internal fun VideoAlone(shown: Shown, words: Words, asks: Asks, player: Player) {
    val playing = player.watched()
    var controls by rememberSaveable { mutableStateOf(false) }
    val touch = remember { MutableInteractionSource() }
    Box(Modifier.fillMaxSize().clickable(touch, indication = null) { controls = !controls }) {
        Picture(shown, words, asks, player, playing, Modifier.fillMaxSize())
        if (controls && playing != null) {
            CompositionLocalProvider(LocalContentColor provides OnPicture) {
                val below = Modifier.align(Alignment.BottomCenter).background(PictureShade)
                Controls(playing, words, player, below.safeDrawingPadding())
            }
        }
    }
}

@Composable
private fun Picture(
    shown: Shown,
    words: Words,
    asks: Asks,
    player: Player,
    playing: Playing?,
    modifier: Modifier,
) = Box(modifier.background(PictureGround), Alignment.Center) {
    player.Picture(Modifier.fillMaxSize())
    // once it streams there is nothing left to ask for
    if (shown.canStream && playing == null) {
        Button(asks::streamFromUser) { Text(words.streamFromUser) }
    }
}

@Composable
private fun Controls(playing: Playing, words: Words, player: Player, modifier: Modifier = Modifier) =
    Row(modifier.fillMaxWidth().padding(end = Size.L), verticalAlignment = Alignment.CenterVertically) {
        if (playing.paused) {
            IconButton(player::resume) { Icon(Glyphs.Play, words.resume) }
        } else {
            IconButton(player::pause) { Icon(Glyphs.Pause, words.pause) }
        }
        // where the finger is, while it drags
        var dragged by remember { mutableStateOf<Duration?>(null) }
        val position = dragged ?: playing.position
        val length = playing.length
        val of = length?.let { " / ${player.clock(it)}" }.orEmpty()
        if (length != null && length.isPositive()) {
            Slider(
                (position / length).toFloat().coerceIn(0f, 1f),
                { dragged = length * it.toDouble() },
                Modifier.weight(1f).semantics { contentDescription = words.position },
                onValueChangeFinished = {
                    dragged?.let(player::seek)
                    dragged = null
                },
            )
        }
        Text(
            player.clock(position) + of,
            Modifier.padding(start = Size.M),
            style = MaterialTheme.typography.labelMedium,
        )
    }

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
