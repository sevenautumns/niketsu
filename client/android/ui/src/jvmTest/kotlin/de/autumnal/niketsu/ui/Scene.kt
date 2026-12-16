@file:OptIn(ExperimentalTime::class)

package de.autumnal.niketsu.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import kotlin.time.Clock
import kotlin.time.Duration
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds
import kotlin.time.ExperimentalTime

// A room that holds still, and writes down what it is asked for. The words
// are core's, again: the bindings are not here.

internal val words = Words(
    niketsu = "niketsu",
    menu = "Menu",
    joinRoom = "Join room",
    back = "Back",
    ready = "Ready",
    play = "Play",
    remove = "Remove",
    showFullName = "Show full name",
    undo = "Undo",
    redo = "Redo",
    streamFromUser = "Stream from another user",
    shareVideo = "Share this video",
    addToPlaylist = "Add to playlist",
    addFromClipboard = "Add from clipboard",
    libraryFolders = "Library folders",
    addFolder = "Add folder",
    removeFolder = "Remove folder",
    rescanLibrary = "Rescan library",
    stopScan = "Stop scan",
    sendMessage = "Send message",
    resume = "Resume",
    pause = "Pause",
    position = "Position",
    skipBack = "Back 10 seconds",
    skipForward = "Forward 10 seconds",
    skip = 10.seconds,
    fullScreen = "Full screen",
    leaveFullScreen = "Leave full screen",
    playback = "Playback",
    forTheRoom = "For the whole room",
    onlyForYou = "Only for you",
    speed = "Speed",
    speeds = listOf("0.5", "0.75", "1", "1.25", "1.5", "2").map { Speed(it.toDouble(), "$it×") },
    audio = "Audio",
    subtitles = "Subtitles",
    noSubtitles = "None",
    playlist = "Playlist",
    chat = "Chat",
    users = "Users",
    username = Field("Username", "Your name in the room"),
    room = Field("Room", "Room name"),
    password = Field("Password", "Room password, if it has one"),
    message = Field("Message", "Message to the room"),
    librarySearch = Field("Search library", "Part of a name"),
    playingMark = "▶",
    videoCount = { if (it == 1) "1 video" else "$it videos" },
    foundNote = { if (it == 0) Said("Nothing found", Tone.Muted) else null },
)

internal val alone = Shown(
    inRoom = false,
    room = Said("Not in a room", Tone.Warning),
    roomNote = Said("0 users", Tone.Muted),
    roomFailure = null,
    ready = false,
    users = emptyList(),
    playlist = emptyList(),
    playlistNote = null,
    playlistPlace = "0 videos",
    canUndo = false,
    canRedo = false,
    playing = null,
    canStream = false,
    canShare = false,
    sharing = false,
    sharingNote = null,
    library = "0 videos",
    scanning = false,
    folders = emptyList(),
    chat = emptyList(),
    joinForm = JoinForm("", "", ""),
    joinsOnStart = false,
)

private fun video(name: String, missing: Boolean = false) = PlaylistVideo(
    name,
    playing = false,
    if (missing) Tone.Warning else Tone.Normal,
    if (missing) Said("!", Tone.Warning) else null,
)

private fun user(name: String, ready: Boolean, isMe: Boolean, vararg markers: String) = User(
    name,
    isMe,
    if (ready) Said("Ready", Tone.Good) else Said("Not ready", Tone.Warning),
    markers.toList(),
)

internal const val PLAYS = "Harbour Lights - 02.mkv"

internal fun line(text: String, author: String? = null, tone: Tone = Tone.Muted, over: Boolean = false) =
    ChatLine("20:15", author, text, tone, own = author == "bob", overVideo = over, Clock.System.now())

