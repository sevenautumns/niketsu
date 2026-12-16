package de.autumnal.niketsu.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier

/** The videos of the room. A touch picks one, and what can be done to it shows. */
@Composable
internal fun Playlist(shown: Shown, words: Words, asks: Asks) = Column {
    var touched by rememberSaveable { mutableStateOf<String?>(null) }
    // a video that is gone is picked no more
    val picked = touched.takeIf { name -> shown.playlist.any { it.name == name } }

    shown.playlistNote?.let {
        Toned(it, Modifier.padding(horizontal = Size.L, vertical = Size.M))
    }
    val list = rememberLazyListState()
    LaunchedEffect(shown.playing) {
        val row = shown.playlist.indexOfFirst { it.playing }
        if (row >= 0) list.goTo(row)
    }
    LazyColumn(Modifier.weight(1f), list) {
        items(shown.playlist) { video ->
            Video(video, words, video.name == picked) {
                touched = video.name.takeIf { it != picked }
            }
        }
    }
    if (picked != null) {
        Row(Modifier.padding(horizontal = Size.M)) {
            TextButton({ asks.play(picked) }) { Text(words.play) }
            TextButton(
                { asks.remove(picked) },
                colors = ButtonDefaults.textButtonColors(contentColor = Tone.Error.colour()),
            ) {
                Text(words.remove)
            }
        }
    }
}

@Composable
private fun Video(video: PlaylistVideo, words: Words, picked: Boolean, touch: () -> Unit) {
    val ground = MaterialTheme.colorScheme.run { if (picked) secondaryContainer else surface }
    Row(
        Modifier.fillMaxWidth()
            .background(ground)
            .selectable(picked, onClick = touch)
            .heightIn(min = Size.Touch)
            .padding(horizontal = Size.L),
        horizontalArrangement = Arrangement.spacedBy(Size.M),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        // drawn: a phone's font makes a coloured picture of core's mark
        if (video.playing) Icon(Glyphs.Play, words.playingMark, tint = video.tone.colour())
        Toned(Said(video.name, video.tone), Modifier.weight(1f), MaterialTheme.typography.bodyLarge)
        video.mark?.let { Toned(it) }
    }
}
