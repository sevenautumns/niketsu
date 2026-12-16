package de.autumnal.niketsu.app

import de.autumnal.niketsu.Action
import de.autumnal.niketsu.Niketsu
import de.autumnal.niketsu.Pane
import de.autumnal.niketsu.PlayerControl
import de.autumnal.niketsu.State
import de.autumnal.niketsu.TextField
import de.autumnal.niketsu.actionLabel
import de.autumnal.niketsu.fieldLabel
import de.autumnal.niketsu.fieldPlaceholder
import de.autumnal.niketsu.paneTitle
import de.autumnal.niketsu.playerControlLabel
import de.autumnal.niketsu.playingMark
import de.autumnal.niketsu.ui.Asks
import de.autumnal.niketsu.ui.ChatLine
import de.autumnal.niketsu.ui.Field
import de.autumnal.niketsu.ui.JoinForm
import de.autumnal.niketsu.ui.PlaylistVideo
import de.autumnal.niketsu.ui.Said
import de.autumnal.niketsu.ui.Shown
import de.autumnal.niketsu.ui.Tone
import de.autumnal.niketsu.ui.User
import de.autumnal.niketsu.ui.Words

// What the bindings say, as the screens take it. Nothing is decided here.

internal fun words() = Words(
    joinRoom = actionLabel(Action.JOIN_ROOM),
    back = actionLabel(Action.BACK),
    ready = actionLabel(Action.SET_READY),
    play = actionLabel(Action.PLAY),
    remove = actionLabel(Action.REMOVE),
    streamFromUser = actionLabel(Action.STREAM_FROM_USER),
    sendMessage = actionLabel(Action.SEND_MESSAGE),
    resume = playerControlLabel(PlayerControl.RESUME),
    pause = playerControlLabel(PlayerControl.PAUSE),
    position = playerControlLabel(PlayerControl.POSITION),
    playlist = paneTitle(Pane.PLAYLIST),
    chat = paneTitle(Pane.CHAT),
    users = paneTitle(Pane.USERS),
    username = field(TextField.USERNAME),
    room = field(TextField.ROOM),
    password = field(TextField.PASSWORD),
    message = field(TextField.MESSAGE),
    playingMark = playingMark(),
)

private fun field(field: TextField) = Field(fieldLabel(field), fieldPlaceholder(field))

internal fun State.shown(): Shown {
    val settings = settings()
    return Shown(
        room = room().shown(),
        roomFailure = roomFailure()?.shown(),
        ready = ready(),
        users = users().map { User(it.name, it.isMe, it.status.shown(), it.markers) },
        playlist = playlist().map {
            PlaylistVideo(it.name, it.playing, it.tone.shown(), it.mark?.shown())
        },
        playlistNote = playlistNote()?.shown(),
        playing = playing(),
        canStream = canStream(),
        chat = chat().map { ChatLine(it.time, it.author, it.text, it.tone.shown(), it.own) },
        joinForm = JoinForm(settings.username, settings.room, settings.password),
        joinsOnStart = settings.joinOnStart,
    )
}

private fun de.autumnal.niketsu.Said.shown() = Said(text, tone.shown())

private fun de.autumnal.niketsu.Tone.shown() = when (this) {
    de.autumnal.niketsu.Tone.NORMAL -> Tone.Normal
    de.autumnal.niketsu.Tone.MUTED -> Tone.Muted
    de.autumnal.niketsu.Tone.ACCENT -> Tone.Accent
    de.autumnal.niketsu.Tone.GOOD -> Tone.Good
    de.autumnal.niketsu.Tone.WARNING -> Tone.Warning
    de.autumnal.niketsu.Tone.ERROR -> Tone.Error
}

internal class Asked(private val niketsu: Niketsu) : Asks {
    override fun joinRoom(form: JoinForm) =
        niketsu.joinRoom(form.username, form.room, form.password)

    override fun toggleReady() = niketsu.toggleReady()

    override fun sendMessage(message: String) = niketsu.sendMessage(message)

    override fun play(video: String) = niketsu.play(video)

    override fun remove(video: String) = niketsu.removeVideos(listOf(video))

    override fun streamFromUser() = niketsu.streamFromUser()
}
