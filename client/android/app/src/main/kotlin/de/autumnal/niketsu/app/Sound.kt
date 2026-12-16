package de.autumnal.niketsu.app

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import de.autumnal.niketsu.Screen
import kotlin.time.Duration.Companion.milliseconds
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.dropWhile
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.map

/** How often it is looked whether the player plays. */
private val LOOK = 500.milliseconds

/** What the player does with the video it has loaded, if it has one. */
internal enum class Playback { Nothing, Paused, Plays }

internal fun Screen.playback() = when (playing()?.paused) {
    null -> Playback.Nothing
    true -> Playback.Paused
    false -> Playback.Plays
}

/** What the player does, from now on: it does not say so by itself. */
internal fun Screen.playbacks(): Flow<Playback> = flow {
    while (true) {
        emit(playback())
        delay(LOOK)
    }
}.distinctUntilChanged()

/**
 * The sound of the phone, which the player shares with the other apps. It is
 * the user who pauses where another app takes it or the headphones are pulled,
 * and who goes on.
 */
internal class Sound(private val context: Context, private val screen: Screen) {
    private val manager = context.getSystemService(AudioManager::class.java)

    private val focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
        .setAudioAttributes(
            AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_MEDIA)
                .setContentType(AudioAttributes.CONTENT_TYPE_MOVIE)
                .build(),
        )
        .setOnAudioFocusChangeListener { change ->
            when (change) {
                AudioManager.AUDIOFOCUS_LOSS, AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> screen.pause()
            }
        }
        .build()

    private val pulled = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) = screen.pause()
    }

    /** Takes the sound while the player plays, until it is cancelled. */
    suspend fun share() = screen.playbacks()
        .map { it == Playback.Plays }
        .distinctUntilChanged()
        .dropWhile { plays -> !plays }
        .collect { plays -> if (plays) take() else release() }

    private fun take() {
        context.registerReceiver(pulled, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY))
        // somebody is on the phone
        if (manager.requestAudioFocus(focus) == AudioManager.AUDIOFOCUS_REQUEST_FAILED) screen.pause()
    }

    private fun release() {
        context.unregisterReceiver(pulled)
        manager.abandonAudioFocusRequest(focus)
    }
}
