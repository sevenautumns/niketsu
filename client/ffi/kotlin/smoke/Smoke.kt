// Two users meet in a room at a relay, through the bindings: the first one
// hosts, with videos from a library of the app, plays one and shares it, and
// the second one streams it. Then a third one streams it with niketsu's own
// player, and moves the room with it. Run by smoke.sh.

import com.sun.jna.Library
import com.sun.jna.Native
import de.autumnal.niketsu.Niketsu
import de.autumnal.niketsu.Passwords
import de.autumnal.niketsu.Platform
import de.autumnal.niketsu.Player
import de.autumnal.niketsu.PlayerReports
import de.autumnal.niketsu.Scan
import de.autumnal.niketsu.Screen
import de.autumnal.niketsu.Source
import de.autumnal.niketsu.State
import de.autumnal.niketsu.Timespan
import de.autumnal.niketsu.VideoFile
import de.autumnal.niketsu.Videos
import de.autumnal.niketsu.states
import java.io.ByteArrayOutputStream
import java.io.File
import java.time.Duration
import java.time.Instant
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.async
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout

private const val PATIENCE = 60_000L
private const val CLIP = "Harbour Lights - 01.y4m"
private const val WIDTH = 64
private const val HEIGHT = 48
private const val FRAMES_A_SECOND = 10
private val LENGTH = Duration.ofSeconds(60)

/** A video without an encoder: white on the left and black on the right. */
private fun clip(): ByteArray {
    val out = ByteArrayOutputStream()
    out.write("YUV4MPEG2 W$WIDTH H$HEIGHT F$FRAMES_A_SECOND:1 Ip A1:1 C420jpeg\n".toByteArray())
    val light = ByteArray(WIDTH * HEIGHT) { if (it % WIDTH < WIDTH / 2) -1 else 0 }
    val colour = ByteArray(WIDTH * HEIGHT / 2) { -128 }
    repeat(LENGTH.seconds.toInt() * FRAMES_A_SECOND) { frame ->
        // no two frames are the same
        light[light.lastIndex] = (frame % 50).toByte()
        out.write("FRAME\n".toByteArray())
        out.write(light)
        out.write(colour)
    }
    return out.toByteArray()
}

/** A player that has loaded at once, and shows nothing. */
class SilentPlayer : Player {
    private lateinit var reports: PlayerReports

    @Volatile var source: Source? = null

    @Volatile var speed = 1.0
        private set

    @Volatile private var paused = true

    @Volatile private var at = Duration.ZERO

    override fun attach(reports: PlayerReports) {
        this.reports = reports
    }

    override fun start() {
        paused = false
    }

    override fun pause() {
        paused = true
    }

    override fun isPaused() = source?.let { paused }

    override fun setSpeed(speed: Double) {
        this.speed = speed
    }

    override fun setPosition(position: Duration) {
        at = position
    }

    override fun position() = source?.let { at }

    override fun load(source: Source, position: Duration) {
        at = position
        paused = true
        this.source = source
        reports.loaded()
    }

    override fun unload() {
        source = null
    }
}

interface LibC : Library {
    fun open(path: String, flags: Int): Int
}

/** A library that names its files by no path, as Android's documents are. */
class Documents(private val folder: File) : Videos {
    private val libc = Native.load("c", LibC::class.java)

    override fun scan(folders: List<String>, scan: Scan) = folders.flatMap { tree ->
        folder.listFiles().orEmpty().map { VideoFile(it.name, "$tree/${it.name}", Instant.now()) }
    }

    override fun open(uri: String): Int? {
        val file = File(folder, uri.substringAfterLast('/'))
        return libc.open(file.path, 0).takeIf { it >= 0 }
    }
}

class KeptPasswords : Passwords {
    val kept = ConcurrentHashMap<String, String>()

    override fun get(account: String) = kept[account]

    override fun set(account: String, password: String) {
        kept[account] = password
    }

    override fun delete(account: String) {
        kept.remove(account)
    }
}

private suspend fun Niketsu.until(what: String, holds: (State) -> Boolean) {
    withTimeout(PATIENCE) { states().first(holds) }
    println("ok: $what")
}

internal suspend fun until(what: String, holds: () -> Boolean) {
    withTimeout(PATIENCE) { while (!holds()) delay(20) }
    println("ok: $what")
}

private fun State.names() = users().map { it.name }

private fun start(home: File, name: String, player: Player?, videos: Videos?, passwords: Passwords): Niketsu {
    val folder = File(home, name)
    val platform = Platform("$folder/config", "$folder/data", localNetwork = false)
    return Niketsu.start(platform, player, videos, passwords)
}

private suspend fun Niketsu.join(name: String, relay: String, port: String) {
    changeSettings(relay, port.toUShort(), joinOnStart = false, keepSharing = false)
    joinRoom(name, "lounge", "secret")
    until("$name is in the room") { it.inRoom() && name in it.names() }
}

