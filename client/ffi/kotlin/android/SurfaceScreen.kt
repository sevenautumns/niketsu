package de.autumnal.niketsu

import android.view.Surface
import android.view.SurfaceHolder

/**
 * Shows the picture of niketsu's player on a `SurfaceView`, whose holder it
 * is added to: `view.holder.addCallback(SurfaceScreen(screen))`.
 */
class SurfaceScreen(private val screen: Screen) : SurfaceHolder.Callback {
    private var window = 0L

    override fun surfaceCreated(holder: SurfaceHolder) = show(holder.surface)

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) =
        screen.resized(width.toUInt(), height.toUInt())

    override fun surfaceDestroyed(holder: SurfaceHolder) = hide()

    /** Draws into `surface`, for an app with one of its own, until [hide]. */
    fun show(surface: Surface) {
        hide()
        window = SurfaceReference.hold(surface)
        screen.show(window)
    }

    /** The surface may be released once this returns. */
    fun hide() {
        if (window == 0L) return
        screen.hide()
        SurfaceReference.release(window)
        window = 0L
    }
}

/** A surface as mpv takes it: the pointer of a global reference. */
internal object SurfaceReference {
    init {
        System.loadLibrary("niketsu_ffi")
    }

    @JvmStatic external fun hold(surface: Surface): Long

    @JvmStatic external fun release(reference: Long)
}
