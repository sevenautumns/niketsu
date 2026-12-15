// Smoke.kt in the runtime of an Android. Run by android.sh, through
// app_process: there is no app, so the context is the one of the system.

import android.content.Context
import android.os.Looper
import de.autumnal.niketsu.AndroidContext
import kotlin.system.exitProcess

object OnAndroid {
    @JvmStatic
    fun main(args: Array<String>) {
        val done = runCatching {
            AndroidContext.attach(systemContext())
            meet(args)
        }
        done.onFailure { it.printStackTrace() }
        exitProcess(if (done.isSuccess) 0 else 1)
    }

    private fun systemContext(): Context {
        Looper.prepareMainLooper()
        val threads = Class.forName("android.app.ActivityThread")
        val thread = threads.getMethod("systemMain").invoke(null)
        return threads.getMethod("getSystemContext").invoke(thread) as Context
    }
}
