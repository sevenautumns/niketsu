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
import kotlin.time.Duration
import kotlin.time.Duration.Companion.minutes

// A room that holds still, and writes down what it is asked for. The words
// are core's, again: the bindings are not here.

internal val words = Words(
    joinRoom = "Join room",
    back = "Back",
    ready = "Ready",
    play = "Play",
    remove = "Remove",
    streamFromUser = "Stream from another user",
    sendMessage = "Send message",
    resume = "Resume",
    pause = "Pause",
    position = "Position",
    playlist = "Playlist",
    chat = "Chat",
    users = "Users",
    username = Field("Username", "Your name in the room"),
    room = Field("Room", "Room name"),
    password = Field("Password", "Room password, if it has one"),
    message = Field("Message", "Message to the room"),
    playingMark = "▶",
)

internal val alone = Shown(
    room = Said("Not in a room", Tone.Warning),
    roomFailure = null,
    ready = false,
    users = emptyList(),
    playlist = emptyList(),
    playlistNote = null,
    playing = null,
    canStream = false,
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

internal val inRoom = alone.copy(
    room = Said("Room lounge", Tone.Normal),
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
    playing = PLAYS,
    canStream = true,
    chat = listOf(
        ChatLine("20:14", null, "bob joined the room", Tone.Muted, own = false),
        ChatLine("20:15", "alice", "ready when you are", Tone.Normal, own = false),
        ChatLine("20:15", "bob", "one moment, I am still looking for the good headphones", Tone.Normal, own = true),
        ChatLine("20:16", null, "Nobody in the room shares this video.", Tone.Error, own = false),
    ),
    joinsOnStart = true,
)

internal val keptOut = alone.copy(
    roomFailure = Said("Could not establish a direct connection to the host", Tone.Warning),
    joinsOnStart = true,
)

internal class Asked : Asks {
    val asked = mutableListOf<String>()

    override fun joinRoom(form: JoinForm) = ask("join $form")

    override fun toggleReady() = ask("ready")

    override fun sendMessage(message: String) = ask("say $message")

    override fun play(video: String) = ask("play $video")

    override fun remove(video: String) = ask("remove $video")

    override fun streamFromUser() = ask("stream")

    private fun ask(what: String) {
        asked += what
    }
}

internal class StillPlayer(loaded: Boolean) : Player {
    var now by mutableStateOf(if (loaded) Playing(12.minutes, 24.minutes, paused = true) else null)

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

    override fun clock(position: Duration) =
        position.toComponents { minutes, seconds, _ -> "%d:%02d".format(minutes, seconds) }

    @Composable
    override fun Picture(modifier: Modifier) {
        val colours = listOf(Color(0xFF20304A), Color(0xFFC77B4A))
        Box(if (now == null) modifier else modifier.background(Brush.verticalGradient(colours)))
    }
}
