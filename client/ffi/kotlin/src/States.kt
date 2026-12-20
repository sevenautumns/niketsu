package de.autumnal.niketsu

import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.flow

/**
 * What niketsu shows: now, and whenever it changes, until it stops. A slow
 * collector gets the newest state and not every one in between.
 */
fun Niketsu.states(): Flow<State> = flow {
    watch().use { watch ->
        while (true) emit(watch.next() ?: break)
    }
}
