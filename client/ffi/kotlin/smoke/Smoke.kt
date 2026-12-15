// Two users meet in a room at a relay, through the bindings: the first one
// hosts, with videos from a library of the app, plays one and shares it, and
// the second one streams it. Run by smoke.sh.

import com.sun.jna.Library
import com.sun.jna.Native
import de.autumnal.niketsu.Niketsu
import de.autumnal.niketsu.Passwords
import de.autumnal.niketsu.Platform
import de.autumnal.niketsu.Player
import de.autumnal.niketsu.PlayerReports
import de.autumnal.niketsu.Source
import de.autumnal.niketsu.State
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
private const val CLIP = "Harbour Lights - 01.mkv"

/** A player that has loaded at once, and shows nothing. */
class SilentPlayer : Player {
    private lateinit var reports: PlayerReports

    @Volatile var source: Source? = null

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

    override fun setSpeed(speed: Double) {}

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

    override fun scan(folders: List<String>) = folders.flatMap { tree ->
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

private suspend fun until(what: String, holds: () -> Boolean) {
    withTimeout(PATIENCE) { while (!holds()) delay(20) }
    println("ok: $what")
}

private fun State.names() = users().map { it.name }

private fun start(home: File, name: String, player: Player, videos: Videos?, passwords: Passwords): Niketsu {
    val folder = File(home, name)
    val platform = Platform("$folder/config", "$folder/data", localNetwork = false)
    return Niketsu.start(platform, player, videos, passwords)
}

fun main(args: Array<String>) = meet(args)

/** What is tried, with the relay's address, its port and a folder to use. */
fun meet(args: Array<String>) = runBlocking {
    val (relay, port, home) = args
    val videos = File(home, "videos").apply { mkdirs() }
    val content = ByteArray(1_300_000) { (it % 251).toByte() }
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

    for ((user, name) in listOf(alice to "alice", bob to "bob")) {
        user.changeSettings(relay, port.toUShort(), joinOnStart = false, keepSharing = false)
        user.joinRoom(name, "lounge", "secret")
        user.until("$name is in the room") { it.inRoom() && name in it.names() }
    }
    alice.until("alice sees both") { it.names() == listOf("alice", "bob") }
    check(passwords.kept.values.toList() == listOf("secret"))
    check("secret" !in File(home, "alice/config/config.toml").readText())

    bob.sendMessage("hello from Kotlin")
    alice.until("alice reads what bob wrote") { state ->
        state.chat().any { it.author == "bob" && it.text == "hello from Kotlin" && !it.own }
    }

    alice.addVideos(listOf(CLIP, "Lost Reel.mkv"), null)
    alice.play(CLIP)
    bob.until("bob has alice's playlist and what plays") { state ->
        state.playlist().size == 2 && state.playing() == CLIP
    }
    until("alice's player has the video by its URI") {
        (alicePlayer.source as? Source.Uri)?.uri == "content://videos/$CLIP"
    }

    alice.toggleSharing()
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
    alice.close()
    println("SMOKE OK")
}
