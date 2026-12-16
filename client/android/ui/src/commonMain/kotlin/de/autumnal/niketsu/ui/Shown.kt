package de.autumnal.niketsu.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.Modifier
import kotlin.time.Duration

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

@Immutable
data class ChatLine(
    val time: String,
    val author: String?,
    val text: String,
    val tone: Tone,
    val own: Boolean,
)

/** What is typed to join a room. */
@Immutable
data class JoinForm(val username: String, val room: String, val password: String)

/** What niketsu shows at one moment. */
@Immutable
data class Shown(
    val room: Said,
    /** Why the user is in no room, if one was lost or could not be joined. */
    val roomFailure: Said?,
    val ready: Boolean,
    val users: List<User>,
    val playlist: List<PlaylistVideo>,
    val playlistNote: Said?,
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

    fun remove(video: String)

    fun streamFromUser()
}

@Immutable
data class Playing(val position: Duration, val length: Duration?, val paused: Boolean)

/** The player: its picture, and what its user does there. */
interface Player {
    /** Nothing while nothing is loaded. It changes all the time. */
    fun playing(): Playing?

    fun resume()

    fun pause()

    fun seek(position: Duration)

    /** [position] the way a person reads it. */
    fun clock(position: Duration): String

    @Composable fun Picture(modifier: Modifier)
}

/** Every word the screens show that is in no [Shown]. They are core's. */
@Immutable
data class Words(
    val joinRoom: String,
    val back: String,
    val ready: String,
    val play: String,
    val remove: String,
    val streamFromUser: String,
    val sendMessage: String,
    val resume: String,
    val pause: String,
    val position: String,
    val playlist: String,
    val chat: String,
    val users: String,
    val username: Field,
    val room: Field,
    val password: Field,
    val message: Field,
    /** What marks the playing video. */
    val playingMark: String,
)

/** The name of a field, and what it shows while it is empty. */
@Immutable
data class Field(val label: String, val placeholder: String)
