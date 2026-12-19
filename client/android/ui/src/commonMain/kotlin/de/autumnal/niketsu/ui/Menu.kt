package de.autumnal.niketsu.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier

/** What is behind the dots: a page for each thing, with how it is now. */
@Composable
internal fun Menu(shown: Shown, words: Words, look: Look, open: (Page) -> Unit, back: () -> Unit) =
    Column(Modifier.safeDrawingPadding()) {
        PageBar(words.menu, words, back)
        Column(Modifier.verticalScroll(rememberScrollState())) {
            Entry(words.joinRoom, shown.room.text) { open(Page.JoinRoom) }
            Entry(words.libraryFolders, shown.library) { open(Page.Library) }
            Entry(words.theme, look.theme?.name ?: words.sameAsSystem) { open(Page.Themes) }
            val kept = listOfNotNull(
                words.relay.label,
                words.port.label,
                words.joinOnStart,
                words.keepSharing.takeIf { shown.offers(Action.SetKeepSharing) },
            )
            Entry(words.settings, kept.joinToString()) { open(Page.Settings) }
            Entry(words.help, words.helpDoes) { open(Page.Help) }
        }
    }

@Composable
private fun Entry(name: String, now: String, open: () -> Unit) = Row(
    Modifier.fillMaxWidth()
        .clickable(onClick = open)
        .padding(start = Size.L, top = Size.M, end = Size.M, bottom = Size.M),
    Arrangement.spacedBy(Size.M),
    Alignment.CenterVertically,
) {
    Column(Modifier.weight(1f)) {
        Text(name, style = MaterialTheme.typography.titleSmall)
        Toned(Said(now, Tone.Muted), style = MaterialTheme.typography.bodySmall)
    }
    Icon(Glyphs.Next, null, tint = Tone.Muted.colour())
}