private fun Duration?.isNear(other: Duration) =
    this != null && (this - other).abs() < Duration.ofSeconds(1)

fun main(args: Array<String>) = meet(args)

/**
 * What is tried, with the relay's address, its port and a folder to use.
 * [onScreen] is handed the screen of niketsu's own player, which is paused in
 * the clip.
 */
fun meet(args: Array<String>, onScreen: suspend (Screen) -> Unit = {}) = runBlocking {
    val (relay, port, home) = args
    val videos = File(home, "videos").apply { mkdirs() }
    val content = clip()
    File(videos, CLIP).writeBytes(content)
    File(videos, "notes.txt").writeText("no video")

    val passwords = KeptPasswords()
    val alicePlayer = SilentPlayer()
    val bobPlayer = SilentPlayer()
    val alice = start(File(home), "alice", alicePlayer, Documents(videos), passwords)
    val bob = start(File(home), "bob", bobPlayer, null, KeptPasswords())

    alice.changeFolders(listOf("content://videos"))
    alice.until("the app's library is scanned, without what is no video") { it.library() == "1 video" }
    check(alice.searchLibrary("harbour").map { it.name } == listOf(CLIP))
    check(alice.recentlyAdded(Timespan.DAY) == listOf(CLIP))

    alice.join("alice", relay, port)
    bob.join("bob", relay, port)
    alice.until("alice sees both") { it.names() == listOf("alice", "bob") }
    check(passwords.kept.values.toList() == listOf("secret"))
    check("secret" !in File(home, "alice/config/config.toml").readText())

    bob.sendMessage("hello from Kotlin")
    alice.until("alice reads what bob wrote") { state ->
        state.chat().any { it.author == "bob" && it.text == "hello from Kotlin" && !it.own }
    }

    alice.addVideos(listOf(CLIP), null)
    check(alice.addFromClipboard("Lost Reel.mkv ", null) == null)
    checkNotNull(alice.addFromClipboard("no video", null))
    alice.play(CLIP)
    bob.until("bob has alice's playlist and what plays") { state ->
        state.playlist().size == 2 && state.playing() == CLIP
    }
    check(bob.searchPlaylist("reel").map { it.name } == listOf("Lost Reel.mkv"))
    until("alice's player has the video by its URI") {
        (alicePlayer.source as? Source.Uri)?.uri == "content://videos/$CLIP"
    }

    alice.toggleSharing()
    alice.until("alice's app says that the video is shared") { it.sharingNote() != null }
    bob.until("bob can stream it") { it.canStream() }
    bob.streamFromUser()
    until("bob's player has the stream") { bobPlayer.source is Source.Stream }
    val stream = (bobPlayer.source as Source.Stream).stream
    val read = ByteArrayOutputStream()
    while (true) {
        val bytes = stream.read(read.size().toULong(), 100_000u)
        if (bytes.isEmpty()) break
        read.write(bytes)
    }
    check(read.toByteArray().contentEquals(content)) { "read ${read.size()} other bytes" }
    println("ok: the stream is the file, ${read.size()} bytes")

    val watching = async { bob.states().collect {} }
    delay(100)
    bob.close()
    withTimeout(PATIENCE) { watching.await() }
    println("ok: what watched bob has ended")
    alice.until("alice sees bob leave") { it.names() == listOf("alice") }

    check(alice.screen() == null)
    val carol = start(File(home), "carol", null, null, KeptPasswords())
    val screen = checkNotNull(carol.screen())
    check(screen.playing() == null)
    carol.join("carol", relay, port)
    carol.until("carol can stream it") { it.canStream() }
    carol.streamFromUser()
    until("carol's mpv has the stream") { screen.playing()?.length.isNear(LENGTH) }
    check(screen.playing()!!.paused)

    val there = Duration.ofSeconds(30)
    screen.seek(there)
    until("alice follows carol to another position") { alicePlayer.position().isNear(there) }
    screen.play()
    until("alice plays when carol does") { alicePlayer.isPaused() == false }
    until("carol's mpv plays the stream") { screen.playing()!!.position > there.plusSeconds(1) }
    screen.setSpeed(1.5)
    until("alice plays at carol's speed") { alicePlayer.speed == 1.5 }
    check(screen.playing()!!.speed == 1.5)
    screen.pause()
    until("alice pauses when carol does") { alicePlayer.isPaused() == true }
    onScreen(screen)

    carol.close()
    alice.until("alice sees carol leave") { it.names() == listOf("alice") }
    check(screen.playing() == null)
    alice.readSavedPlaylists()
    val saved = alice.searchSavedPlaylists("lounge").single()
    check(saved.title.startsWith("lounge, ") && saved.videos == listOf(CLIP, "Lost Reel.mkv"))
    println("ok: the playlist is among alice's saved ones")
    alice.close()
    println("SMOKE OK")
}