internal val inRoom = alone.copy(
    inRoom = true,
    room = Said("Room lounge", Tone.Normal),
    roomNote = Said("1 of 3 not ready: carol", Tone.Warning),
    ready = true,
    users = listOf(
        user("alice", ready = true, isMe = false, "host", "shares this video"),
        user("bob", ready = true, isMe = true, "you"),
        user("carol", ready = false, isMe = false),
    ),
    playlist = listOf(
        video("Harbour Lights - 01.mkv"),
        video(PLAYS, missing = true).copy(playing = true, tone = Tone.Accent),
        video("Harbour Lights - 03.mkv", missing = true),
        video("The Lamplighter's Long Way Home Through the Winter City - Director's Cut.mkv"),
    ),
    playlistNote = Said("2 not in your library", Tone.Warning),
    playlistPlace = "2 of 4",
    canUndo = true,
    playing = PLAYS,
    canStream = true,
    library = "128 videos",
    folders = listOf(
        Folder("content://series", "Series", "Internal shared storage/Movies"),
        Folder("content://films", "Films", "SD card"),
    ),
    chat = listOf(
        line("bob joined the room"),
        line("ready when you are", "alice", Tone.Normal),
        line("one moment, I am still looking for the good headphones", "bob", Tone.Normal),
        line("alice paused playback", over = true),
        line("Nobody in the room shares this video.", tone = Tone.Error, over = true),
    ),
    joinsOnStart = true,
)

/** With a chat that was written just now. */
internal fun Shown.now() = copy(chat = chat.map { it.copy(written = Clock.System.now()) })

internal val keptOut = alone.copy(
    roomFailure = Said("Could not establish a direct connection to the host", Tone.Warning),
    joinsOnStart = true,
)

/** What the library holds, which is found by a part of its name. */
private val library = (1..12).map { "Night Ferry - %02d.mkv".format(it) } + PLAYS + "A Short Film About Rain.webm"

internal class Asked : Asks {
    val asked = mutableListOf<String>()

    /** What is wrong with what the clipboard holds. */
    var refused: Said? = null

    override fun joinRoom(form: JoinForm) = ask("join $form")

    override fun toggleReady() = ask("ready")

    override fun sendMessage(message: String) = ask("say $message")

    override fun play(video: String) = ask("play $video")

    override fun remove(videos: List<String>) = ask("remove $videos")

    override fun move(videos: List<String>, before: String?) = ask("move $videos before $before")

    override fun undo() = ask("undo")

    override fun redo() = ask("redo")

    override fun streamFromUser() = ask("stream")

    override fun toggleSharing() = ask("share")

    override suspend fun search(query: String) = library.mapNotNull { name ->
        val at = name.indexOf(query, ignoreCase = true)
        if (at < 0) null else Found(name, listOf(at until at + query.length).filter { query.isNotEmpty() })
    }

    override fun add(videos: List<String>) = ask("add $videos")

    override fun addFromClipboard(): Said? {
        ask("add from clipboard")
        return refused
    }

    override fun addFolder() = ask("add a folder")

    override fun removeFolder(id: String) = ask("remove folder $id")

    override fun rescanLibrary() = ask("rescan")

    override fun stopScan() = ask("stop scan")

    private fun ask(what: String) {
        asked += what
    }
}

internal class StillPlayer(loaded: Boolean) : Player {
    var now by mutableStateOf(if (loaded) Playing(12.minutes, 24.minutes, paused = true, 1.0) else null)
    private var tracks = listOf(
        Track(TrackKind.Audio, 1, "Japanese", chosen = true),
        Track(TrackKind.Audio, 2, "English", chosen = false),
        Track(TrackKind.Subtitle, 1, "English: Signs", chosen = false),
        Track(TrackKind.Subtitle, 2, "German", chosen = true),
    )

    override fun playing() = now

    override fun resume() {
        now = now?.copy(paused = false)
    }

    override fun pause() {
        now = now?.copy(paused = true)
    }

    override fun seek(position: Duration) {
        now = now?.copy(position = position)
    }

    override fun setSpeed(speed: Double) {
        now = now?.copy(speed = speed)
    }

    override fun tracks() = if (now == null) emptyList() else tracks

    override fun choose(kind: TrackKind, id: Long?) {
        tracks = tracks.map { if (it.kind == kind) it.copy(chosen = it.id == id) else it }
    }

    override fun clock(position: Duration) =
        position.toComponents { minutes, seconds, _ -> "%d:%02d".format(minutes, seconds) }

    @Composable
    override fun Picture(modifier: Modifier) {
        val colours = listOf(Color(0xFF20304A), Color(0xFFC77B4A))
        Box(if (now == null) modifier else modifier.background(Brush.verticalGradient(colours)))
    }
}

/** A screen that says how it is held. */
internal class StillDisplay : Display {
    var sideways: Boolean? = null
    var bars = true

    override fun turn(sideways: Boolean) {
        this.sideways = sideways
    }

    override fun bars(shown: Boolean) {
        bars = shown
    }
}
