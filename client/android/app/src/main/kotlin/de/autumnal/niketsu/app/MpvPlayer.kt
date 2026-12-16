package de.autumnal.niketsu.app

import android.view.SurfaceView
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.viewinterop.AndroidView
import de.autumnal.niketsu.Screen
import de.autumnal.niketsu.SurfaceScreen
import de.autumnal.niketsu.clock
import de.autumnal.niketsu.trackName
import de.autumnal.niketsu.ui.Player
import de.autumnal.niketsu.ui.Playing
import de.autumnal.niketsu.ui.Track
import de.autumnal.niketsu.ui.TrackKind
import java.util.Locale
import kotlin.time.Duration
import kotlin.time.toJavaDuration
import kotlin.time.toKotlinDuration

/** niketsu's own player, its picture on a surface of Android's. */
internal class MpvPlayer(private val screen: Screen) : Player {
    override fun playing() = screen.playing()?.let {
        Playing(it.position.toKotlinDuration(), it.length?.toKotlinDuration(), it.paused, it.speed)
    }

    override fun resume() = screen.play()

    override fun pause() = screen.pause()

    override fun seek(position: Duration) = screen.seek(position.toJavaDuration())

    override fun setSpeed(speed: Double) = screen.setSpeed(speed)

    override fun tracks() = screen.tracks().map {
        // the rest of the app is in English as well
        val language = it.language?.let(Locale::forLanguageTag)?.getDisplayLanguage(Locale.ENGLISH)
        val name = trackName(it.id, it.title, language?.ifEmpty { null })
        Track(it.kind.shown(), it.id, name, it.chosen)
    }

    override fun choose(kind: TrackKind, id: Long?) = screen.choose(
        when (kind) {
            TrackKind.Audio -> de.autumnal.niketsu.TrackKind.AUDIO
            TrackKind.Subtitle -> de.autumnal.niketsu.TrackKind.SUBTITLE
        },
        id,
    )

    private fun de.autumnal.niketsu.TrackKind.shown() = when (this) {
        de.autumnal.niketsu.TrackKind.AUDIO -> TrackKind.Audio
        de.autumnal.niketsu.TrackKind.SUBTITLE -> TrackKind.Subtitle
    }

    override fun clock(position: Duration) = clock(position.toJavaDuration())

    @Composable
    override fun Picture(modifier: Modifier) = AndroidView(
        factory = { context ->
            SurfaceView(context).apply {
                holder.addCallback(SurfaceScreen(screen))
                // a phone does not go dark in front of a video
                keepScreenOn = true
            }
        },
        modifier,
    )
}
