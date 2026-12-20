package de.autumnal.niketsu.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation

/**
 * The form of who the user is and which room they join, between its [heading]
 * and what else may help. It can be sent again while a room is [joining], with
 * something else in it.
 */
@Composable
internal fun JoinRoom(
    kept: JoinForm,
    words: Words,
    joining: Boolean = false,
    heading: @Composable () -> Unit = {},
    below: @Composable () -> Unit = {},
    join: (JoinForm) -> Unit,
) = Box(Modifier.fillMaxSize(), Alignment.TopCenter) {
    var username by rememberSaveable { mutableStateOf(kept.username) }
    var room by rememberSaveable { mutableStateOf(kept.room) }
    var password by rememberSaveable { mutableStateOf(kept.password) }
    val keyboard = LocalFocusManager.current
    val confirm = {
        keyboard.clearFocus()
        join(JoinForm(username, room, password))
    }
    val scroll = rememberScrollState()
    // what becomes of it is said at the top
    LaunchedEffect(joining) { scroll.animateScrollTo(0) }
    Column(
        Modifier.widthIn(max = Size.Form).verticalScroll(scroll).padding(Size.L),
        verticalArrangement = Arrangement.spacedBy(Size.L),
    ) {
        heading()
        Typed(words.username, username, { username = it })
        Typed(words.room, room, { room = it })
        Typed(words.password, password, { password = it }, secret = true, confirm = confirm)
        Button(confirm, Modifier.fillMaxWidth()) {
            if (joining) {
                val turns = Modifier.padding(end = Size.M).size(Size.Glyph)
                CircularProgressIndicator(turns, LocalContentColor.current, Size.XS)
            }
            Text(words.joinRoom)
        }
        below()
    }
}

/** A line of a form. The keyboard goes on to the next, or does [confirm]. */
@Composable
internal fun Typed(
    field: Field,
    value: String,
    change: (String) -> Unit,
    secret: Boolean = false,
    number: Boolean = false,
    confirm: (() -> Unit)? = null,
) = OutlinedTextField(
    value,
    change,
    Modifier.fillMaxWidth(),
    label = { Text(field.label) },
    placeholder = { Text(field.placeholder) },
    singleLine = true,
    visualTransformation = if (secret) PasswordVisualTransformation() else VisualTransformation.None,
    keyboardOptions = KeyboardOptions(
        KeyboardCapitalization.None,
        autoCorrectEnabled = false,
        keyboardType = when {
            secret -> KeyboardType.Password
            number -> KeyboardType.Number
            else -> KeyboardType.Text
        },
        imeAction = if (confirm == null) ImeAction.Next else ImeAction.Go,
    ),
    keyboardActions = KeyboardActions(onGo = { confirm?.invoke() }),
)
