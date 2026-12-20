package de.autumnal.niketsu.ui

import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.InternalComposeUiApi
import androidx.compose.ui.LocalSystemTheme
import androidx.compose.ui.SystemTheme
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.PointerType
import androidx.compose.ui.unit.Density
import java.io.File
import kotlin.test.Test
import kotlin.time.Duration
import kotlin.time.Duration.Companion.milliseconds
import kotlin.time.Duration.Companion.seconds

/**
 * The screens on the scene, to look at: `PICTURES=folder gradle :ui:jvmTest
 * --tests '*Pictures'`. It holds nothing: how a screen looks is for a person.
 */
class Pictures {
    @Test
    fun `the screens as pictures`() {
        val folder = File(System.getenv("PICTURES") ?: return).apply { mkdirs() }
        val picture = Offset(60f, 250f)
        // the glyphs at the end of the room's bar, below the row with the video's name
        val playlist = Offset(580f, 625f)
        val users = Offset(668f, 625f)
        // above the playlist
        val search = Offset(396f, 716f)
        val add = Offset(676f, 716f)
        for (dark in listOf(true, false)) {
            fun draw(
                name: String,
                shown: Shown,
                touches: List<Offset?> = emptyList(),
                loaded: Boolean = true,
                window: Window = Upright,
            ) {
                val file = File(folder, "$name-${if (dark) "dark" else "light"}.png")
                picture(file, shown, loaded, dark, touches, window)
            }
            draw("chat", inRoom)
            draw("playlist", inRoom, listOf(playlist))
            draw("playlist-picked", inRoom, listOf(playlist, null, Offset(300f, 800f), Offset(300f, 960f)))
            draw("users", inRoom, listOf(users))
            draw("controls", inRoom, listOf(picture))
            // beside Ready, in the row with the video's name
            draw("playback", inRoom, listOf(Offset(458f, 537f)))
            draw("stream", inRoom, loaded = false)
            draw("no-room", keptOut)
            draw("joining", joins)
            draw("menu", inRoom, listOf(Offset(676f, 44f)))
            val menu = Offset(676f, 44f)
            draw("library", inRoom, listOf(menu, Offset(200f, 230f)))
            draw("themes", inRoom, listOf(menu, Offset(200f, 350f)))
            draw("settings", inRoom, listOf(menu, Offset(200f, 470f)))
            draw("help", inRoom, listOf(menu, Offset(200f, 590f)))
            draw("saved", inRoom, listOf(playlist, add, Offset(540f, 240f), Offset(200f, 350f)))
            draw("search", inRoom, listOf(playlist, search))
            draw("add", inRoom, listOf(playlist, add, Offset(300f, 500f), Offset(300f, 660f)))
            draw("add-no-folders", inRoom.copy(folders = emptyList(), library = "0 videos"), listOf(playlist, add))
            val shares = inRoom.copy(sharing = true, sharingNote = Said("Sharing", Tone.Good))
            draw("sharing", shares)
            draw("small", inRoom, window = Window(720, 1100))
            draw("tablet", inRoom, window = Window(2360, 1640))
            // the sizes of the pictures of the page that check.sh takes
            draw("page-narrow", inRoom, window = Window(780, 1560))
            draw("page-wide", inRoom, window = Window(2560, 1600))
        }
        picture(File(folder, "tokyo.png"), inRoom, true, true, emptyList(), Upright, TokyoNight)
        // filled by its button, at the bottom right of the picture, and touched again for the controls
        val fill = listOf(picture, Offset(1556f, 452f), picture)
        picture(File(folder, "full-screen.png"), inRoom, true, true, fill, Window(1600, 1000))
        picture(File(folder, "alone.png"), inRoom, true, true, emptyList(), Sideways)
        picture(File(folder, "alone-controls.png"), inRoom, true, true, listOf(picture), Sideways)
        val lost = inRoom.copy(inRoom = false, room = keptOut.room, roomFailure = keptOut.roomFailure)
        picture(File(folder, "alone-lost.png"), lost, true, true, emptyList(), Sideways)
    }

    /** In pixels, two to a dp. */
    private class Window(val width: Int, val height: Int)

    private val Upright = Window(720, 1500)
    private val Sideways = Window(1600, 720)

    /** Each of [touches] is a short one, but the one after a null is held. */
    @OptIn(InternalComposeUiApi::class)
    private fun picture(
        file: File,
        shown: Shown,
        loaded: Boolean,
        dark: Boolean,
        touches: List<Offset?>,
        window: Window,
        chosen: Theme? = null,
    ) {
        val theme = if (dark) SystemTheme.Dark else SystemTheme.Light
        val scene = ImageComposeScene(window.width, window.height, Density(2f)) {
            CompositionLocalProvider(LocalSystemTheme provides theme) {
                val look = remember { StillLook(chosen) }
                NiketsuTheme(words, look) {
                    Niketsu(shown.now(), words, Asked(), StillPlayer(loaded), StillDisplay(), look)
                }
            }
        }
        var now = 0L
        fun rest(time: Duration) = repeat((time / 50.milliseconds).toInt()) {
            now += 50
            scene.render(now * 1_000_000)
        }
        rest(200.milliseconds)
        var held = false
        for (touch in touches) {
            if (touch == null) {
                held = true
                continue
            }
            scene.sendPointerEvent(PointerEventType.Press, touch, timeMillis = now, type = PointerType.Touch)
            // a held touch is told by the clock on the wall
            if (held) Thread.sleep(1_000)
            rest(50.milliseconds)
            scene.sendPointerEvent(PointerEventType.Release, touch, timeMillis = now, type = PointerType.Touch)
            // until what moves has come to rest
            rest(1.seconds)
            held = false
        }
        rest(1.seconds)
        file.writeBytes(scene.render(now * 1_000_000).encodeToData()!!.bytes)
        scene.close()
    }
}
