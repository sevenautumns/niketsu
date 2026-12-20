// The page: niketsu started on its <video>, and the screens of the app drawn
// over it. What is the browser's own, the window, its full screen, a dialog
// for a folder and what it keeps, is here; nothing is laid out here.
@file:OptIn(ExperimentalWasmJsInterop::class)

package de.autumnal.niketsu.web

import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.backhandler.LocalBackGestureDispatcher
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.window.ComposeViewport
import de.autumnal.niketsu.ui.Display
import de.autumnal.niketsu.ui.Look
import de.autumnal.niketsu.ui.Niketsu
import de.autumnal.niketsu.ui.NiketsuTheme
import de.autumnal.niketsu.ui.Theme
import kotlin.js.ExperimentalWasmJsInterop

/** The port of a relay on this machine, which a test names in the address: `?ws=PORT`. */
internal fun testRelay(): Int? = js("+new URLSearchParams(location.search).get('ws') || null")

private fun fullScreen(on: Boolean): Unit = js(
    """{
        if (on && !document.fullscreenElement) document.documentElement.requestFullscreen().catch(() => {});
        if (!on && document.fullscreenElement) document.exitFullscreen();
    }""",
)

/** The screens have drawn: the name the page showed before them goes. */
private fun drawn(): Unit = js("document.getElementById('name')?.remove()")

private fun whenFullScreenLeft(left: () -> Unit): Unit =
    js("document.addEventListener('fullscreenchange', () => { if (!document.fullscreenElement) left() })")

/**
 * Has the user pick a folder, whose videos come into the library under the
 * name the browser gives it. The library gives the addresses back itself.
 */
internal fun pickFolder(niketsu: Running): Unit = js(
    """{
        const pick = document.createElement('input');
        pick.type = 'file';
        pick.webkitdirectory = true;
        pick.onchange = () => {
            const files = [...pick.files];
            if (!files.length) return;
            const folder = files[0].webkitRelativePath.split('/')[0];
            niketsu.add_folder(folder, files.map(file => file.name),
                files.map(file => URL.createObjectURL(file)), files.map(file => file.lastModified));
        };
        pick.click();
    }""",
)

private fun kept(key: String): String? = js("localStorage.getItem(key)")

private fun keep(key: String, value: String?): Unit =
    js("{ if (value === null) localStorage.removeItem(key); else localStorage.setItem(key, value) }")

private const val THEME = "niketsu/theme"

/** The theme that was chosen, kept by its name by the browser, as the app keeps it. */
private class KeptLook(themes: List<Theme>) : Look {
    override var theme by mutableStateOf(kept(THEME)?.let { name -> themes.find { it.name == name } })
        private set

    override fun choose(theme: Theme?) {
        this.theme = theme
        // without a name nothing is kept, which is the same as the system
        keep(THEME, theme?.name)
    }
}

/**
 * The window of a browser: nothing of it is turned, and it has no small one.
 * Its full screen is the browser's, asked for where the user filled the
 * screen and not where the window is low, which then would be low no more;
 * the browser leaving it, on Esc, is going [back] from the video alone.
 */
private class Window(back: () -> Unit) : Display {
    private var filled = false

    init {
        whenFullScreenLeft {
            if (filled) {
                filled = false
                back()
            }
        }
    }

    override val small = false

    override fun turn(sideways: Boolean) = Unit

    override fun bars(shown: Boolean) = Unit

    override fun fill(on: Boolean) {
        filled = on
        fullScreen(on)
    }

    override fun picture(place: Rect) = Unit

    override fun ground(light: Boolean) = Unit
}

@OptIn(ExperimentalComposeUiApi::class)
fun main() {
    val relay = testRelay()
    val niketsu = Running.start(video(), relay?.let { "127.0.0.1" }, relay)
    val bound = Bound(niketsu) { pickFolder(niketsu) }
    val words = words()
    val look = KeptLook(words.themes)
    val player = Film(niketsu)
    val back = Back()
    val window = Window(back::back)
    ComposeViewport("screens") {
        LaunchedEffect(Unit) {
            withFrameNanos {}
            drawn()
        }
        CompositionLocalProvider(LocalBackGestureDispatcher provides back) {
            WithFonts { NiketsuTheme(words, look) { Niketsu(bound.shown, words, bound, player, window, look) } }
        }
    }
}
