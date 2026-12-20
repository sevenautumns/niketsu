package de.autumnal.niketsu.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.backhandler.BackHandler
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.text.font.FontWeight

/** A page, the one behind it being the one that is gone back to. */
internal enum class Page { Room, Menu, JoinRoom, Library, Themes, Settings, Help, Add }

/** All of niketsu: the room, or the form to join one, and what is behind the menu. */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun Niketsu(shown: Shown, words: Words, asks: Asks, player: Player, display: Display, look: Look) =
    Surface(Modifier.fillMaxSize()) {
        var page by rememberSaveable { mutableStateOf(Page.Room) }
        // what is chosen below the room's bar still is after another page, and so
        // are the options of the playback, which lie in its place while they are open
        var pane by rememberSaveable { mutableStateOf(Pane.Chat) }
        var options by rememberSaveable { mutableStateOf(false) }
        // the time span of the recently added videos stays as it was picked
        var timespan by rememberSaveable { mutableStateOf(words.usualTimespan) }
        val light = MaterialTheme.colorScheme.surface.luminance() > 0.5f
        LaunchedEffect(light) { display.ground(light) }
        // the settings are also one touch from the form, and lead back to it
        var settingsFrom by rememberSaveable { mutableStateOf(Page.Menu) }
        // what is typed into the form stays while another page is open
        val forms = rememberSaveableStateHolder()
        val back = {
            page = when (page) {
                Page.Settings -> settingsFrom
                Page.Room, Page.Menu, Page.Add -> Page.Room
                else -> Page.Menu
            }
        }
        BackHandler(page != Page.Room) { back() }
        when (if (display.small) Page.Room else page) {
            Page.Menu -> Menu(shown, words, look, {
                settingsFrom = Page.Menu
                page = it
            }, back)
            Page.Library -> Library(shown, words, asks, back)
            Page.Themes -> Themes(words, look, back)
            Page.Settings -> Settings(shown, words, asks, look, back)
            Page.Help -> Help(words, back)
            Page.Add -> Add(shown, words, asks, timespan, { timespan = it }, back)
            Page.JoinRoom -> Column(Modifier.safeDrawingPadding()) {
                PageBar(words.joinRoom, words, back)
                JoinRoom(shown.joinForm, words) {
                    asks.joinRoom(it)
                    page = Page.Room
                }
            }
            // a video goes on to play when its room is lost
            Page.Room -> if (shown.inRoom || shown.playing != null) {
                Room(
                    shown,
                    words,
                    asks,
                    player,
                    display,
                    pane,
                    options,
                    // a pane chosen by its glyph closes the options
                    show = {
                        pane = it
                        options = false
                    },
                    open = { options = it },
                    joinRoom = { page = Page.JoinRoom },
                    add = { page = Page.Add },
                    menu = { page = Page.Menu },
                )
            } else {
                // a form that core fills anew is another one
                forms.SaveableStateProvider(shown.joinForm.toString()) {
                    val settings = {
                        settingsFrom = Page.Room
                        page = Page.Settings
                    }
                    NoRoom(shown, words, asks, settings) { page = Page.Menu }
                }
            }
        }
    }

/** The program's name, and the dots the menu is behind. */
@Composable
internal fun NameBar(words: Words, menu: () -> Unit) = Row(
    Modifier.fillMaxWidth().padding(start = Size.L),
    Arrangement.SpaceBetween,
    Alignment.CenterVertically,
) {
    val style = MaterialTheme.typography.titleMedium
    Text(words.niketsu, style = style, fontWeight = FontWeight.Bold)
    GlyphButton(Glyphs.More, words.menu, menu)
}

/** What a page is about, and the way back. */
@Composable
internal fun PageBar(title: String, words: Words, back: () -> Unit) =
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        GlyphButton(Glyphs.Back, words.back, back)
        Text(title, style = MaterialTheme.typography.titleMedium)
    }

/** Why the user is in no room, and the way into one. */
@Composable
private fun NoRoom(shown: Shown, words: Words, asks: Asks, settings: () -> Unit, menu: () -> Unit) =
    Column(Modifier.safeDrawingPadding()) {
        NameBar(words, menu)
        JoinRoom(
            shown.joinForm,
            words,
            shown.joining,
            heading = {
                Toned(shown.room, style = MaterialTheme.typography.titleLarge)
                shown.roomFailure?.let { Toned(it, lines = 5) }
            },
            // the relay, which a room is reached through, is set there
            below = { TextButton(settings, Modifier.fillMaxWidth()) { Text(words.settings) } },
            join = asks::joinRoom,
        )
    }
