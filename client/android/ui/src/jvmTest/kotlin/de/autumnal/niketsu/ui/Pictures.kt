package de.autumnal.niketsu.ui

import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.InternalComposeUiApi
import androidx.compose.ui.LocalSystemTheme
import androidx.compose.ui.SystemTheme
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.unit.Density
import java.io.File
import kotlin.test.Test
import kotlin.time.Duration.Companion.seconds

/**
 * The screens on the scene, to look at: `PICTURES=folder gradle :ui:jvmTest
 * --tests '*Pictures'`. It holds nothing: how a screen looks is for a person.
 */
class Pictures {
    @Test
    fun `the screens as pictures`() {
        val folder = File(System.getenv("PICTURES") ?: return).apply { mkdirs() }
        for (dark in listOf(true, false)) {
            val theme = if (dark) "dark" else "light"
            fun draw(name: String, shown: Shown, loaded: Boolean = true, touch: Offset? = null) =
                picture(File(folder, "$name-$theme.png"), shown, loaded, dark, touch)
            draw("join", alone)
            draw("playlist", inRoom, loaded = false, touch = Offset(300f, 830f))
            draw("chat", inRoom, touch = Offset(360f, 646f))
            draw("users", inRoom, touch = Offset(600f, 646f))
            draw("alone", alone.copy(joinsOnStart = true))
            draw("kept-out", keptOut)
        }
        picture(File(folder, "sideways.png"), inRoom, true, true, Offset(700f, 300f), 1440, 720)
    }

    @OptIn(InternalComposeUiApi::class)
    private fun picture(
        file: File,
        shown: Shown,
        loaded: Boolean,
        dark: Boolean,
        touch: Offset?,
        width: Int = 720,
        height: Int = 1440,
    ) {
        val theme = if (dark) SystemTheme.Dark else SystemTheme.Light
        val scene = ImageComposeScene(width, height, Density(2f)) {
            CompositionLocalProvider(LocalSystemTheme provides theme) {
                NiketsuTheme { Niketsu(shown, words, Asked(), StillPlayer(loaded)) }
            }
        }
        scene.render()
        touch?.let {
            scene.sendPointerEvent(PointerEventType.Press, it)
            scene.sendPointerEvent(PointerEventType.Release, it)
        }
        // until what moves has come to rest
        var now = 0.seconds
        repeat(60) {
            now += 0.05.seconds
            scene.render(now.inWholeNanoseconds)
        }
        file.writeBytes(scene.render(now.inWholeNanoseconds).encodeToData()!!.bytes)
        scene.close()
    }
}
