package de.autumnal.niketsu.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.withStyle

/** What was said, the newest at the bottom, and the field to say something. */
@Composable
internal fun Chat(lines: List<ChatLine>, words: Words, asks: Asks, modifier: Modifier) = Column(modifier) {
    // from the bottom up: the newest stays in sight unless the user reads back
    LazyColumn(
        Modifier.weight(1f).fillMaxWidth(),
        contentPadding = PaddingValues(horizontal = Size.L, vertical = Size.M),
        reverseLayout = true,
        verticalArrangement = Arrangement.spacedBy(Size.S, Alignment.Bottom),
    ) {
        items(lines.asReversed()) { Line(it) }
    }
    Message(words, asks)
}

@Composable
private fun Line(line: ChatLine) = Row(horizontalArrangement = Arrangement.spacedBy(Size.M)) {
    Toned(Said(line.time, Tone.Muted), Modifier.alignByBaseline(), MaterialTheme.typography.labelSmall)
    Text(
        buildAnnotatedString {
            line.author?.let { author ->
                val weight = if (line.own) FontWeight.Bold else null
                withStyle(SpanStyle(Tone.Normal.colour(), fontWeight = weight)) { append(author) }
                append(": ")
            }
            append(line.text)
        },
        Modifier.alignByBaseline(),
        color = line.tone.colour(),
        style = MaterialTheme.typography.bodyMedium,
    )
}

@Composable
private fun Message(words: Words, asks: Asks) {
    var typed by rememberSaveable { mutableStateOf("") }
    val send = {
        if (typed.isNotBlank()) asks.sendMessage(typed)
        typed = ""
    }
    Row(Modifier.padding(start = Size.M, bottom = Size.S), verticalAlignment = Alignment.CenterVertically) {
        val style = MaterialTheme.typography.bodyMedium
        BasicTextField(
            typed,
            { typed = it },
            // one thing to a screen reader, with what stands in it while it is empty
            Modifier.weight(1f).semantics(mergeDescendants = true) {},
            textStyle = style.copy(color = MaterialTheme.colorScheme.onSurface),
            keyboardOptions = KeyboardOptions(KeyboardCapitalization.Sentences, imeAction = ImeAction.Send),
            keyboardActions = KeyboardActions(onSend = { send() }),
            singleLine = true,
            cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
        ) { text ->
            Box(
                Modifier.background(MaterialTheme.colorScheme.surfaceVariant, CircleShape)
                    .heightIn(min = Size.Row)
                    .padding(horizontal = Size.L),
                Alignment.CenterStart,
            ) {
                if (typed.isEmpty()) Toned(Said(words.message.placeholder, Tone.Muted), style = style)
                text()
            }
        }
        GlyphButton(Glyphs.Send, words.sendMessage, send, colour = Tone.Accent.colour())
    }
}
