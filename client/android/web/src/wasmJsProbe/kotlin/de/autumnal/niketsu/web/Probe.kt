// A PROBE, for check.mjs where a browser draws nothing (no WebGL): the page
// without its screens, and `window.ask(what, with)`, which asks through the
// Kotlin the screens ask through (Bound, Film) and answers with what they
// would be handed. Not in what is shipped: `:web:probe` builds it into a
// folder of its own.
@file:OptIn(ExperimentalWasmJsInterop::class)

package de.autumnal.niketsu.web

import de.autumnal.niketsu.ui.JoinForm
import de.autumnal.niketsu.ui.Timespan
import kotlin.js.ExperimentalWasmJsInterop
import kotlin.time.Duration.Companion.seconds
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.launch

private fun offer(ask: (String, String) -> String): Unit = js("{ window.ask = ask; window.started = true }")

/** What an ask that waits came to, where the script reads it. */
private fun note(what: String): Unit = js("{ (window.noted ??= []).push(what) }")

fun main() {
    val relay = testRelay()
    val niketsu = Running.start(video(), relay?.let { "127.0.0.1" }, relay)
    val bound = Bound(niketsu) { pickFolder(niketsu) }
    val words = words()
    val player = Film(niketsu)
    val waits = MainScope()
    offer { what, with ->
        val names = with.split('|')
        when (what) {
            "shown" -> return@offer bound.shown.toString()
            "words" -> return@offer words.toString()
            "playing" -> return@offer "${player.playing()} ${player.clock(3725.seconds)}"
            "join" -> bound.joinRoom(JoinForm(names[0], names[1], names[2]))
            "ready" -> bound.toggleReady()
            "say" -> bound.sendMessage(with)
            "play" -> bound.play(with)
            "add" -> bound.add(names)
            "move" -> bound.move(names.dropLast(1), names.last().ifEmpty { null })
            "remove" -> bound.remove(names)
            "undo" -> bound.undo()
            "folder" -> bound.addFolder()
            "resume" -> player.resume()
            "pause" -> player.pause()
            "seek" -> player.seek(with.toDouble().seconds)
            "search" -> waits.launch { note("found ${bound.search(with)} ${bound.searchPlaylist(with)}") }
            "recent" -> waits.launch { note("recent ${bound.recentlyAdded(Timespan.Day)}") }
            "clipboard" -> waits.launch { note("clipboard ${bound.addFromClipboard()}") }
            else -> return@offer "?"
        }
        ""
    }
}
