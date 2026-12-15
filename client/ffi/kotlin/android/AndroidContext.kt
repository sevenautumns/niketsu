package de.autumnal.niketsu

import android.content.Context

/** What niketsu needs of Android before it starts. */
object AndroidContext {
    init {
        System.loadLibrary("niketsu_ffi")
    }

    /**
     * To be called once before [Niketsu.start], with the context of the
     * application: niketsu asks it for the name servers of the network.
     */
    @JvmStatic external fun attach(context: Context)
}
