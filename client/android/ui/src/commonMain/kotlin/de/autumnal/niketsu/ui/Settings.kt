package de.autumnal.niketsu.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier

/**
 * What niketsu keeps. A switch takes effect as it changes, the relay and its
 * port once they are confirmed: a room is reached through them.
 */
@Composable
internal fun Settings(shown: Shown, words: Words, asks: Asks, look: Look, back: () -> Unit) =
    Column(Modifier.safeDrawingPadding()) {
        val kept = shown.settings
        // what is kept takes the place of what was typed once it changes
        var relay by rememberSaveable(kept.relay) { mutableStateOf(kept.relay) }
        var port by rememberSaveable(kept.port) { mutableStateOf(kept.port.toString()) }
        val typed = words.typedPort(port)?.let { kept.copy(relay = relay, port = it) }
        val waits = typed != null && typed != kept
        val confirm = { if (waits) asks.changeSettings(typed) }

        PageBar(words.settings, words, back)
        Column(Modifier.verticalScroll(rememberScrollState())) {
            val line = Modifier.fillMaxWidth().padding(start = Size.L, end = Size.M)
            Switched(words.joinOnStart, kept.joinOnStart, line) {
                asks.changeSettings(kept.copy(joinOnStart = !kept.joinOnStart))
            }
            if (shown.offers(Action.SetKeepSharing)) Switched(words.keepSharing, kept.keepSharing, line) {
                asks.changeSettings(kept.copy(keepSharing = !kept.keepSharing))
            }
            Column(Modifier.padding(Size.L), Arrangement.spacedBy(Size.M)) {
                Typed(words.relay, relay, { relay = it })
                Typed(words.port, port, { port = it }, number = true, confirm = confirm)
                words.portNote(port)?.let { Toned(it, lines = 2) }
                Button(confirm, Modifier.fillMaxWidth(), enabled = waits) { Text(words.confirm) }
            }
            Plain(words.restoreDefaults) {
                relay = kept.relay
                port = kept.port.toString()
                asks.restoreDefaults()
                look.choose(null)
            }
        }
    }
