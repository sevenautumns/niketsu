package de.autumnal.niketsu.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.ImeAction

/** Everything that can be done here, and what it does. Each has a control of its name. */
@Composable
internal fun Help(words: Words, back: () -> Unit) = Column(Modifier.safeDrawingPadding()) {
    var typed by rememberSaveable { mutableStateOf("") }
    val actions = remember(typed) { words.actions(typed) }
    PageBar(words.help, words, back)
    val line = Modifier.padding(horizontal = Size.L, vertical = Size.S)
    Pill(typed, { typed = it }, words.helpFilter.placeholder, line, ImeAction.Search, glyph = Glyphs.Search)
    words.foundNote(actions.size)?.let { Toned(it, line) }
    LazyColumn {
        items(actions) { action ->
            Column(line) {
                Text(action.name, style = MaterialTheme.typography.titleSmall)
                Toned(Said(action.does, Tone.Muted), style = MaterialTheme.typography.bodySmall, lines = 4)
            }
        }
    }
}
