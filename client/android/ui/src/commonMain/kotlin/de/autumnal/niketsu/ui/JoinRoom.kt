package de.autumnal.niketsu.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation

/** The form of who the user is and which room they join. */
@Composable
internal fun JoinRoom(kept: JoinForm, words: Words, join: (JoinForm) -> Unit, back: () -> Unit) =
    Box(Modifier.fillMaxSize().safeDrawingPadding(), Alignment.TopCenter) {
        var username by rememberSaveable { mutableStateOf(kept.username) }
        var room by rememberSaveable { mutableStateOf(kept.room) }
        var password by rememberSaveable { mutableStateOf(kept.password) }
        val confirm = { join(JoinForm(username, room, password)) }
        Column(
            Modifier.widthIn(max = Size.Form).verticalScroll(rememberScrollState()).padding(Size.L),
            verticalArrangement = Arrangement.spacedBy(Size.L),
        ) {
            Text(words.joinRoom, style = MaterialTheme.typography.headlineSmall)
            Typed(words.username, username, { username = it })
            Typed(words.room, room, { room = it })
            Typed(words.password, password, { password = it }, secret = true, confirm)
            Button(confirm, Modifier.fillMaxWidth()) { Text(words.joinRoom) }
            TextButton(back, Modifier.fillMaxWidth()) { Text(words.back) }
        }
    }

/** A line of the form. The keyboard goes on to the next, or does [confirm]. */
@Composable
private fun Typed(
    field: Field,
    value: String,
    change: (String) -> Unit,
    secret: Boolean = false,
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
        keyboardType = if (secret) KeyboardType.Password else KeyboardType.Text,
        imeAction = if (confirm == null) ImeAction.Next else ImeAction.Go,
    ),
    keyboardActions = KeyboardActions(onGo = { confirm?.invoke() }),
)
