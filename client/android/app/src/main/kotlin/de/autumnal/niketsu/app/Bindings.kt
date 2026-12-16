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
import de.autumnal.niketsu.forTheRoom
import de.autumnal.niketsu.noSubtitles
import de.autumnal.niketsu.onlyForYou
import de.autumnal.niketsu.paneTitle
import de.autumnal.niketsu.playerControlLabel
import de.autumnal.niketsu.playingMark
import de.autumnal.niketsu.programName
import de.autumnal.niketsu.skip
import de.autumnal.niketsu.speedName
import de.autumnal.niketsu.speeds
import de.autumnal.niketsu.ui.Asks
import de.autumnal.niketsu.ui.ChatLine
import de.autumnal.niketsu.ui.Field
import de.autumnal.niketsu.ui.JoinForm
import de.autumnal.niketsu.ui.PlaylistVideo
import de.autumnal.niketsu.ui.Said
import de.autumnal.niketsu.ui.Shown
import de.autumnal.niketsu.ui.Speed
import de.autumnal.niketsu.ui.Tone
import de.autumnal.niketsu.ui.User
import de.autumnal.niketsu.ui.Words
import de.autumnal.niketsu.videoCount
import kotlin.time.ExperimentalTime
import kotlin.time.toKotlinDuration
import kotlin.time.toKotlinInstant

// What the bindings say, as the screens take it. Nothing is decided here.

internal fun words() = Words(
    niketsu = programName(),
    menu = actionLabel(Action.OPEN_MENU),
    joinRoom = actionLabel(Action.JOIN_ROOM),
    back = actionLabel(Action.BACK),
    ready = actionLabel(Action.SET_READY),
    play = actionLabel(Action.PLAY),
    remove = actionLabel(Action.REMOVE),
    showFullName = actionLabel(Action.SHOW_FULL_NAME),
    undo = actionLabel(Action.UNDO_PLAYLIST_CHANGE),
    redo = actionLabel(Action.REDO_PLAYLIST_CHANGE),
    streamFromUser = actionLabel(Action.STREAM_FROM_USER),
    sendMessage = actionLabel(Action.SEND_MESSAGE),
    resume = playerControlLabel(PlayerControl.RESUME),
    pause = playerControlLabel(PlayerControl.PAUSE),
    position = playerControlLabel(PlayerControl.POSITION),
    skipBack = playerControlLabel(PlayerControl.SKIP_BACK),
    skipForward = playerControlLabel(PlayerControl.SKIP_FORWARD),
    skip = skip().toKotlinDuration(),
    fullScreen = playerControlLabel(PlayerControl.FULL_SCREEN),
    leaveFullScreen = playerControlLabel(PlayerControl.LEAVE_FULL_SCREEN),
    playback = playerControlLabel(PlayerControl.PLAYBACK),
    forTheRoom = forTheRoom(),
    onlyForYou = onlyForYou(),
    speed = playerControlLabel(PlayerControl.SPEED),
    speeds = speeds().map { Speed(it, speedName(it)) },
    audio = playerControlLabel(PlayerControl.AUDIO),
    subtitles = playerControlLabel(PlayerControl.SUBTITLES),
    noSubtitles = noSubtitles(),
    playlist = paneTitle(Pane.PLAYLIST),
    chat = paneTitle(Pane.CHAT),
    users = paneTitle(Pane.USERS),
    username = field(TextField.USERNAME),
    room = field(TextField.ROOM),
    password = field(TextField.PASSWORD),
    message = field(TextField.MESSAGE),
    playingMark = playingMark(),
    videoCount = { videoCount(it.toUInt()) },
)

private fun field(field: TextField) = Field(fieldLabel(field), fieldPlaceholder(field))

@OptIn(ExperimentalTime::class)
internal fun State.shown(): Shown {
    val settings = settings()
    return Shown(
        inRoom = inRoom(),
        room = room().shown(),
        roomNote = roomNote().shown(),
        roomFailure = roomFailure()?.shown(),
        ready = ready(),
        users = users().map { User(it.name, it.isMe, it.status.shown(), it.markers) },
        playlist = playlist().map {
            PlaylistVideo(it.name, it.playing, it.tone.shown(), it.mark?.shown())
        },
        playlistNote = playlistNote()?.shown(),
        playlistPlace = playlistPlace(),
        canUndo = canUndo(),
        canRedo = canRedo(),
        playing = playing(),
        canStream = canStream(),
        chat = chat().map {
            val written = it.written.toKotlinInstant()
            ChatLine(it.time, it.author, it.text, it.tone.shown(), it.own, it.overVideo, written)
        },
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

    override fun remove(videos: List<String>) = niketsu.removeVideos(videos)

    override fun move(videos: List<String>, before: String?) = niketsu.moveVideos(videos, before)

    override fun undo() = niketsu.undoPlaylistChange()

    override fun redo() = niketsu.redoPlaylistChange()

    override fun streamFromUser() = niketsu.streamFromUser()
}
