package de.autumnal.niketsu.app

import android.app.Activity
import android.app.PictureInPictureParams
import android.content.pm.PackageManager
import android.graphics.Rect
import android.os.Build
import android.util.Rational
import androidx.compose.ui.geometry.Rect as ComposeRect
import androidx.compose.ui.graphics.toAndroidRect
import androidx.compose.ui.unit.roundToIntRect
import de.autumnal.niketsu.Screen

/** What most videos are. The window has no other shape than its picture. */
private val SHAPE = Rational(16, 9)

/**
 * The small window a playing video goes on in when niketsu is left. Its
 * buttons are the system's, which knows what they do from the media session.
 */
internal class SmallWindow(private val activity: Activity) {
    private val there =
        activity.packageManager.hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE)
    private var plays = false

    /** The part of the screen that becomes the window. */
    private var source: Rect? = null

    /** Follows what the player does, until it is cancelled. */
    suspend fun follow(screen: Screen) = screen.playbacks().collect {
        plays = it == Playback.Plays
        if (there) activity.setPictureInPictureParams(params())
    }

    /** The picture is at [place], of which the window shows the middle. */
    fun grownFrom(place: ComposeRect) {
        // where it is in the window itself is nothing to grow from
        if (!there || activity.isInPictureInPictureMode) return
        val shape = SHAPE.toFloat()
        val width = minOf(place.width, place.height * shape)
        val middle = place.center.run {
            ComposeRect(x - width / 2, y - width / shape / 2, x + width / 2, y + width / shape / 2)
        }
        val now = middle.roundToIntRect().toAndroidRect()
        if (now == source) return
        source = now
        activity.setPictureInPictureParams(params())
    }

    /** The user leaves niketsu. From Android 12 on the window comes by itself. */
    fun leave() {
        if (there && plays && Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
            activity.enterPictureInPictureMode(params())
        }
    }

    private fun params(): PictureInPictureParams {
        val params = PictureInPictureParams.Builder().setAspectRatio(SHAPE).setSourceRectHint(source)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) params.setAutoEnterEnabled(plays)
        return params.build()
    }
}
