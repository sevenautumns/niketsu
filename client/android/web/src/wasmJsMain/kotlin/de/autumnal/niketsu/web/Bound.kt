// What niketsu says, as the screens take it, and what they ask for, as
// niketsu takes it: what the app's Bindings.kt does with the Kotlin of
// UniFFI, this does with JSON. Nothing is decided here.
@file:OptIn(ExperimentalWasmJsInterop::class, ExperimentalTime::class)

package de.autumnal.niketsu.web

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import de.autumnal.niketsu.ui.Action
import de.autumnal.niketsu.ui.Asks
import de.autumnal.niketsu.ui.ChatLine
import de.autumnal.niketsu.ui.Described
import de.autumnal.niketsu.ui.Field
import de.autumnal.niketsu.ui.Folder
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
import kotlin.js.ExperimentalWasmJsInterop
import kotlin.js.Promise
import kotlin.time.Duration.Companion.seconds
import kotlin.time.ExperimentalTime
import kotlin.time.Instant
import kotlinx.coroutines.await

// ---- reading JSON --------------------------------------------------------

private fun parsed(json: String): JsAny? = js("JSON.parse(json)")

private fun part(of: JsAny, key: String): JsAny? = js("of[key] ?? null")

private fun text(of: JsAny, key: String): String = js("String(of[key])")

private fun textIfAny(of: JsAny, key: String): String? = js("of[key] ?? null")

private fun flag(of: JsAny, key: String): Boolean = js("of[key] === true")

private fun number(of: JsAny, key: String): Double = js("Number(of[key])")

private fun count(list: JsAny): Int = js("list.length")

private fun item(list: JsAny, at: Int): JsAny = js("list[at]")

private fun word(list: JsAny, at: Int): String = js("String(list[at])")

private fun whole(list: JsAny, at: Int): Int = js("Number(list[at])")

private fun <T> JsAny.list(key: String, read: (JsAny) -> T): List<T> = part(this, key)!!.all(read)

private fun <T> JsAny.all(read: (JsAny) -> T): List<T> = List(count(this)) { read(item(this, it)) }

private fun JsAny.words(key: String): List<String> = part(this, key)!!.let { List(count(it)) { at -> word(it, at) } }

internal fun List<String>.handed(): JsArray<JsString> = map { it.toJsString() }.toJsArray()

// ---- what niketsu shows --------------------------------------------------

private fun JsAny.tone() = Tone.valueOf(text(this, "tone"))

private fun JsAny.said() = Said(text(this, "text"), tone())

private fun JsAny.said(key: String) = part(this, key)?.said()

/** [name] with what a search matched of it: a character of core's may be two of Kotlin's. */
private fun found(name: String, hits: JsAny): Found {
    fun at(hit: Int): Int {
        var at = 0
        repeat(hit) { if (at < name.length) at += if (name[at].isHighSurrogate()) 2 else 1 }
        return at.coerceAtMost(name.length)
    }
    return Found(name, List(count(hits)) { at(whole(hits, it)) until at(whole(hits, it) + 1) })
}

private fun JsAny.found() = found(text(this, "name"), part(this, "hits")!!)

