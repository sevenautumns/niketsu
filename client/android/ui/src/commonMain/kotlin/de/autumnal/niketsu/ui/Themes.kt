package de.autumnal.niketsu.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier

/** The themes, each with its colours. A touch is the choice. */
@Composable
internal fun Themes(words: Words, look: Look, back: () -> Unit) = Column(Modifier.safeDrawingPadding()) {
    PageBar(words.theme, words, back)
    LazyColumn(Modifier.selectableGroup()) {
        item {
            Choice(words.sameAsSystem, look.theme == null) { look.choose(null) }
            HorizontalDivider(Modifier.padding(horizontal = Size.L, vertical = Size.S))
        }
        items(words.themes) { theme ->
            Choice(theme.name, theme == look.theme, before = { Swatch(theme) }) { look.choose(theme) }
        }
    }
}

/** The tones of a theme on its ground, as the screens draw them. */
@Composable
private fun Swatch(theme: Theme) {
    val colours = remember(theme) { Colours(theme) }
    val shape = RoundedCornerShape(Size.Round)
    Row(
        Modifier.background(colours.ground, shape)
            .border(Size.Line, MaterialTheme.colorScheme.outline, shape)
            .padding(Size.M),
        Arrangement.spacedBy(Size.S),
        Alignment.CenterVertically,
    ) {
        for (colour in colours.run { listOf(text, accent, good, warning, error) }) {
            Box(Modifier.size(Size.Mark).background(colour, CircleShape))
        }
    }
}
