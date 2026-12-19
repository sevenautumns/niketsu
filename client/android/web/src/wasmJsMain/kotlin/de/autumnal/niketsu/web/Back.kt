// Back in a page. Compose's window of a browser tells BackHandler of
// nothing (1.9.3): this does, for Esc and for the browser's own Back, and is
// told by the window when the browser left its full screen.
@file:OptIn(ExperimentalWasmJsInterop::class, ExperimentalComposeUiApi::class)

package de.autumnal.niketsu.web

import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.backhandler.BackGestureDispatcher
import kotlin.js.ExperimentalWasmJsInterop

private fun listen(escaped: () -> Unit, popped: () -> Unit): Unit = js(
    """{
        addEventListener('keydown', event => { if (event.key === 'Escape') escaped() });
        addEventListener('popstate', () => popped());
    }""",
)

private fun enter(): Unit = js("history.pushState(null, '')")

private fun leave(): Unit = js("history.back()")

/**
 * Goes back where the screens can. While they can, the page has an entry of
 * the browser's history, which its Back takes away.
 */
internal class Back : BackGestureDispatcher() {
    private var entered = false

    init {
        listen(::back) {
            if (entered) {
                entered = false
                back()
                // until the screens have gone back, the next Back is theirs as well
                activeListenerChanged()
            }
        }
    }

    fun back() {
        activeListener?.run {
            onStarted()
            onCompleted()
        }
    }

    override fun activeListenerChanged() {
        val can = activeListener != null
        if (can && !entered) enter() else if (!can && entered) leave()
        entered = can
    }
}