internal fun shown(json: String): Shown {
    val state = parsed(json)!!
    val form = part(state, "joinForm")!!
    val settings = part(state, "settings")!!
    val actions = Action.entries.associateBy { it.name }
    return Shown(
        inRoom = flag(state, "inRoom"),
        joining = flag(state, "joining"),
        room = state.said("room")!!,
        roomNote = state.said("roomNote")!!,
        roomFailure = state.said("roomFailure"),
        ready = flag(state, "ready"),
        users = state.list("users") { User(text(it, "name"), flag(it, "isMe"), it.said("status")!!, it.words("markers")) },
        playlist = state.list("playlist") { PlaylistVideo(text(it, "name"), flag(it, "playing"), it.tone(), it.said("mark")) },
        playlistNote = state.said("playlistNote"),
        canUndo = flag(state, "canUndo"),
        canRedo = flag(state, "canRedo"),
        playing = textIfAny(state, "playing"),
        canStream = flag(state, "canStream"),
        canShare = flag(state, "canShare"),
        sharing = flag(state, "sharing"),
        sharingNote = state.said("sharingNote"),
        library = text(state, "library"),
        scanning = flag(state, "scanning"),
        folders = state.list("folders") { Folder(text(it, "id"), text(it, "name"), textIfAny(it, "place")) },
        chat = state.list("chat") {
            val written = Instant.fromEpochMilliseconds(number(it, "written").toLong())
            val author = textIfAny(it, "author")
            ChatLine(text(it, "time"), author, text(it, "text"), it.tone(), flag(it, "own"), flag(it, "overVideo"), written)
        },
        joinForm = JoinForm(text(form, "username"), text(form, "room"), text(form, "password")),
        settings = Settings(
            text(settings, "relay"),
            number(settings, "port").toInt(),
            flag(settings, "joinOnStart"),
            flag(settings, "keepSharing"),
        ),
        // what the screens do not ask about is left out
        notOffered = state.words("notOffered").mapNotNull(actions::get).toSet(),
    )
}

// ---- the words -----------------------------------------------------------

private fun JsAny.theme() = Theme(
    text(this, "name"),
    number(this, "background").toInt(),
    number(this, "text").toInt(),
    number(this, "accent").toInt(),
    number(this, "good").toInt(),
    number(this, "warning").toInt(),
    number(this, "error").toInt(),
)

private fun saidIfAny(json: String) = parsed(json)?.said()

internal fun words(): Words {
    val all = parsed(allWords())!!
    fun word(name: String) = text(all, name)
    fun field(name: String) = part(all, name)!!.let { Field(text(it, "label"), text(it, "placeholder")) }
    return Words(
        niketsu = word("niketsu"),
        menu = word("menu"),
        joinRoom = word("joinRoom"),
        back = word("back"),
        ready = word("ready"),
        play = word("play"),
        remove = word("remove"),
        move = word("move"),
        showFullName = word("showFullName"),
        undo = word("undo"),
        redo = word("redo"),
        streamFromUser = word("streamFromUser"),
        shareVideo = word("shareVideo"),
        addToPlaylist = word("addToPlaylist"),
        addFromClipboard = word("addFromClipboard"),
        libraryFolders = word("libraryFolders"),
        addFolder = word("addFolder"),
        removeFolder = word("removeFolder"),
        rescanLibrary = word("rescanLibrary"),
        stopScan = word("stopScan"),
        searchPlaylist = word("searchPlaylist"),
        goToPlaying = word("goToPlaying"),
        savedPlaylists = word("savedPlaylists"),
        recentlyAdded = word("recentlyAdded"),
        timespans = all.list("timespans") { Timespan.valueOf(text(it, "first")) to text(it, "second") },
        usualTimespan = Timespan.valueOf(word("usualTimespan")),
        settings = word("settings"),
        joinOnStart = word("joinOnStart"),
        keepSharing = word("keepSharing"),
        confirm = word("confirm"),
        restoreDefaults = word("restoreDefaults"),
        theme = word("theme"),
        sameAsSystem = word("sameAsSystem"),
        themes = all.list("themes") { it.theme() },
        light = part(all, "light")!!.theme(),
        dark = part(all, "dark")!!.theme(),
        help = word("help"),
        helpDoes = word("helpDoes"),
        sendMessage = word("sendMessage"),
        resume = word("resume"),
        pause = word("pause"),
        position = word("position"),
        skipBack = word("skipBack"),
        skipForward = word("skipForward"),
        skip = number(all, "skip").seconds,
        fullScreen = word("fullScreen"),
        leaveFullScreen = word("leaveFullScreen"),
        playback = word("playback"),
        forTheRoom = word("forTheRoom"),
        onlyForYou = word("onlyForYou"),
        speed = word("speed"),
        speeds = all.list("speeds") { Speed(number(it, "speed"), text(it, "name")) },
        audio = word("audio"),
        subtitles = word("subtitles"),
        noSubtitles = word("noSubtitles"),
        chat = word("chat"),
        playlist = word("playlist"),
        users = word("users"),
        library = word("library"),
        noFolders = word("noFolders"),
        username = field("username"),
        room = field("room"),
        password = field("password"),
        message = field("message"),
        librarySearch = field("librarySearch"),
        playlistSearch = field("playlistSearch"),
        savedSearch = field("savedSearch"),
        helpFilter = field("helpFilter"),
        relay = field("relay"),
        port = field("port"),
        playingMark = word("playingMark"),
        videoCount = ::video_count,
        foundNote = { saidIfAny(found_note(it)) },
        recentNote = { saidIfAny(recent_note(it)) },
        typedPort = ::typed_port,
        portNote = { saidIfAny(port_note(it)) },
        actions = { typed -> parsed(help(typed))!!.all { Described(text(it, "name"), text(it, "does")) } },
    )
}

