package de.autumnal.niketsu.app

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import de.autumnal.niketsu.Niketsu
import de.autumnal.niketsu.StartException
import de.autumnal.niketsu.states
import de.autumnal.niketsu.ui.Niketsu as Screens
import de.autumnal.niketsu.ui.NiketsuTheme
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map

/** The screen. What it shows is the process's. */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val app = application as NiketsuApp
        setContent {
            NiketsuTheme {
                val started by produceState<Result<Niketsu>?>(null) {
                    value = try {
                        Result.success(app.niketsu.await())
                    } catch (failed: StartException) {
                        Result.failure(failed)
                    }
                }
                started?.onSuccess { Running(it) }?.onFailure {
                    Text(it.message.orEmpty(), Modifier.safeDrawingPadding())
                }
            }
        }
    }
}

@Composable
private fun Running(niketsu: Niketsu) {
    val states = remember(niketsu) {
        niketsu.states().map { state -> state.use { it.shown() } }.conflate().flowOn(Dispatchers.Default)
    }
    val shown by states.collectAsStateWithLifecycle(initialValue = null)
    val words = remember { words() }
    val asks = remember(niketsu) { Asked(niketsu) }
    // it is there: the app brings no player of its own
    val player = remember(niketsu) { MpvPlayer(checkNotNull(niketsu.screen())) }
    shown?.let {
        Bars(shown = it.playing == null || !isSideways())
        Screens(it, words, asks, player)
    }
}

@Composable
private fun isSideways() =
    LocalConfiguration.current.run { screenWidthDp > screenHeightDp }

/** Android's own bars: a video that is alone on the screen has all of it. */
@Composable
private fun Bars(shown: Boolean) {
    val window = LocalActivity.current?.window ?: return
    LaunchedEffect(shown) {
        val bars = WindowCompat.getInsetsController(window, window.decorView)
        bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        val all = WindowInsetsCompat.Type.systemBars()
        if (shown) bars.show(all) else bars.hide(all)
    }
}
