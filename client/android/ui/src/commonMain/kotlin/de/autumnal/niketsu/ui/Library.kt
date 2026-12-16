package de.autumnal.niketsu.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier

/** The folders the library is scanned from, and what it holds. */
@Composable
internal fun Library(shown: Shown, words: Words, asks: Asks, back: () -> Unit) =
    Column(Modifier.safeDrawingPadding()) {
        PageBar(words.libraryFolders, words, back)
        Column(Modifier.verticalScroll(rememberScrollState())) {
            for (folder in shown.folders) FolderRow(folder, words) { asks.removeFolder(folder.id) }
            Plain(words.addFolder, Tone.Accent, press = asks::addFolder)
            HorizontalDivider(Modifier.padding(horizontal = Size.L, vertical = Size.S))
            Toned(Said(shown.library, Tone.Normal), Modifier.padding(horizontal = Size.L, vertical = Size.M))
            if (shown.scanning) Plain(words.stopScan, press = asks::stopScan)
            else Plain(words.rescanLibrary, press = asks::rescanLibrary)
        }
    }

@Composable
private fun FolderRow(folder: Folder, words: Words, remove: () -> Unit) = Row(
    Modifier.fillMaxWidth().heightIn(min = Size.Touch).padding(start = Size.L, end = Size.S),
    Arrangement.spacedBy(Size.M),
    Alignment.CenterVertically,
) {
    Column(Modifier.weight(1f)) {
        Toned(Said(folder.name, Tone.Normal), lines = 2)
        folder.place?.let { Toned(Said(it, Tone.Muted), style = MaterialTheme.typography.bodySmall, lines = 2) }
    }
    GlyphButton(Glyphs.Remove, words.removeFolder, remove)
}
