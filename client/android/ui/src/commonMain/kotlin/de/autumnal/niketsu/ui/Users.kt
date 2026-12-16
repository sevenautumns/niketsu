package de.autumnal.niketsu.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight

/** Who is in the room. */
@Composable
internal fun Users(users: List<User>) = LazyColumn(Modifier.fillMaxSize()) {
    items(users) { UserRow(it) }
}

@Composable
private fun UserRow(user: User) = Row(
    Modifier.fillMaxWidth().heightIn(min = Size.Touch).padding(horizontal = Size.L),
    horizontalArrangement = Arrangement.spacedBy(Size.M),
    verticalAlignment = Alignment.CenterVertically,
) {
    val weight = if (user.isMe) FontWeight.Bold else null
    val name = MaterialTheme.typography.bodyLarge.copy(fontWeight = weight)
    Row(
        Modifier.weight(1f),
        horizontalArrangement = Arrangement.spacedBy(Size.M),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Toned(Said(user.name, Tone.Normal), Modifier.weight(1f, fill = false), name)
        if (user.markers.isNotEmpty()) Toned(Said(user.markers.joinToString(), Tone.Muted))
    }
    Toned(user.status)
}
