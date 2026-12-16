package de.autumnal.niketsu.app

import android.content.ClipboardManager
import android.net.Uri
import de.autumnal.niketsu.Action
import de.autumnal.niketsu.Listed
import de.autumnal.niketsu.Niketsu
import de.autumnal.niketsu.Pane
import de.autumnal.niketsu.PlayerControl
import de.autumnal.niketsu.State
import de.autumnal.niketsu.TextField
import de.autumnal.niketsu.actionDescription
import de.autumnal.niketsu.actionFits
import de.autumnal.niketsu.actionLabel
import de.autumnal.niketsu.actionTitle
import de.autumnal.niketsu.fieldLabel
import de.autumnal.niketsu.fieldPlaceholder
import de.autumnal.niketsu.forTheRoom
import de.autumnal.niketsu.listNote
import de.autumnal.niketsu.noSubtitles
import de.autumnal.niketsu.onlyForYou
import de.autumnal.niketsu.paneTitle
import de.autumnal.niketsu.playerControlLabel
import de.autumnal.niketsu.playingMark
import de.autumnal.niketsu.portNote
import de.autumnal.niketsu.programName
import de.autumnal.niketsu.sameAsSystem
import de.autumnal.niketsu.skip
import de.autumnal.niketsu.speedName
import de.autumnal.niketsu.speeds
import de.autumnal.niketsu.systemTheme
import de.autumnal.niketsu.themes
import de.autumnal.niketsu.timespanLabel
import de.autumnal.niketsu.typedPort
import de.autumnal.niketsu.ui.Asks
import de.autumnal.niketsu.ui.ChatLine
import de.autumnal.niketsu.ui.Described
import de.autumnal.niketsu.ui.Field
import de.autumnal.niketsu.ui.Found
import de.autumnal.niketsu.ui.JoinForm
import de.autumnal.niketsu.ui.PlaylistVideo
import de.autumnal.niketsu.ui.Said
import de.autumnal.niketsu.ui.SavedPlaylist
import de.autumnal.niketsu.ui.Settings
import de.autumnal.niketsu.ui.Shown
import de.autumnal.niketsu.ui.Speed
import de.autumnal.niketsu.ui.Theme
import de.autumnal.niketsu.ui.Timespan
import de.autumnal.niketsu.ui.Tone
import de.autumnal.niketsu.ui.User
import de.autumnal.niketsu.ui.Words
import de.autumnal.niketsu.usualTimespan
import de.autumnal.niketsu.videoCount
import kotlin.time.ExperimentalTime
import kotlin.time.toKotlinDuration
import kotlin.time.toKotlinInstant
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

// What the bindings say, as the screens take it. Nothing is decided here.

/** What the screens offer, in the order the help lists it. */
private val offered = listOf(
    Action.JOIN_ROOM,
    Action.SET_READY,
    Action.SEND_MESSAGE,
    Action.SHARE_VIDEO,
    Action.STOP_SHARING,
    Action.STREAM_FROM_USER,
    Action.PLAY,
    Action.REMOVE,
    Action.MOVE,
    Action.ADD_TO_PLAYLIST,
    Action.ADD_FROM_CLIPBOARD,
    Action.SEARCH_PLAYLIST,
    Action.GO_TO_PLAYING,
    Action.GO_TO_VIDEO,
    Action.UNDO_PLAYLIST_CHANGE,
    Action.REDO_PLAYLIST_CHANGE,
    Action.SHOW_FULL_NAME,
    Action.SEARCH_LIBRARY,
    Action.SHOW_RECENTLY_ADDED,
    Action.CHOOSE_TIMESPAN,
    Action.OPEN_SAVED_PLAYLISTS,
    Action.OPEN_LIBRARY_FOLDERS,
    Action.ADD_LIBRARY_FOLDER,
    Action.REMOVE_LIBRARY_FOLDER,
    Action.RESCAN_LIBRARY,
    Action.STOP_SCAN,
    Action.OPEN_SETTINGS,
    Action.SET_RELAY,
    Action.SET_PORT,
    Action.SET_JOIN_ON_START,
    Action.SET_KEEP_SHARING,
    Action.CHOOSE_THEME,
    Action.RESTORE_DEFAULTS,
    Action.OPEN_HELP,
    Action.FILTER_HELP,
    Action.QUIT,
)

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
    shareVideo = actionLabel(Action.SHARE_VIDEO),
    addToPlaylist = actionLabel(Action.ADD_TO_PLAYLIST),
    addFromClipboard = actionLabel(Action.ADD_FROM_CLIPBOARD),
    libraryFolders = actionTitle(Action.OPEN_LIBRARY_FOLDERS),
    addFolder = actionLabel(Action.ADD_LIBRARY_FOLDER),
    removeFolder = actionLabel(Action.REMOVE_LIBRARY_FOLDER),
    rescanLibrary = actionLabel(Action.RESCAN_LIBRARY),
    stopScan = actionLabel(Action.STOP_SCAN),
    searchPlaylist = actionLabel(Action.SEARCH_PLAYLIST),
    goToPlaying = actionLabel(Action.GO_TO_PLAYING),
    savedPlaylists = actionTitle(Action.OPEN_SAVED_PLAYLISTS),
    recentlyAdded = actionTitle(Action.SHOW_RECENTLY_ADDED),
    timespans = Timespan.entries.map { it to timespanLabel(it.asked()) },
    usualTimespan = Timespan.entries.first { it.asked() == usualTimespan() },
    settings = actionLabel(Action.OPEN_SETTINGS),
    joinOnStart = actionLabel(Action.SET_JOIN_ON_START),
    keepSharing = actionLabel(Action.SET_KEEP_SHARING),
    confirm = actionLabel(Action.CONFIRM),
    restoreDefaults = actionLabel(Action.RESTORE_DEFAULTS),
    theme = actionLabel(Action.CHOOSE_THEME),
    sameAsSystem = sameAsSystem(),
    themes = themes().map { it.shown() },
    light = systemTheme(dark = false).shown(),
    dark = systemTheme(dark = true).shown(),
    help = actionLabel(Action.OPEN_HELP),
    helpDoes = actionDescription(Action.OPEN_HELP),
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
    library = paneTitle(Pane.LIBRARY),
    username = field(TextField.USERNAME),
    room = field(TextField.ROOM),
    password = field(TextField.PASSWORD),
    message = field(TextField.MESSAGE),
    librarySearch = field(TextField.LIBRARY_SEARCH),
    playlistSearch = field(TextField.PLAYLIST_SEARCH),
    savedSearch = field(TextField.SAVED_PLAYLIST_SEARCH),
    helpFilter = field(TextField.HELP_FILTER),
    relay = field(TextField.RELAY),
    port = field(TextField.PORT),
    playingMark = playingMark(),
    videoCount = { videoCount(it.toUInt()) },
    foundNote = { listNote(Listed.FOUND, it.toUInt())?.shown() },
    recentNote = { listNote(Listed.RECENTLY_ADDED, it.toUInt())?.shown() },
    typedPort = { typedPort(it)?.toInt() },
    portNote = { portNote(it)?.shown() },
    actions = { typed ->
        offered.filter { actionFits(it, typed) }.map { Described(actionLabel(it), actionDescription(it)) }
    },
)

