package de.autumnal.niketsu.app

import android.app.ActivityManager
import android.app.Application
import android.content.Intent
import android.net.wifi.WifiManager
import android.os.Process
import de.autumnal.niketsu.AndroidContext
import de.autumnal.niketsu.Niketsu
import de.autumnal.niketsu.Platform
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.launch

/**
 * The process, which has the one niketsu there is: Android makes the screen
 * anew whenever it likes, and the room is to notice nothing of that.
 */
class NiketsuApp : Application() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    /**
     * Android drops what mDNS hears while nobody holds this. It is let go of
     * when it is forgotten, so it is kept.
     */
    private var multicast: WifiManager.MulticastLock? = null

    internal val documents by lazy { Documents(this) }
    internal val words by lazy { words() }
    internal val look by lazy { KeptLook(this, words.themes) }

    /** Fails with a `StartException` where niketsu does not start. */
    lateinit var niketsu: Deferred<Niketsu>
        private set

    override fun onCreate() {
        super.onCreate()
        AndroidContext.attach(this)
        val wifi = getSystemService(WifiManager::class.java)
        multicast = wifi?.createMulticastLock(packageName)?.apply { acquire() }
        niketsu = scope.async { start() }
    }

    /** With mpv as the player. */
    private fun start(): Niketsu {
        fun folder(name: String) = File(filesDir, name).path
        val platform = Platform(folder("config"), folder("data"), localNetwork = true)
        val niketsu = Niketsu.start(platform, player = null, documents, KeptPasswords(this))
        niketsu.screen()?.let { scope.launch(Dispatchers.Main) { Sound(this@NiketsuApp, it).share() } }
        return niketsu
    }

    /** Leaves niketsu, as closing its window does on a desktop: the process is what runs it. */
    fun quit() {
        getSystemService(ActivityManager::class.java).appTasks.forEach { it.finishAndRemoveTask() }
        // it ends the process once it is destroyed, where it runs
        if (!stopService(Intent(this, RoomService::class.java))) end()
    }

    /**
     * Not to be called while the service answers Android: what it is killed
     * over it is asked again as soon as there is a process, and one that was
     * asked to quit would quit at every start.
     */
    fun end() = Process.killProcess(Process.myPid())
}
