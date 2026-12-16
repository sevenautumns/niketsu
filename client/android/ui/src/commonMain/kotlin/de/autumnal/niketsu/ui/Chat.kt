package de.autumnal.niketsu.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.withStyle

/** What was said, the newest at the bottom, and the field to say something. */
@Composable
internal fun Chat(lines: List<ChatLine>, words: Words, asks: Asks) = Column {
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
    Toned(Said(line.time, Tone.Muted))
    Text(
        buildAnnotatedString {
            line.author?.let { author ->
                val weight = if (line.own) FontWeight.Bold else null
                withStyle(SpanStyle(Tone.Normal.colour(), fontWeight = weight)) { append(author) }
                append(": ")
            }
            append(line.text)
        },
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
    OutlinedTextField(
        typed,
        { typed = it },
        Modifier.fillMaxWidth().padding(horizontal = Size.M, vertical = Size.S),
        placeholder = { Text(words.message.placeholder) },
        trailingIcon = { IconButton(send) { Icon(Glyphs.Send, words.sendMessage) } },
        keyboardOptions = KeyboardOptions(KeyboardCapitalization.Sentences, imeAction = ImeAction.Send),
        keyboardActions = KeyboardActions(onSend = { send() }),
        singleLine = true,
    )
}
