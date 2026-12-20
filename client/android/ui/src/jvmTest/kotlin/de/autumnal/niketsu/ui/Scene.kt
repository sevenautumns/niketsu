@file:OptIn(ExperimentalTime::class)

package de.autumnal.niketsu.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import kotlin.time.Clock
import kotlin.time.Duration
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds
import kotlin.time.ExperimentalTime

// A room that holds still, and writes down what it is asked for. The words
// are core's, again: the bindings are not here. A test of theirs
// (`client/ffi/src/words.rs`) reads them and fails on one core does not say.

private val Light = Theme("Light", 0xFFFFFF, 0x000000, 0x5865F2, 0x12664F, 0xB77E33, 0xC3423F)
private val Dark = Theme("Dark", 0x2B2D31, 0xE6E6E6, 0x5865F2, 0x12664F, 0xFFC14E, 0xC3423F)
private val Latte = Theme("Catppuccin Latte", 0xEFF1F5, 0x4C4F69, 0x1E66F5, 0x40A02B, 0xDF8E1D, 0xD20F39)
internal val TokyoNight = Theme("Tokyo Night", 0x1A1B26, 0x9AA5CE, 0x2AC3DE, 0x9ECE6A, 0xE0AF68, 0xF7768E)

private val actions = listOf(
    Described("Join room", "Enter a room with a username, a room name and a password."),
    Described("Ready", "Tell the room whether you are ready to watch."),
    Described("Play", "Play this video for the room."),
)

internal val words = Words(
    niketsu = "niketsu",
    menu = "Menu",
    joinRoom = "Join room",
    back = "Back",
    ready = "Ready",
    play = "Play",
    remove = "Remove",
    move = "Move",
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
    searchPlaylist = "Search playlist",
    goToPlaying = "Go to playing video",
    savedPlaylists = "Saved playlists",
    recentlyAdded = "Recently added videos",
    timespans = Timespan.entries.zip(listOf("Past day", "Past week", "Past month")),
    usualTimespan = Timespan.Month,
    settings = "Settings",
    joinOnStart = "Join on start",
    keepSharing = "Keep sharing",
    confirm = "Confirm",
    restoreDefaults = "Restore defaults",
    theme = "Theme",
    sameAsSystem = "Same as the system",
    themes = listOf(Light, Dark, Latte, TokyoNight),
    light = Light,
    dark = Dark,
    help = "Help",
    helpDoes = "Show every action and how to trigger it.",
    sendMessage = "Send message",
    resume = "Play",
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
    chat = "Chat",
    playlist = "Playlist",
    users = "Users",
    library = "Library",
    noFolders = "The library has no folders yet",
    username = Field("Username", "Your name in the room"),
    room = Field("Room", "Room name"),
    password = Field("Password", "Room password, if it has one"),
    message = Field("Message", "Message to the room"),
    librarySearch = Field("Search library", "Part of a name"),
    playlistSearch = Field("Search playlist", "Part of a name"),
    savedSearch = Field("Saved playlists", "Part of a room name or a date"),
    helpFilter = Field("Filter", "Part of a name or a key"),
    relay = Field("Relay", "Address, like relay.niketsu.de"),
    port = Field("Port", "Number, like 7766"),
    playingMark = "▶",
    videoCount = { if (it == 1) "1 video" else "$it videos" },
    foundNote = { if (it == 0) Said("Nothing found", Tone.Muted) else null },
    recentNote = { if (it == 0) Said("Nothing was added in this time span", Tone.Muted) else null },
    typedPort = { it.toIntOrNull()?.takeIf { port -> port in 1..65535 } },
    portNote = { if (it.toIntOrNull() == null) Said("The port is a number from 1 to 65535.", Tone.Error) else null },
    actions = { typed -> actions.filter { typed in it.name } },
)

internal val alone = Shown(
    inRoom = false,
    joining = false,
    room = Said("Not in a room", Tone.Warning),
    roomNote = Said("0 users", Tone.Muted),
    roomFailure = null,
    ready = false,
    users = emptyList(),
    playlist = emptyList(),
    playlistNote = null,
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
    settings = Settings("relay.example", 7766, joinOnStart = false, keepSharing = false),
    notOffered = emptySet(),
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
    settings = alone.settings.copy(joinOnStart = true),
)

/**
 * The room in a page in a browser, which shares and streams nothing and scans
 * no folders again: its library is the folders its user picked.
 */
internal val inPage = inRoom.copy(
    canStream = false,
    folders = listOf(Folder("Series", "Series", null)),
    notOffered = Action.entries.toSet(),
)

