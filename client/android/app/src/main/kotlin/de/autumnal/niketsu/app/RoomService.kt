package de.autumnal.niketsu.app

import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.Bundle
import android.os.IBinder
import android.os.PowerManager
import de.autumnal.niketsu.Action
import de.autumnal.niketsu.Niketsu
import de.autumnal.niketsu.State
import de.autumnal.niketsu.actionLabel
import de.autumnal.niketsu.states
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch

private const val CHANNEL = "room"
private const val NOTICE = 1

/** What the notification and the buttons of a headset ask for. */
private const val RESUME = "resume"
private const val PAUSE = "pause"
private const val QUIT = "quit"

/** What the notification says. */
private data class Notice(val title: String, val text: String, val playback: Playback)

private fun State.notice(playback: Playback): Notice {
    val room = room().text
    val note = if (inRoom()) roomNote() else roomFailure()
    return playing()?.let { Notice(it, room, playback) } ?: Notice(room, note?.text.orEmpty(), playback)
}

/**
 * Keeps the process and its room while niketsu is not on the screen, from the
 * first room until niketsu is left: a room that is lost is joined again from
 * here as well, and Android lets no service start in the background.
 */
class RoomService : Service() {
    private val scope = MainScope()
    private val app get() = application as NiketsuApp
    private val manager by lazy { getSystemService(NotificationManager::class.java) }
    private val session by lazy { MediaSession(this, CHANNEL) }
    private val quit by lazy { actionLabel(Action.QUIT) }
    private var niketsu: Niketsu? = null

    /** The others in the room ping the phone, which is not to sleep over it. */
    private val awake by lazy {
        val power = getSystemService(PowerManager::class.java)
        power.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "niketsu:room")
    }

    override fun onBind(intent: Intent?): IBinder? = null

    // as long as the user is in the room, which nobody knows beforehand
    @SuppressLint("WakelockTimeout")
    override fun onCreate() {
        super.onCreate()
        val channel = NotificationChannel(CHANNEL, app.words.niketsu, NotificationManager.IMPORTANCE_LOW)
        manager.createNotificationChannel(channel)
        session.setCallback(Asked())
        // Android wants it within seconds, whatever there is to say
        stay(Notice(app.words.niketsu, "", Playback.Nothing))
        awake.acquire()
        scope.launch {
            val niketsu = app.niketsu.await().also { niketsu = it }
            val playbacks = checkNotNull(niketsu.screen()).playbacks()
            niketsu.states()
                .combine(playbacks) { state, playback -> state.notice(playback) }
                .distinctUntilChanged()
                .collect(::show)
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        intent?.action?.let(::ask)
        return START_NOT_STICKY
    }

    /** Swiped away among the recent apps, which closes niketsu. */
    override fun onTaskRemoved(rootIntent: Intent?) = stopSelf()

    override fun onDestroy() {
        scope.cancel()
        session.release()
        awake.release()
        super.onDestroy()
        // it stops only when niketsu is left
        app.end()
    }

    private fun ask(action: String) {
        when (action) {
            RESUME -> niketsu?.screen()?.play()
            PAUSE -> niketsu?.screen()?.pause()
            QUIT -> app.quit()
        }
    }

    private inner class Asked : MediaSession.Callback() {
        override fun onPlay() = ask(RESUME)

        override fun onPause() = ask(PAUSE)

        override fun onCustomAction(action: String, extras: Bundle?) = ask(action)
    }

    private fun stay(notice: Notice) {
        val shown = notification(notice)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            startForeground(NOTICE, shown, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        } else {
            startForeground(NOTICE, shown)
        }
    }

    private fun show(notice: Notice) {
        session.setMetadata(
            MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, notice.title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, notice.text)
                .build(),
        )
        session.setPlaybackState(state(notice.playback))
        session.isActive = notice.playback != Playback.Nothing
        manager.notify(NOTICE, notification(notice))
    }

    /** From Android 13 on the system draws the buttons from this. */
    private fun state(playback: Playback): PlaybackState {
        val (now, speed) = when (playback) {
            Playback.Nothing -> PlaybackState.STATE_NONE to 0f
            Playback.Paused -> PlaybackState.STATE_PAUSED to 0f
            Playback.Plays -> PlaybackState.STATE_PLAYING to 1f
        }
        val actions = PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE
        return PlaybackState.Builder()
            .setState(now, PlaybackState.PLAYBACK_POSITION_UNKNOWN, speed)
            .setActions(actions)
            .addCustomAction(QUIT, quit, R.drawable.quit)
            .build()
    }

    private fun notification(notice: Notice): Notification {
        val open = Intent(this, MainActivity::class.java)
        val builder = Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.resume)
            .setContentTitle(notice.title)
            .setContentText(notice.text)
            .setContentIntent(PendingIntent.getActivity(this, 0, open, PendingIntent.FLAG_IMMUTABLE))
            .setOngoing(true)
            .setShowWhen(false)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            builder.setForegroundServiceBehavior(Notification.FOREGROUND_SERVICE_IMMEDIATE)
        }
        val first = when (notice.playback) {
            Playback.Nothing -> null
            Playback.Paused -> button(R.drawable.resume, app.words.resume, RESUME)
            Playback.Plays -> button(R.drawable.pause, app.words.pause, PAUSE)
        }
        if (first != null) {
            val media = Notification.MediaStyle().setMediaSession(session.sessionToken)
            builder.addAction(first).setStyle(media.setShowActionsInCompactView(0))
        }
        return builder.addAction(button(R.drawable.quit, quit, QUIT)).build()
    }

    private fun button(icon: Int, name: String, action: String): Notification.Action {
        val asks = Intent(this, RoomService::class.java).setAction(action)
        val pressed = PendingIntent.getService(this, 0, asks, PendingIntent.FLAG_IMMUTABLE)
        return Notification.Action.Builder(Icon.createWithResource(this, icon), name, pressed).build()
    }

    companion object {
        /** To be called while niketsu is on the screen. */
        fun start(context: Context) {
            context.startForegroundService(Intent(context, RoomService::class.java))
        }
    }
}
