// Smoke.kt in the runtime of an Android. Run by android.sh, through
// app_process: there is no app, so the context is the one of the system, and
// the picture goes into memory.

import android.content.Context
import android.graphics.PixelFormat
import android.media.Image
import android.media.ImageReader
import android.os.Looper
import de.autumnal.niketsu.AndroidContext
import de.autumnal.niketsu.Screen
import de.autumnal.niketsu.SurfaceScreen
import kotlin.system.exitProcess

private const val WIDTH = 320
private const val HEIGHT = 240

object OnAndroid {
    @JvmStatic
    fun main(args: Array<String>) {
        val done = runCatching {
            AndroidContext.attach(systemContext())
            meet(args, ::draws)
        }
        done.onFailure { it.printStackTrace() }
        exitProcess(if (done.isSuccess) 0 else 1)
    }

    /** Two surfaces, as an app has another one whenever it comes back. */
    private suspend fun draws(screen: Screen) {
        val shown = SurfaceScreen(screen)
        for (surface in listOf("a surface", "the next surface")) {
            // mpv's picture is without an alpha
            ImageReader.newInstance(WIDTH, HEIGHT, PixelFormat.RGBX_8888, 3).use { reader ->
                shown.show(reader.surface)
                screen.resized(WIDTH.toUInt(), HEIGHT.toUInt())
                until("carol's mpv draws the clip on $surface") {
                    reader.acquireLatestImage()?.use { it.isClip() } ?: false
                }
                shown.hide()
            }
        }
    }

    private fun Image.isClip(): Boolean {
        val plane = planes[0]
        fun red(x: Int) =
            plane.buffer.get(HEIGHT / 2 * plane.rowStride + x * plane.pixelStride).toInt() and 0xff
        return red(WIDTH / 4) > 200 && red(WIDTH * 3 / 4) < 50
    }

    private fun systemContext(): Context {
        Looper.prepareMainLooper()
        val threads = Class.forName("android.app.ActivityThread")
        val thread = threads.getMethod("systemMain").invoke(null)
        return threads.getMethod("getSystemContext").invoke(thread) as Context
    }
}
