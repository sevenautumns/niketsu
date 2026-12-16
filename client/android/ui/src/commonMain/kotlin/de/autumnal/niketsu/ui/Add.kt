package de.autumnal.niketsu.ui

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow

/**
 * Videos for the playlist: those of the library that fit what is typed, all
 * of them while nothing is, and what the clipboard holds. A touch picks a
 * video, which stays picked while others are searched for.
 */
@Composable
internal fun Add(shown: Shown, words: Words, asks: Asks, back: () -> Unit) =
    Column(Modifier.safeDrawingPadding()) {
        var query by rememberSaveable { mutableStateOf("") }
        var picked by rememberSaveable { mutableStateOf(emptyList<String>()) }
        var refused by remember { mutableStateOf<Said?>(null) }
        // nothing until the first search has answered
        var found by remember { mutableStateOf<List<Found>?>(null) }
        // the library says something else once it has been scanned
        LaunchedEffect(query, shown.library) { found = asks.search(query) }

        PageBar(words.addToPlaylist, words, back)
        Pill(
            query,
            { query = it },
            words.librarySearch.placeholder,
            Modifier.padding(horizontal = Size.L, vertical = Size.S),
            ImeAction.Search,
            glyph = Glyphs.Search,
        )
        Plain(words.addFromClipboard, glyph = Glyphs.Clipboard) {
            refused = asks.addFromClipboard()
            if (refused == null) back()
        }
        refused?.let { Toned(it, Modifier.padding(horizontal = Size.L, vertical = Size.S), lines = 3) }
        val note = if (shown.scanning) Said(shown.library, Tone.Muted) else found?.let { words.foundNote(it.size) }
        note?.let { Toned(it, Modifier.padding(horizontal = Size.L, vertical = Size.S)) }
        LazyColumn(Modifier.weight(1f).fillMaxWidth()) {
            items(found.orEmpty()) { video ->
                val name = video.name
                FoundRow(video, words, name in picked) {
                    picked = if (name in picked) picked - name else picked + name
                }
            }
        }
        val count = if (picked.isEmpty()) "" else " (${picked.size})"
        Button(
            {
                asks.add(picked)
                back()
            },
            Modifier.fillMaxWidth().padding(horizontal = Size.L, vertical = Size.M),
            enabled = picked.isNotEmpty(),
        ) { Text(words.addToPlaylist + count) }
    }

/** A found video, with what was typed underlined in its name. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun FoundRow(video: Found, words: Words, picked: Boolean, pick: () -> Unit) {
    var named by remember { mutableStateOf(false) }
    val ground = MaterialTheme.colorScheme.run { if (picked) secondaryContainer else surface }
    Row(
        Modifier.fillMaxWidth()
            .background(ground)
            .combinedClickable(
                onClick = pick,
                onLongClickLabel = words.showFullName,
                onLongClick = { named = true },
            )
            .semantics { selected = picked }
            .heightIn(min = Size.Row)
            .padding(horizontal = Size.L),
        Arrangement.spacedBy(Size.M),
        Alignment.CenterVertically,
    ) {
        Text(
            buildAnnotatedString {
                append(video.name)
                val marks = SpanStyle(textDecoration = TextDecoration.Underline)
                for (hit in video.hits) addStyle(marks, hit.first, hit.last + 1)
            },
            Modifier.weight(1f),
            style = MaterialTheme.typography.bodyMedium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        val glyph = if (picked) Glyphs.Check else Glyphs.Add
        Icon(glyph, null, Modifier.size(Size.Glyph), Tone.Accent.colour())
    }
    if (named) FullName(video.name, words) { named = false }
}
