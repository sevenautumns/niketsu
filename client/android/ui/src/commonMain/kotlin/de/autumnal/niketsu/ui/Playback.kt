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
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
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
                    Chip(choice.name, choice.speed == speed, Modifier.weight(1f)) {
                        player.setSpeed(choice.speed)
                    }
                }
            }
            if (shown.offers(Action.ShareVideo)) Switched(
                words.shareVideo,
                shown.sharing,
                Modifier.fillMaxWidth().padding(start = Size.L, end = Size.M),
                // sharing can always be stopped
                enabled = shown.sharing || shown.canShare,
                toggle = asks::toggleSharing,
            )
            // a player that tells of no track, as a page's, has nothing to choose
            if (tracks.isNotEmpty()) {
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
    }

@Composable
private fun Label(text: String) = Toned(
    Said(text, Tone.Muted),
    Modifier.padding(start = Size.L, top = Size.S, end = Size.L),
    MaterialTheme.typography.labelMedium,
)

@Composable
private fun Choices(tracks: List<Track>, player: Player) {
    for (track in tracks) Choice(track.name, track.chosen) { player.choose(track.kind, track.id) }
}

/** One of several, of which one is chosen. What stands [before] its name is the caller's. */
@Composable
internal fun Choice(
    name: String,
    chosen: Boolean,
    before: @Composable () -> Unit = {},
    choose: () -> Unit,
) = Row(
    Modifier.fillMaxWidth()
        .selectable(chosen, role = Role.RadioButton, onClick = choose)
        .heightIn(min = Size.Row)
        .padding(horizontal = Size.L),
    Arrangement.spacedBy(Size.M),
    Alignment.CenterVertically,
) {
    val tone = if (chosen) Tone.Accent else Tone.Normal
    before()
    Toned(Said(name, tone), Modifier.weight(1f))
    if (chosen) Icon(Glyphs.Check, null, tint = tone.colour())
}
