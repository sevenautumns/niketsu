package de.autumnal.niketsu.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier

/** The folders the library is scanned from, and what it holds. */
@Composable
internal fun Library(shown: Shown, words: Words, asks: Asks, back: () -> Unit) =
    Column(Modifier.safeDrawingPadding()) {
        PageBar(words.libraryFolders, words, back)
        Column(
            Modifier.verticalScroll(rememberScrollState()).padding(horizontal = Size.L),
            Arrangement.spacedBy(Size.M),
        ) {
            for (folder in shown.folders) FolderRow(folder, words) { asks.removeFolder(folder.id) }
            TextButton(asks::addFolder) {
                Icon(Glyphs.Add, null, Modifier.padding(end = Size.M).size(Size.Glyph))
                Text(words.addFolder)
            }
            HorizontalDivider()
            Row(verticalAlignment = Alignment.CenterVertically) {
                Toned(Said(shown.library, Tone.Normal), Modifier.weight(1f))
                if (shown.scanning) {
                    if (shown.offers(Action.StopScan)) TextButton(asks::stopScan) { Text(words.stopScan) }
                } else if (shown.offers(Action.RescanLibrary)) {
                    TextButton(asks::rescanLibrary) { Text(words.rescanLibrary) }
                }
            }
        }
    }

/** A folder stands out from what can be done on the page. */
@Composable
private fun FolderRow(folder: Folder, words: Words, remove: () -> Unit) = Row(
    Modifier.fillMaxWidth()
        .background(MaterialTheme.colorScheme.surfaceVariant, RoundedCornerShape(Size.Round))
        .padding(start = Size.L, top = Size.M, end = Size.S, bottom = Size.M),
    Arrangement.spacedBy(Size.L),
    Alignment.CenterVertically,
) {
    Icon(Glyphs.Folder, null, Modifier.size(Size.Glyph), Tone.Accent.colour())
    Column(Modifier.weight(1f)) {
        Toned(Said(folder.name, Tone.Normal), style = MaterialTheme.typography.titleSmall, lines = 2)
        folder.place?.let { Toned(Said(it, Tone.Muted), style = MaterialTheme.typography.bodySmall, lines = 2) }
    }
    GlyphButton(Glyphs.Remove, words.removeFolder, remove, colour = Tone.Muted.colour())
}
