package de.autumnal.niketsu.app

import android.content.ClipboardManager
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
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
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
            NiketsuTheme(app.words, app.look) {
                val started by produceState<Result<Niketsu>?>(null) {
                    value = try {
                        Result.success(app.niketsu.await())
                    } catch (failed: StartException) {
                        Result.failure(failed)
                    }
                }
                started?.onSuccess { Running(it, app) }?.onFailure {
                    Text(it.message.orEmpty(), Modifier.safeDrawingPadding())
                }
            }
        }
    }
}

@Composable
private fun Running(niketsu: Niketsu, app: NiketsuApp) {
    val documents = app.documents
    val activity = checkNotNull(LocalActivity.current)
    val display = remember(activity) { PhoneDisplay(activity) }
    val states = remember(niketsu) {
        niketsu.states().map { state -> state.use { it.shown(documents) } }.conflate().flowOn(Dispatchers.Default)
    }
    val shown by states.collectAsStateWithLifecycle(initialValue = null)
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { folder ->
        folder?.let {
            documents.keep(it)
            niketsu.changeFolders((niketsu.folders() + it.toString()).distinct())
        }
    }
    val asks = remember(niketsu) {
        Asked(niketsu, documents, activity.getSystemService(ClipboardManager::class.java)) { picker.launch(null) }
    }
    // it is there: the app brings no player of its own
    val player = remember(niketsu) { MpvPlayer(checkNotNull(niketsu.screen())) }
    shown?.let {
        Screens(it, app.words, asks, player, display, app.look)
    }
}
