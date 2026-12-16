package de.autumnal.niketsu.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.Modifier
import kotlin.time.Duration
import kotlin.time.ExperimentalTime
import kotlin.time.Instant

// What the screens are handed, and what they can ask for. A platform fills
// it in from the bindings: these types are core's view models again, as the
// Kotlin of the bindings is for Android alone.

/** What a colour means (`client/ui/DESIGN.md` §5). */
enum class Tone { Normal, Muted, Accent, Good, Warning, Error }

@Immutable
data class Said(val text: String, val tone: Tone)

@Immutable
data class User(val name: String, val isMe: Boolean, val status: Said, val markers: List<String>)

@Immutable
data class PlaylistVideo(val name: String, val playing: Boolean, val tone: Tone, val mark: Said?)

@OptIn(ExperimentalTime::class)
@Immutable
data class ChatLine(
    val time: String,
    val author: String?,
    val text: String,
    val tone: Tone,
    val own: Boolean,
    /** Whether it is said for a while over a video that is alone on the screen. */
    val overVideo: Boolean,
    val written: Instant,
)

/** What is typed to join a room. */
@Immutable
data class JoinForm(val username: String, val room: String, val password: String)

/** What niketsu shows at one moment. */
@Immutable
data class Shown(
    val inRoom: Boolean,
    val room: Said,
    /** Who the room waits for, or how many users it has. */
    val roomNote: Said,
    /** Why the user is in no room, if one was lost or could not be joined. */
    val roomFailure: Said?,
    val ready: Boolean,
    val users: List<User>,
    val playlist: List<PlaylistVideo>,
    val playlistNote: Said?,
    /** Where in the playlist the playing video is, or how many there are. */
    val playlistPlace: String,
    val canUndo: Boolean,
    val canRedo: Boolean,
    /** The name of the playing video. */
    val playing: String?,
    val canStream: Boolean,
    /** The oldest first. */
    val chat: List<ChatLine>,
    /** What the join form starts from. */
    val joinForm: JoinForm,
    val joinsOnStart: Boolean,
)

/** What the user can ask for. The answer is the next [Shown]. */
interface Asks {
    fun joinRoom(form: JoinForm)

    fun toggleReady()

    fun sendMessage(message: String)

    fun play(video: String)

    fun remove(videos: List<String>)

    /** Puts [videos] in front of the video [before], or at the end. */
    fun move(videos: List<String>, before: String?)

    fun undo()

    fun redo()

    fun streamFromUser()
}

@Immutable
data class Playing(
    val position: Duration,
    val length: Duration?,
    val paused: Boolean,
    val speed: Double,
)

enum class TrackKind { Audio, Subtitle }

/** A track of the playing video. Its [id] tells it from the others of its kind. */
@Immutable
data class Track(val kind: TrackKind, val id: Long, val name: String, val chosen: Boolean)

/** The player: its picture, and what its user does there. */
interface Player {
    /** Nothing while nothing is loaded. It changes all the time. */
    fun playing(): Playing?

    fun resume()

    fun pause()

    fun seek(position: Duration)

    /** The room plays at [speed] then as well. */
    fun setSpeed(speed: Double)

    fun tracks(): List<Track>

    /** Chooses a track for this user alone, or none of its kind. */
    fun choose(kind: TrackKind, id: Long?)

    /** [position] the way a person reads it. */
    fun clock(position: Duration): String

    @Composable fun Picture(modifier: Modifier)
}

/** The screen of the device. */
interface Display {
    /** Holds the screen sideways, or lets go of it and has it upright. */
    fun turn(sideways: Boolean)

    /** Shows the bars of the system, or hides them. */
    fun bars(shown: Boolean)
}

/** Every word the screens show that is in no [Shown]. They are core's. */
@Immutable
data class Words(
    /** What the program is called. */
    val niketsu: String,
    val menu: String,
    val joinRoom: String,
    val back: String,
    val ready: String,
    val play: String,
    val remove: String,
    val showFullName: String,
    val undo: String,
    val redo: String,
    val streamFromUser: String,
    val sendMessage: String,
    val resume: String,
    val pause: String,
    val position: String,
    val skipBack: String,
    val skipForward: String,
    /** How far the two skip. */
    val skip: Duration,
    val fullScreen: String,
    val leaveFullScreen: String,
    val playback: String,
    val forTheRoom: String,
    val onlyForYou: String,
    val speed: String,
    /** The speeds to choose from, and what each is called. */
    val speeds: List<Speed>,
    val audio: String,
    val subtitles: String,
    val noSubtitles: String,
    val playlist: String,
    val chat: String,
    val users: String,
    val username: Field,
    val room: Field,
    val password: Field,
    val message: Field,
    /** What marks the playing video. */
    val playingMark: String,
    /** How many videos, in words. */
    val videoCount: (Int) -> String,
)

@Immutable
data class Speed(val speed: Double, val name: String)

/** The name of a field, and what it shows while it is empty. */
@Immutable
data class Field(val label: String, val placeholder: String)