private fun Timespan.asked() = when (this) {
    Timespan.Day -> de.autumnal.niketsu.Timespan.DAY
    Timespan.Week -> de.autumnal.niketsu.Timespan.WEEK
    Timespan.Month -> de.autumnal.niketsu.Timespan.MONTH
}

private fun de.autumnal.niketsu.Theme.shown() = Theme(
    name,
    background.toInt(),
    text.toInt(),
    accent.toInt(),
    good.toInt(),
    warning.toInt(),
    error.toInt(),
)

private fun field(field: TextField) = Field(fieldLabel(field), fieldPlaceholder(field))

@OptIn(ExperimentalTime::class)
internal fun State.shown(documents: Documents): Shown {
    val settings = settings()
    return Shown(
        inRoom = inRoom(),
        joining = joining(),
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
        canShare = canShare(),
        sharing = sharing(),
        sharingNote = sharingNote()?.shown(),
        library = library(),
        scanning = scanning(),
        folders = settings.folders.map(documents::folder),
        chat = chat().map {
            val written = it.written.toKotlinInstant()
            ChatLine(it.time, it.author, it.text, it.tone.shown(), it.own, it.overVideo, written)
        },
        joinForm = JoinForm(settings.username, settings.room, settings.password),
        settings = settings.run { Settings(relay, port.toInt(), joinOnStart, keepSharing) },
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

/** [name] with what a search matched of it: a character of core's may be two of Kotlin's. */
private fun found(name: String, hits: List<UInt>): Found {
    fun at(hit: Int) = name.offsetByCodePoints(0, hit)
    return Found(name, hits.map { at(it.toInt()) until at(it.toInt() + 1) })
}

/** The library folders as they are now. */
internal fun Niketsu.folders(): List<String> = state().use { it.settings().folders }

internal class Asked(
    private val niketsu: Niketsu,
    private val documents: Documents,
    private val clipboard: ClipboardManager,
    private val pickFolder: () -> Unit,
) : Asks {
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

    override fun toggleSharing() = niketsu.toggleSharing()

    override suspend fun search(query: String) = withContext(Dispatchers.Default) {
        niketsu.searchLibrary(query).map { found(it.name, it.hits) }
    }

    override suspend fun recentlyAdded(timespan: Timespan) = withContext(Dispatchers.Default) {
        niketsu.recentlyAdded(timespan.asked())
    }

    override fun searchPlaylist(query: String) =
        niketsu.searchPlaylist(query).map { found(it.name, it.hits) }

    override suspend fun readSavedPlaylists() = niketsu.readSavedPlaylists()

    override suspend fun searchSavedPlaylists(query: String) = withContext(Dispatchers.Default) {
        niketsu.searchSavedPlaylists(query).map { SavedPlaylist(found(it.title, it.hits), it.videos) }
    }

    override fun add(videos: List<String>) = niketsu.addVideos(videos, after = playing())

    override fun addFromClipboard(): Said? {
        val text = clipboard.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.text
        return niketsu.addFromClipboard(text?.toString().orEmpty(), after = playing())?.shown()
    }

    /** What is added goes below it, as below the selected video on a desktop. */
    private fun playing() = niketsu.state().use { it.playing() }

    override fun addFolder() = pickFolder()

    override fun removeFolder(id: String) {
        niketsu.changeFolders(niketsu.folders() - id)
        documents.letGo(Uri.parse(id))
    }

    override fun rescanLibrary() = niketsu.rescanLibrary()

    override fun stopScan() = niketsu.stopScan()

    override fun changeSettings(settings: Settings) =
        settings.run { niketsu.changeSettings(relay, port.toUShort(), joinOnStart, keepSharing) }

    override fun restoreDefaults() = niketsu.restoreDefaults()
}
