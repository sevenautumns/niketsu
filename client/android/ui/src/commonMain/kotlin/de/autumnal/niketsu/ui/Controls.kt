package de.autumnal.niketsu.ui

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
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
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow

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
                .heightIn(min = Size.Field)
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

/** What heads a part of a page. */
@Composable
internal fun Heading(text: String) = Text(
    text,
    Modifier.padding(horizontal = Size.L, vertical = Size.S),
    style = MaterialTheme.typography.titleSmall,
)

/**
 * One of several short ones that stand beside each other, of which one is
 * chosen. It answers a touch on its own ground.
 */
@Composable
internal fun Chip(name: String, chosen: Boolean, modifier: Modifier, choose: () -> Unit) {
    val colours = MaterialTheme.colorScheme
    val shape = RoundedCornerShape(Size.Round)
    Surface(
        modifier.clip(shape).selectable(chosen, role = Role.RadioButton, onClick = choose),
        shape,
        color = if (chosen) colours.primary else colours.surfaceContainerHighest,
        contentColor = if (chosen) colours.onPrimary else colours.onSurface,
    ) {
        Text(
            name,
            Modifier.padding(vertical = Size.M + Size.S),
            style = MaterialTheme.typography.labelMedium,
            textAlign = TextAlign.Center,
            maxLines = 1,
        )
    }
}

/**
 * A row of what a search found, with what it matched underlined. Holding it
 * shows its name in full.
 */
@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun FoundRow(
    found: Found,
    words: Words,
    picked: Boolean = false,
    end: @Composable () -> Unit = {},
    touch: () -> Unit,
) {
    var named by remember { mutableStateOf(false) }
    val ground = MaterialTheme.colorScheme.run { if (picked) secondaryContainer else surface }
    Row(
        Modifier.fillMaxWidth()
            .background(ground)
            .combinedClickable(
                onClick = touch,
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
                append(found.name)
                val marks = SpanStyle(textDecoration = TextDecoration.Underline)
                for (hit in found.hits) addStyle(marks, hit.first, hit.last + 1)
            },
            Modifier.weight(1f),
            style = MaterialTheme.typography.bodyMedium,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        end()
    }
    if (named) FullName(found.name, words) { named = false }
}

/** A button that is not the one its page is for. */
@Composable
internal fun Plain(
    name: String,
    tone: Tone = Tone.Normal,
    modifier: Modifier = Modifier.fillMaxWidth().padding(horizontal = Size.L, vertical = Size.S),
    glyph: ImageVector? = null,
    press: () -> Unit,
) = Surface(
    press,
    modifier,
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
        Text(name, style = MaterialTheme.typography.labelLarge, textAlign = TextAlign.Center)
    }
}

/**
 * Something that is or is not, and the way to turn it around: a row of a
 * list, which answers a touch as a whole, as the choices beside it do.
 */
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
    SwitchMark(on, enabled)
}

/**
 * Something that is or is not, in a bar: the switch alone answers a touch,
 * and shows it on its handle. Its [name] stands before it, and is said once,
 * by the switch, to who does not see it.
 */
@Composable
internal fun BarSwitch(name: String, on: Boolean, modifier: Modifier = Modifier, toggle: () -> Unit) =
    Row(modifier, Arrangement.spacedBy(Size.S), Alignment.CenterVertically) {
        Text(name, Modifier.clearAndSetSemantics {}, style = MaterialTheme.typography.labelLarge)
        val touch = remember { MutableInteractionSource() }
        Box(
            Modifier.toggleable(on, touch, indication = null, role = Role.Switch) { toggle() }
                .semantics { contentDescription = name },
            Alignment.Center,
        ) { SwitchMark(on, enabled = true, touch) }
    }

/** Material's switch, which tells of what is done to it by [touch]: it takes none itself. */
@Composable
private fun SwitchMark(
    on: Boolean,
    enabled: Boolean,
    touch: MutableInteractionSource = remember { MutableInteractionSource() },
) {
    val colours = SwitchDefaults.colors(
        checkedTrackColor = Tone.Good.colour(),
        checkedThumbColor = MaterialTheme.colorScheme.surface,
    )
    Switch(
        on,
        onCheckedChange = null,
        Modifier.scale(Size.SWITCH),
        enabled = enabled,
        colors = colours,
        interactionSource = touch,
    )
}

/** A name that a list cuts. */
@Composable
internal fun FullName(name: String, words: Words, close: () -> Unit) = AlertDialog(
    close,
    confirmButton = { TextButton(close) { Text(words.back) } },
    text = { Text(name) },
)