/** With a chat that was written just now. */
internal fun Shown.now() = copy(chat = chat.map { it.copy(written = Clock.System.now()) })

internal val keptOut = alone.copy(
    roomFailure = Said(
        "The relay autumnal.de:7799 cannot be reached. Check the relay and its port in the settings, " +
            "and your internet connection.",
        Tone.Warning,
    ),
    settings = alone.settings.copy(joinOnStart = true),
)

internal val joins = alone.copy(joining = true, room = Said("Joining room lounge", Tone.Accent))

/** What the library holds, which is found by a part of its name. */
private val library = (1..12).map { "Night Ferry - %02d.mkv".format(it) } + PLAYS + "A Short Film About Rain.webm"

private val recent = listOf("Night Ferry - 12.mkv", "Night Ferry - 11.mkv")

private val saved = listOf(
    SavedPlaylist(Found("lounge, 2026-12-12 21:40", emptyList()), listOf("Night Ferry - 01.mkv", PLAYS)),
    SavedPlaylist(Found("cinema, 2026-11-30 20:05", emptyList()), listOf("A Short Film About Rain.webm")),
)

private fun find(names: List<String>, query: String) = names.mapNotNull { name ->
    val at = name.indexOf(query, ignoreCase = true)
    if (at < 0) null else Found(name, listOf(at until at + query.length).filter { query.isNotEmpty() })
}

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

    override suspend fun search(query: String) = find(library, query)

    override suspend fun recentlyAdded(timespan: Timespan) =
        if (timespan == Timespan.Day) emptyList() else recent

    override fun searchPlaylist(query: String) = find(inRoom.playlist.map { it.name }, query)

    override suspend fun readSavedPlaylists() = Unit

    override suspend fun searchSavedPlaylists(query: String) = saved.filter { query in it.title.name }

    override fun add(videos: List<String>) = ask("add $videos")

    override suspend fun addFromClipboard(): Said? {
        ask("add from clipboard")
        return refused
    }

    override fun addFolder() = ask("add a folder")

    override fun removeFolder(id: String) = ask("remove folder $id")

    override fun rescanLibrary() = ask("rescan")

    override fun stopScan() = ask("stop scan")

    override fun changeSettings(settings: Settings) = ask("$settings")

    override fun restoreDefaults() = ask("defaults")

    private fun ask(what: String) {
        asked += what
    }
}

/** A player that tells of no track where it has [tracks] none, as a page's. */
internal class StillPlayer(loaded: Boolean, tracks: Boolean = true, private val arrives: Boolean = true) : Player {
    /** How many pictures there were: on a phone each has a surface of its own. */
    var pictures = 0
    var now by mutableStateOf(if (loaded) Playing(12.minutes, 24.minutes, paused = true, 1.0) else null)
    private var tracks = listOf(
        Track(TrackKind.Audio, 1, "Japanese", chosen = true),
        Track(TrackKind.Audio, 2, "English", chosen = false),
        Track(TrackKind.Subtitle, 1, "English: Signs", chosen = false),
        Track(TrackKind.Subtitle, 2, "German", chosen = true),
    ).filter { tracks }

    override fun playing() = now

    override fun resume() {
        now = now?.copy(paused = false)
    }

    override fun pause() {
        now = now?.copy(paused = true)
    }

    /** Where it was sent last; it is there at once, unless it [arrives] later, when a test moves it. */
    var sought: Duration? = null

    override fun seek(position: Duration) {
        sought = position
        if (arrives) now = now?.copy(position = position)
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
        remember { pictures++ }
        val colours = listOf(Color(0xFF20304A), Color(0xFFC77B4A))
        Box(if (now == null) modifier else modifier.background(Brush.verticalGradient(colours)))
    }
}

/** A screen that says how it is held. */
internal class StillDisplay : Display {
    var sideways: Boolean? = null
    var bars = true
    var filled = false
    var light: Boolean? = null
    override var small by mutableStateOf(false)

    override fun turn(sideways: Boolean) {
        this.sideways = sideways
    }

    override fun bars(shown: Boolean) {
        bars = shown
    }

    override fun fill(on: Boolean) {
        filled = on
    }

    override fun picture(place: Rect) = Unit

    override fun ground(light: Boolean) {
        this.light = light
    }
}

internal class StillLook(theme: Theme? = null) : Look {
    override var theme by mutableStateOf(theme)

    override fun choose(theme: Theme?) {
        this.theme = theme
    }
}
