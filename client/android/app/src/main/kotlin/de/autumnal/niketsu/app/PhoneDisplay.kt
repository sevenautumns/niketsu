package de.autumnal.niketsu.app

import android.app.Activity
import android.content.pm.ActivityInfo
import android.view.OrientationEventListener
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.geometry.Rect
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import de.autumnal.niketsu.ui.Display

/** How far from upright a phone still counts as held upright, in degrees. */
private const val LEANS = 30

/** The screen of the phone, as `activity` may turn and fill it. */
internal class PhoneDisplay(
    private val activity: Activity,
    private val placed: (Rect) -> Unit,
) : Display {
    override var small by mutableStateOf(activity.isInPictureInPictureMode)

    /**
     * Holds the screen upright until the phone is as well: let go of before,
     * it would turn sideways again at once.
     */
    private val untilUpright = object : OrientationEventListener(activity) {
        override fun onOrientationChanged(degrees: Int) {
            if (degrees == ORIENTATION_UNKNOWN) return
            if (degrees <= LEANS || degrees >= 360 - LEANS) letGo()
        }
    }

    override fun turn(sideways: Boolean) {
        untilUpright.disable()
        when {
            sideways -> hold(ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE)
            untilUpright.canDetectOrientation() -> {
                hold(ActivityInfo.SCREEN_ORIENTATION_PORTRAIT)
                untilUpright.enable()
            }
            else -> letGo()
        }
    }

    private fun letGo() {
        untilUpright.disable()
        hold(ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED)
    }

    private fun hold(orientation: Int) {
        activity.requestedOrientation = orientation
    }

    private val bars = activity.window.let { WindowCompat.getInsetsController(it, it.decorView) }

    override fun bars(shown: Boolean) {
        bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        val all = WindowInsetsCompat.Type.systemBars()
        if (shown) bars.show(all) else bars.hide(all)
    }

    // turned and without its bars, a phone's screen is the video's already
    override fun fill(on: Boolean) = Unit

    override fun picture(place: Rect) = placed(place)

    override fun ground(light: Boolean) {
        bars.isAppearanceLightStatusBars = light
        bars.isAppearanceLightNavigationBars = light
    }
}
