package de.autumnal.niketsu.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextAlign
import kotlin.time.Duration.Companion.milliseconds
import kotlinx.coroutines.delay

/** How often the player is asked how it plays: its user looks at the answer. */
private val LOOK = 100.milliseconds

/** How the video plays: for everyone in the room, and for this user alone. */
@Composable
internal fun Playback(shown: Shown, words: Words, asks: Asks, player: Player, modifier: Modifier) =
    Surface(modifier.fillMaxWidth(), color = MaterialTheme.colorScheme.surfaceVariant) {
        val now by produceState(player.playing()?.speed to player.tracks(), player) {
            while (true) {
                delay(LOOK)
                value = player.playing()?.speed to player.tracks()
            }
        }
        val (speed, tracks) = now
        Column(Modifier.verticalScroll(rememberScrollState()).padding(vertical = Size.M)) {
            Heading(words.forTheRoom)
            Label(words.speed)
            Row(
                Modifier.padding(horizontal = Size.L, vertical = Size.S).selectableGroup(),
                Arrangement.spacedBy(Size.S),
            ) {
                for (choice in words.speeds) {
                    Chip(choice, choice.speed == speed, Modifier.weight(1f)) {
                        player.setSpeed(choice.speed)
                    }
                }
            }
            Switched(
                words.shareVideo,
                shown.sharing,
                Modifier.fillMaxWidth().padding(start = Size.L, end = Size.M),
                // sharing can always be stopped
                enabled = shown.sharing || shown.canShare,
                toggle = asks::toggleSharing,
            )
            HorizontalDivider(Modifier.padding(horizontal = Size.L, vertical = Size.M))
            Heading(words.onlyForYou)
            val (audio, subtitles) = tracks.partition { it.kind == TrackKind.Audio }
            if (audio.isNotEmpty()) {
                Label(words.audio)
                Choices(audio, player)
            }
            Label(words.subtitles)
            Choice(words.noSubtitles, subtitles.none { it.chosen }) {
                player.choose(TrackKind.Subtitle, null)
            }
            Choices(subtitles, player)
        }
    }

@Composable
private fun Heading(text: String) = Text(
    text,
    Modifier.padding(horizontal = Size.L, vertical = Size.S),
    style = MaterialTheme.typography.titleSmall,
)

@Composable
private fun Label(text: String) = Toned(
    Said(text, Tone.Muted),
    Modifier.padding(start = Size.L, top = Size.S, end = Size.L),
    MaterialTheme.typography.labelMedium,
)

@Composable
private fun Chip(speed: Speed, chosen: Boolean, modifier: Modifier, choose: () -> Unit) {
    val colours = MaterialTheme.colorScheme
    Surface(
        modifier.selectable(chosen, role = Role.RadioButton, onClick = choose),
        RoundedCornerShape(Size.Round),
        color = if (chosen) colours.primary else colours.surfaceContainerHighest,
        contentColor = if (chosen) colours.onPrimary else colours.onSurface,
    ) {
        Text(
            speed.name,
            Modifier.padding(vertical = Size.M + Size.S),
            style = MaterialTheme.typography.labelMedium,
            textAlign = TextAlign.Center,
            maxLines = 1,
        )
    }
}

@Composable
private fun Choices(tracks: List<Track>, player: Player) {
    for (track in tracks) Choice(track.name, track.chosen) { player.choose(track.kind, track.id) }
}

@Composable
private fun Choice(name: String, chosen: Boolean, choose: () -> Unit) = Row(
    Modifier.fillMaxWidth()
        .selectable(chosen, role = Role.RadioButton, onClick = choose)
        .heightIn(min = Size.Row)
        .padding(horizontal = Size.L),
    Arrangement.spacedBy(Size.M),
    Alignment.CenterVertically,
) {
    val tone = if (chosen) Tone.Accent else Tone.Normal
    Toned(Said(name, tone), Modifier.weight(1f))
    if (chosen) Icon(Glyphs.Check, null, tint = tone.colour())
}
