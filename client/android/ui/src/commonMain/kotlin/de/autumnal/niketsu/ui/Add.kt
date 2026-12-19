package de.autumnal.niketsu.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.backhandler.BackHandler
import androidx.compose.ui.text.input.ImeAction
import kotlinx.coroutines.launch

/**
 * Videos for the playlist: those of the library that fit what is typed, and
 * while nothing is, the ones that came into it lately and then all of it. A
 * touch picks a video, which stays picked while others are searched for. What
 * the clipboard holds and the saved playlists are added from here as well.
 * While the library has no folders, a folder is added from here in its place.
 */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
internal fun Add(
    shown: Shown,
    words: Words,
    asks: Asks,
    timespan: Timespan,
    span: (Timespan) -> Unit,
    back: () -> Unit,
) {
    var query by rememberSaveable { mutableStateOf("") }
    var picked by rememberSaveable { mutableStateOf(emptyList<String>()) }
    var saved by rememberSaveable { mutableStateOf(false) }
    var refused by remember { mutableStateOf<Said?>(null) }
    val scope = rememberCoroutineScope()
    // nothing until the first search has answered
    var found by remember { mutableStateOf<List<Found>?>(null) }
    var recent by remember { mutableStateOf<List<Found>?>(null) }
    // the library says something else once it has been scanned
    LaunchedEffect(query, shown.library) { found = asks.search(query) }
    LaunchedEffect(timespan, shown.library) {
        recent = asks.recentlyAdded(timespan).map { Found(it, emptyList()) }
    }
    BackHandler(saved) { saved = false }
    if (saved) return Saved(words, asks, { saved = false }, back)

    Column(Modifier.safeDrawingPadding()) {
        PageBar(words.addToPlaylist, words, back)
        // a library without folders holds nothing to search for: the way to a folder stands there
        val bare = shown.folders.isEmpty() && !shown.scanning
        if (!bare) Pill(
            query,
            { query = it },
            words.librarySearch.placeholder,
            Modifier.padding(horizontal = Size.L, vertical = Size.S),
            ImeAction.Search,
            glyph = Glyphs.Search,
        )
        Row(
            Modifier.padding(horizontal = Size.L, vertical = Size.S),
            Arrangement.spacedBy(Size.M),
        ) {
            val half = Modifier.weight(1f)
            Plain(words.addFromClipboard, modifier = half, glyph = Glyphs.Clipboard) {
                scope.launch {
                    refused = asks.addFromClipboard()
                    if (refused == null) back()
                }
            }
            Plain(words.savedPlaylists, modifier = half, glyph = Glyphs.List) { saved = true }
        }
        refused?.let { Note(it) }
        if (shown.scanning) Note(Said(shown.library, Tone.Muted))
        if (bare) {
            Heading(words.library)
            Note(Said(words.noFolders, Tone.Muted))
            Plain(words.addFolder, glyph = Glyphs.Add, press = asks::addFolder)
            Spacer(Modifier.weight(1f))
        } else LazyColumn(Modifier.weight(1f).fillMaxWidth()) {
            val rows = { videos: List<Found>? ->
                items(videos.orEmpty()) { video ->
                    val name = video.name
                    val glyph = if (name in picked) Glyphs.Check else Glyphs.Add
                    FoundRow(
                        video,
                        words,
                        name in picked,
                        end = { Icon(glyph, null, Modifier.size(Size.Glyph), Tone.Accent.colour()) },
                    ) { picked = if (name in picked) picked - name else picked + name }
                }
            }
            if (query.isBlank()) {
                item {
                    Heading(words.recentlyAdded)
                    Spans(words, timespan, span)
                    recent?.let { words.recentNote(it.size) }?.let { Note(it) }
                }
                rows(recent)
                item { Heading(words.library) }
            }
            item { found?.let { words.foundNote(it.size) }?.let { Note(it) } }
            rows(found)
        }
        AddButton(words, picked) {
            asks.add(picked)
            back()
        }
    }
}

/** What is said in place of the rows of a list, or above them. */
@Composable
private fun Note(said: Said) =
    Toned(said, Modifier.padding(horizontal = Size.L, vertical = Size.S), lines = 3)

@Composable
private fun Spans(words: Words, chosen: Timespan, choose: (Timespan) -> Unit) = Row(
    Modifier.padding(horizontal = Size.L, vertical = Size.S).selectableGroup(),
    Arrangement.spacedBy(Size.S),
) {
    for ((timespan, name) in words.timespans) {
        Chip(name, timespan == chosen, Modifier.weight(1f)) { choose(timespan) }
    }
}

/** Adds [videos], and says how many they are. */
@Composable
private fun AddButton(words: Words, videos: List<String>, add: () -> Unit) {
    val count = if (videos.isEmpty()) "" else " (${videos.size})"
    Button(
        add,
        Modifier.fillMaxWidth().padding(horizontal = Size.L, vertical = Size.M),
        enabled = videos.isNotEmpty(),
    ) { Text(words.addToPlaylist + count) }
}

/** The playlists saved from the user's rooms. The touched one shows its videos, which are added together. */
@Composable
private fun Saved(words: Words, asks: Asks, back: () -> Unit, added: () -> Unit) =
    Column(Modifier.safeDrawingPadding()) {
        var query by rememberSaveable { mutableStateOf("") }
        var picked by rememberSaveable { mutableStateOf<String?>(null) }
        var read by remember { mutableStateOf(false) }
        var found by remember { mutableStateOf<List<SavedPlaylist>?>(null) }
        LaunchedEffect(Unit) {
            asks.readSavedPlaylists()
            read = true
        }
        LaunchedEffect(query, read) { if (read) found = asks.searchSavedPlaylists(query) }

        PageBar(words.savedPlaylists, words, back)
        Pill(
            query,
            { query = it },
            words.savedSearch.placeholder,
            Modifier.padding(horizontal = Size.L, vertical = Size.S),
            ImeAction.Search,
            glyph = Glyphs.Search,
        )
        found?.let { words.foundNote(it.size) }?.let { Note(it) }
        LazyColumn(Modifier.weight(1f).fillMaxWidth()) {
            for (playlist in found.orEmpty()) {
                val title = playlist.title.name
                item {
                    val count = Said(words.videoCount(playlist.videos.size), Tone.Muted)
                    FoundRow(playlist.title, words, title == picked, end = { Toned(count) }) {
                        picked = if (title == picked) null else title
                    }
                }
                if (title == picked) items(playlist.videos) {
                    Toned(Said(it, Tone.Muted), Modifier.padding(horizontal = Size.XL, vertical = Size.S))
                }
            }
        }
        val videos = found.orEmpty().find { it.title.name == picked }?.videos.orEmpty()
        AddButton(words, videos) {
            asks.add(videos)
            added()
        }
    }
