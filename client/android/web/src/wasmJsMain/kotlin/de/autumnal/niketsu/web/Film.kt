// The player of a page: the one <video> of index.html, which lies under the
// canvas the screens are drawn on. Where the picture is, the canvas is
// cleared and the video laid there, so that what is drawn after it stands on
// the film. niketsu moves the video; what the user does goes through niketsu,
// which moves it and tells the room.
@file:OptIn(ExperimentalWasmJsInterop::class)

package de.autumnal.niketsu.web

import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.boundsInWindow
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import de.autumnal.niketsu.ui.Player
import de.autumnal.niketsu.ui.Playing
import de.autumnal.niketsu.ui.Track
import de.autumnal.niketsu.ui.TrackKind
import kotlin.js.ExperimentalWasmJsInterop
import kotlin.time.Duration
import kotlin.time.Duration.Companion.seconds

/** The video of the page. */
internal fun video(): JsAny = js("document.getElementById('film')")

private fun loaded(video: JsAny): Boolean = js("video.readyState >= 1")

private fun time(video: JsAny): Double = js("video.currentTime")

/** Not a number while it is not known, and endless for what has no end. */
private fun length(video: JsAny): Double = js("video.duration")

private fun paused(video: JsAny): Boolean = js("video.paused")

private fun speed(video: JsAny): Double = js("video.playbackRate")

/** In the pixels of the page, which are not those of the canvas. */
private fun lay(video: JsAny, left: Double, top: Double, width: Double, height: Double): Unit = js(
    """{
        const style = video.style;
        style.left = left + 'px'; style.top = top + 'px'; style.width = width + 'px'; style.height = height + 'px';
        style.visibility = width > 0 ? 'visible' : 'hidden';
    }""",
)

internal class Film(private val niketsu: Running) : Player {
    private val video = video()

    override fun playing(): Playing? {
        if (!loaded(video)) return null
        val length = length(video).takeIf { it.isFinite() }?.seconds
        return Playing(time(video).seconds, length, paused(video), speed(video))
    }

    override fun resume() = niketsu.user_resumes()

    override fun pause() = niketsu.user_pauses()

    override fun seek(position: Duration) = niketsu.user_seeks(position.inWholeMilliseconds / 1000.0)

    override fun setSpeed(speed: Double) = niketsu.user_sets_speed(speed)

    // which tracks a file has, a page is not told (Firefox)
    override fun tracks() = emptyList<Track>()

    override fun choose(kind: TrackKind, id: Long?) = Unit

    override fun clock(position: Duration) = clock(position.inWholeMilliseconds / 1000.0)

    @Composable
    override fun Picture(modifier: Modifier) {
        val density = LocalDensity.current.density.toDouble()
        DisposableEffect(Unit) { onDispose { lay(video, 0.0, 0.0, 0.0, 0.0) } }
        val placed = Modifier.onGloballyPositioned {
            val at = it.boundsInWindow()
            lay(video, at.left / density, at.top / density, at.width / density, at.height / density)
        }
        val hole = Modifier.drawBehind { drawRect(Color.Transparent, blendMode = BlendMode.Clear) }
        Box(modifier.then(placed).then(hole))
    }
}
