package de.autumnal.niketsu.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.scale
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization

// The controls that more than one part of the screen has.

/** A line to type into, with its [placeholder] while it is empty. */
@Composable
internal fun Pill(
    typed: String,
    type: (String) -> Unit,
    placeholder: String,
    modifier: Modifier = Modifier,
    action: ImeAction,
    capitals: KeyboardCapitalization = KeyboardCapitalization.None,
    glyph: ImageVector? = null,
    send: (() -> Unit)? = null,
) {
    val style = MaterialTheme.typography.bodyMedium
    BasicTextField(
        typed,
        type,
        // one thing to a screen reader, with what stands in it while it is empty
        modifier.semantics(mergeDescendants = true) {},
        textStyle = style.copy(color = MaterialTheme.colorScheme.onSurface),
        keyboardOptions = KeyboardOptions(capitals, imeAction = action),
        // without one the keyboard goes
        keyboardActions = KeyboardActions(onSend = send?.let { { it() } }),
        singleLine = true,
        cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
    ) { text ->
        Row(
            Modifier.fillMaxWidth()
                .background(MaterialTheme.colorScheme.surfaceVariant, CircleShape)
                .heightIn(min = Size.Row)
                .padding(horizontal = Size.L),
            Arrangement.spacedBy(Size.M),
            Alignment.CenterVertically,
        ) {
            glyph?.let { Icon(it, null, Modifier.size(Size.Glyph), Tone.Muted.colour()) }
            Box(Modifier.weight(1f), Alignment.CenterStart) {
                if (typed.isEmpty()) Toned(Said(placeholder, Tone.Muted), style = style)
                text()
            }
        }
    }
}

/** A button as wide as the page, which is not the one the page is for. */
@Composable
internal fun Plain(
    name: String,
    tone: Tone = Tone.Normal,
    glyph: ImageVector? = null,
    press: () -> Unit,
) = Surface(
    press,
    Modifier.fillMaxWidth().padding(horizontal = Size.L, vertical = Size.S),
    shape = RoundedCornerShape(Size.Round),
    color = MaterialTheme.colorScheme.surfaceVariant,
    contentColor = tone.colour(),
) {
    Row(
        Modifier.heightIn(min = Size.Touch),
        Arrangement.spacedBy(Size.M, Alignment.CenterHorizontally),
        Alignment.CenterVertically,
    ) {
        glyph?.let { Icon(it, null, Modifier.size(Size.Glyph)) }
        Text(name, style = MaterialTheme.typography.labelLarge)
    }
}

/** Something that is or is not, and the way to turn it around. */
@Composable
internal fun Switched(
    name: String,
    on: Boolean,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    toggle: () -> Unit,
) = Row(
    modifier.toggleable(on, enabled, Role.Switch) { toggle() }.heightIn(min = Size.Touch),
    Arrangement.SpaceBetween,
    Alignment.CenterVertically,
) {
    val colour = LocalContentColor.current
    val style = MaterialTheme.typography.labelLarge
    Text(name, color = if (enabled) colour else colour.faded(), style = style)
    val colours = SwitchDefaults.colors(
        checkedTrackColor = Tone.Good.colour(),
        checkedThumbColor = MaterialTheme.colorScheme.surface,
    )
    Switch(on, onCheckedChange = null, Modifier.scale(Size.SWITCH), enabled = enabled, colors = colours)
}

/** A name that a list cuts. */
@Composable
internal fun FullName(name: String, words: Words, close: () -> Unit) = AlertDialog(
    close,
    confirmButton = { TextButton(close) { Text(words.back) } },
    text = { Text(name) },
)
