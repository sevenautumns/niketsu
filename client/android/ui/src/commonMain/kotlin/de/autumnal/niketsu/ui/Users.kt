package de.autumnal.niketsu.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.scale
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight

/** Who is in the room. */
@Composable
internal fun Users(users: List<User>, modifier: Modifier) = LazyColumn(modifier.fillMaxWidth()) {
    items(users) { UserRow(it) }
}

@Composable
private fun UserRow(user: User) = Row(
    Modifier.fillMaxWidth().heightIn(min = Size.Row).padding(horizontal = Size.L),
    Arrangement.spacedBy(Size.M),
    Alignment.CenterVertically,
) {
    val weight = if (user.isMe) FontWeight.Bold else null
    val name = MaterialTheme.typography.bodyMedium.copy(fontWeight = weight)
    Row(Modifier.weight(1f), Arrangement.spacedBy(Size.M), Alignment.CenterVertically) {
        Toned(Said(user.name, Tone.Normal), Modifier.weight(1f, fill = false), name)
        if (user.markers.isNotEmpty()) Toned(Said(user.markers.joinToString(), Tone.Muted))
    }
    Toned(user.status)
}

/** Whether the user is ready, and the way to say so. */
@Composable
internal fun ReadySwitch(ready: Boolean, words: Words, asks: Asks, modifier: Modifier = Modifier) = Row(
    modifier.toggleable(ready, role = Role.Switch) { asks.toggleReady() }.heightIn(min = Size.Touch),
    verticalAlignment = Alignment.CenterVertically,
) {
    Text(words.ready, style = MaterialTheme.typography.labelLarge)
    val on = SwitchDefaults.colors(
        checkedTrackColor = Tone.Good.colour(),
        checkedThumbColor = MaterialTheme.colorScheme.surface,
    )
    Switch(ready, onCheckedChange = null, Modifier.scale(Size.SWITCH), colors = on)
}
