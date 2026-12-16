package de.autumnal.niketsu.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.backhandler.BackHandler
import androidx.compose.ui.semantics.Role

/** All of niketsu: the join form, and the room behind it. */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun Niketsu(shown: Shown, words: Words, asks: Asks, player: Player) = Surface(Modifier.fillMaxSize()) {
    // asked for on start, unless niketsu joins by itself
    var joining by rememberSaveable { mutableStateOf(!shown.joinsOnStart) }
    BackHandler(joining) { joining = false }
    if (joining) {
        JoinRoom(
            shown.joinForm,
            words,
            join = {
                asks.joinRoom(it)
                joining = false
            },
            back = { joining = false },
        )
    } else {
        Room(shown, words, asks, player, join = { joining = true })
    }
}

/** Upright the video and the panes below it, sideways the video alone. */
@Composable
private fun Room(shown: Shown, words: Words, asks: Asks, player: Player, join: () -> Unit) =
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val video = shown.playing != null
        if (video && maxWidth > maxHeight) {
            VideoAlone(shown, words, asks, player)
            return@BoxWithConstraints
        }
        Column(Modifier.safeDrawingPadding()) {
            Heading(shown, words, asks, join)
            shown.roomFailure?.let {
                Toned(it, Modifier.padding(horizontal = Size.L).padding(bottom = Size.M), lines = 3)
            }
            if (video) Video(shown, words, asks, player)
            Panes(shown, words, asks)
        }
    }

@Composable
private fun Heading(shown: Shown, words: Words, asks: Asks, join: () -> Unit) = Row(
    Modifier.fillMaxWidth().padding(horizontal = Size.L),
    horizontalArrangement = Arrangement.spacedBy(Size.M),
    verticalAlignment = Alignment.CenterVertically,
) {
    Toned(shown.room, Modifier.weight(1f), MaterialTheme.typography.titleMedium)
    TextButton(join) { Text(words.joinRoom) }
    Row(
        Modifier.toggleable(shown.ready, role = Role.Switch) { asks.toggleReady() }
            .heightIn(min = Size.Touch),
        horizontalArrangement = Arrangement.spacedBy(Size.M),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(words.ready, style = MaterialTheme.typography.labelLarge)
        val on = SwitchDefaults.colors(
            checkedTrackColor = Tone.Good.colour(),
            checkedThumbColor = MaterialTheme.colorScheme.surface,
        )
        Switch(shown.ready, onCheckedChange = null, colors = on)
    }
}

private enum class Pane { Playlist, Chat, Users }

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Panes(shown: Shown, words: Words, asks: Asks) {
    var open by rememberSaveable { mutableStateOf(Pane.Playlist) }
    PrimaryTabRow(open.ordinal) {
        for (pane in Pane.entries) {
            val title = when (pane) {
                Pane.Playlist -> "${words.playlist} ${shown.playlist.size}"
                Pane.Chat -> words.chat
                Pane.Users -> "${words.users} ${shown.users.size}"
            }
            Tab(
                pane == open,
                onClick = { open = pane },
                text = { Text(title, maxLines = 1) },
                unselectedContentColor = Tone.Muted.colour(),
            )
        }
    }
    when (open) {
        Pane.Playlist -> Playlist(shown, words, asks)
        Pane.Chat -> Chat(shown.chat, words, asks)
        Pane.Users -> Users(shown.users)
    }
}
