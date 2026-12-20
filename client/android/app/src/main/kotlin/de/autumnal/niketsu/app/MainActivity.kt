package de.autumnal.niketsu.app

import android.Manifest
import android.content.ClipboardManager
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.LifecycleStartEffect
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
    private val display by lazy { PhoneDisplay(this, small::grownFrom) }
    private val small by lazy { SmallWindow(this) }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val app = application as NiketsuApp
        setContent {
            NiketsuTheme(app.words, app.look) {
                val started by produceState<Result<Niketsu>?>(null) {
                    value = try {
                        Result.success(app.niketsu.await())
                    } catch (failed: StartException) {
                        Result.failure(failed)
                    }
                }
                started?.onSuccess { Running(it, app, display, small) }?.onFailure {
                    Text(it.message.orEmpty(), Modifier.safeDrawingPadding())
                }
            }
        }
    }

    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        small.leave()
    }

    override fun onPictureInPictureModeChanged(isInPictureInPictureMode: Boolean, newConfig: Configuration) {
        super.onPictureInPictureModeChanged(isInPictureInPictureMode, newConfig)
        display.small = isInPictureInPictureMode
    }
}

@Composable
private fun Running(niketsu: Niketsu, app: NiketsuApp, display: PhoneDisplay, small: SmallWindow) {
    val documents = app.documents
    val activity = checkNotNull(LocalActivity.current)
    val states = remember(niketsu) {
        niketsu.states().map { state -> state.use { it.shown(documents) } }.conflate().flowOn(Dispatchers.Default)
    }
    val shown by states.collectAsStateWithLifecycle(initialValue = null)
    // the system's picker lies over niketsu then, which its user has not left
    var picks by remember { mutableStateOf(false) }
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { folder ->
        picks = false
        folder?.let {
            documents.keep(it)
            niketsu.changeFolders((niketsu.folders() + it.toString()).distinct())
        }
    }
    val asks = remember(niketsu) {
        Asked(niketsu, documents, activity.getSystemService(ClipboardManager::class.java)) {
            picks = true
            picker.launch(null)
        }
    }
    // it is there: the app brings no player of its own
    val screen = remember(niketsu) { checkNotNull(niketsu.screen()) }
    val player = remember(screen) { MpvPlayer(screen) }
    LaunchedEffect(screen) { small.follow(screen) }
    LifecycleStartEffect(niketsu) {
        onStopOrDispose { if (!picks && !activity.isChangingConfigurations) niketsu.unseen() }
    }
    shown?.let { InBackground(it.inRoom) }
    shown?.let {
        Screens(it, app.words, asks, player, display, app.look)
    }
}

/**
 * The user sees the video no more: the phone is locked, or niketsu was left
 * and its small window closed. They pause, and are not ready until they say so.
 */
private fun Niketsu.unseen() {
    val screen = checkNotNull(screen())
    when {
        screen.playback() == Playback.Plays -> screen.pause()
        state().use { it.ready() } -> toggleReady()
    }
}

/** From the first room on niketsu goes on in the background, and says so where it may. */
@Composable
private fun InBackground(inRoom: Boolean) {
    val context = LocalContext.current
    LifecycleStartEffect(inRoom) {
        if (inRoom) RoomService.start(context)
        onStopOrDispose {}
    }
    // without a yes the room goes on all the same, only nothing says so
    val asked = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {}
    LaunchedEffect(inRoom) {
        if (!inRoom || Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return@LaunchedEffect
        val notify = Manifest.permission.POST_NOTIFICATIONS
        if (context.checkSelfPermission(notify) != PackageManager.PERMISSION_GRANTED) asked.launch(notify)
    }
}