// ---- what the user asks for ----------------------------------------------

/** What the clipboard holds, once the browser hands it over; nothing where it does not. */
private fun clipboard(): Promise<JsString> = js("navigator.clipboard.readText().catch(() => '')")

/** niketsu as the screens ask it, and what it shows now. */
internal class Bound(private val niketsu: Running, private val pickFolder: () -> Unit) : Asks {
    var shown by mutableStateOf(shown(niketsu.state()))
        private set

    init {
        niketsu.watch { shown = shown(it) }
    }

    override fun joinRoom(form: JoinForm) = niketsu.join_room(form.username, form.room, form.password)

    override fun toggleReady() = niketsu.toggle_ready()

    override fun sendMessage(message: String) = niketsu.send_message(message)

    override fun play(video: String) = niketsu.play(video)

    override fun remove(videos: List<String>) = niketsu.remove_videos(videos.handed())

    override fun move(videos: List<String>, before: String?) = niketsu.move_videos(videos.handed(), before)

    override fun undo() = niketsu.undo_playlist_change()

    override fun redo() = niketsu.redo_playlist_change()

    override fun streamFromUser() = niketsu.stream_from_user()

    override fun toggleSharing() = niketsu.toggle_sharing()

    override suspend fun search(query: String) =
        parsed(niketsu.search_library(query).await<JsString>().toString())!!.all { it.found() }

    override suspend fun recentlyAdded(timespan: Timespan) =
        parsed(niketsu.recently_added(timespan.name))!!.let { List(count(it)) { at -> word(it, at) } }

    override fun searchPlaylist(query: String) = parsed(niketsu.search_playlist(query))!!.all { it.found() }

    override suspend fun readSavedPlaylists() {
        niketsu.read_saved_playlists().await<JsAny?>()
    }

    override suspend fun searchSavedPlaylists(query: String) = parsed(niketsu.search_saved_playlists(query))!!.all {
        SavedPlaylist(found(text(it, "title"), part(it, "hits")!!), it.words("videos"))
    }

    /** What is added goes below the playing video, as below the selected one on a desktop. */
    override fun add(videos: List<String>) = niketsu.add_videos(videos.handed(), shown.playing)

    override suspend fun addFromClipboard(): Said? {
        val text = clipboard().await<JsString>().toString()
        return saidIfAny(niketsu.add_from_clipboard(text, shown.playing))
    }

    override fun addFolder() = pickFolder()

    override fun removeFolder(id: String) = niketsu.remove_folder(id)

    override fun rescanLibrary() = niketsu.rescan_library()

    override fun stopScan() = niketsu.stop_scan()

    override fun changeSettings(settings: Settings) =
        settings.run { niketsu.change_settings(relay, port, joinOnStart, keepSharing) }

    override fun restoreDefaults() = niketsu.restore_defaults()
}
