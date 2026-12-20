// niketsu in the page, as wasm-bindgen hands it over: what
// `client/ffi/src/web` exports, by its names. A record crosses as JSON.
@file:JsModule("./niketsu_ffi.js")
@file:OptIn(ExperimentalWasmJsInterop::class)

package de.autumnal.niketsu.web

import kotlin.js.ExperimentalWasmJsInterop
import kotlin.js.JsName
import kotlin.js.Promise

@JsName("Niketsu")
external class Running : JsAny {
    fun state(): String

    fun watch(shown: (String) -> Unit)

    fun join_room(username: String, room: String, password: String)

    fun toggle_ready()

    fun send_message(message: String)

    fun play(name: String)

    fun add_videos(names: JsArray<JsString>, after: String?)

    fun remove_videos(names: JsArray<JsString>)

    fun move_videos(names: JsArray<JsString>, before: String?)

    fun undo_playlist_change()

    fun redo_playlist_change()

    fun stream_from_user()

    fun toggle_sharing()

    fun rescan_library()

    fun stop_scan()

    fun change_settings(relay: String, port: Int, join_on_start: Boolean, keep_sharing: Boolean)

    fun restore_defaults()

    fun add_from_clipboard(text: String, after: String?): String

    fun search_library(query: String): Promise<JsString>

    fun search_playlist(query: String): String

    fun recently_added(timespan: String): String

    fun read_saved_playlists(): Promise<JsAny?>

    fun search_saved_playlists(query: String): String

    fun add_folder(name: String, names: JsArray<JsString>, addresses: JsArray<JsString>, changed: JsArray<JsNumber>)

    fun remove_folder(id: String)

    fun user_resumes()

    fun user_pauses()

    fun user_seeks(seconds: Double)

    fun user_sets_speed(speed: Double)

    companion object {
        /** On the page's `<video>`, with a relay on this machine in a test. */
        fun start(video: JsAny, relay: String?, port: Int?): Running
    }
}

/** Every word of the screens that is in no state. */
@JsName("words")
external fun allWords(): String

external fun video_count(videos: Int): String

external fun found_note(rows: Int): String

external fun recent_note(rows: Int): String

external fun typed_port(typed: String): Int?

external fun port_note(typed: String): String

external fun help(typed: String): String

external fun clock(seconds: Double): String

/** What the theme is kept under in the browser's `localStorage`. */
external fun theme_key(): String
