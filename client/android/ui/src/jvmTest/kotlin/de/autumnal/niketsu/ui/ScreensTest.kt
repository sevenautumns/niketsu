package de.autumnal.niketsu.ui

import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size as Window
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.ComposeUiTest
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SkikoComposeUiTest
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertHasNoClickAction
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertIsNotSelected
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.click
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasScrollToIndexAction
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onChildren
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performMouseInput
import androidx.compose.ui.test.performScrollToIndex
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.hasProgressBarRangeInfo
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
import androidx.compose.ui.unit.Density
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import kotlin.time.Duration.Companion.minutes
import kotlin.time.Duration.Companion.seconds
import kotlin.time.ExperimentalTime

private val Upright = Window(720f, 1440f)
private val Sideways = Window(1440f, 720f)
private val Small = Window(720f, 1100f)
private val Tablet = Window(2360f, 1640f)

private const val FIRST = "Harbour Lights - 01.mkv"
private const val THIRD = "Harbour Lights - 03.mkv"

@OptIn(ExperimentalTestApi::class, ExperimentalTime::class)
class ScreensTest {
    private val asks = Asked()
    private val shown = mutableStateOf(inRoom)
    private val display = StillDisplay()
    private val look = StillLook()

    private fun screens(
        player: StillPlayer = StillPlayer(loaded = true),
        window: Window = Upright,
        test: ComposeUiTest.() -> Unit,
    ) = SkikoComposeUiTest(window.width.toInt(), window.height.toInt(), density = Density(2f)).runTest {
        setContent { NiketsuTheme(words, look) { Niketsu(shown.value, words, asks, player, display, look) } }
        test()
    }

    private fun ComposeUiTest.gone(text: String) = onAllNodesWithText(text).assertCountEquals(0)

    private fun ComposeUiTest.press(name: String) = onNodeWithContentDescription(name).performClick()

    /** A touch on the picture, beside every control. */
    private fun ComposeUiTest.touchPicture() =
        onRoot().performTouchInput { click(Offset(60f, 250f)) }

    private fun ComposeUiTest.openPlaylist() = press(words.playlist)

    @Test
    fun `in no room there is the form, which joins with what is typed`() {
        shown.value = alone
        screens {
            onNodeWithText("Not in a room").assertIsDisplayed()
            onNodeWithText(words.username.label).performTextInput("bob")
            onNodeWithText(words.room.label).performTextInput("lounge")
            onNodeWithText(words.password.label).performTextInput("secret")
            onNodeWithText(words.joinRoom).performClick()
            assertEquals(listOf("join ${JoinForm("bob", "lounge", "secret")}"), asks.asked)
        }
    }

    @Test
    fun `why there is no room stands above the form`() {
        shown.value = keptOut
        screens { onNodeWithText(keptOut.roomFailure!!.text).assertIsDisplayed() }
    }

    @Test
    fun `that a room is joined is said until there is an answer`() {
        shown.value = keptOut
        screens {
            onNodeWithText(words.joinRoom).performClick()
            shown.value = joins
            onNodeWithText(joins.room.text).assertIsDisplayed()
            onNode(hasProgressBarRangeInfo(ProgressBarRangeInfo.Indeterminate)).assertIsDisplayed()
            shown.value = keptOut
            gone(joins.room.text)
            onNode(hasProgressBarRangeInfo(ProgressBarRangeInfo.Indeterminate)).assertDoesNotExist()
        }
    }

    @Test
    fun `the settings are one touch from the form, which keeps what is typed`() {
        shown.value = keptOut
        screens {
            onNodeWithText(words.room.label).performTextInput("lounge")
            onNodeWithText(words.settings).performClick()
            onNodeWithText(words.relay.label).assertIsDisplayed()
            press(words.back)
            onNodeWithText("lounge").assertIsDisplayed()
        }
    }

    @Test
    fun `the menu leads to another room, and back`() = screens {
        onNodeWithText(words.niketsu).assertIsDisplayed()
        press(words.menu)
        onNodeWithText(words.joinRoom).performClick()
        press(words.back)
        press(words.back)
        onNodeWithText("Room lounge").assertIsDisplayed()
        assertEquals(emptyList(), asks.asked)
    }

    @Test
    fun `below the room's bar lies what its glyph chooses, the chat at first`() = screens {
        val place = onNodeWithText(words.message.placeholder)
        place.assertIsDisplayed()
        onNodeWithContentDescription(words.chat).assertIsSelected()
        gone(FIRST)
        openPlaylist()
        onNodeWithText(FIRST).assertIsDisplayed()
        place.assertDoesNotExist()
        // the room's bar stays; its name answers no touch, its glyph shows who is in it
        onNodeWithText("Room lounge").assertHasNoClickAction()
        press(words.users)
        onNodeWithText("alice").assertIsDisplayed()
        onNodeWithContentDescription(words.users).assertIsSelected()
        press(words.chat)
        place.assertIsDisplayed()
    }

    @Test
    fun `a room that is lost while the video plays is joined again from the room's bar`() {
        shown.value = inRoom.copy(inRoom = false, room = keptOut.room, roomFailure = keptOut.roomFailure)
        screens {
            onNodeWithText(keptOut.roomFailure!!.text).assertIsDisplayed()
            onNodeWithText(keptOut.room.text).assertHasNoClickAction()
            onNodeWithText(words.joinRoom).performClick()
            onNodeWithText(words.username.label).assertIsDisplayed()
        }
    }

    @Test
    fun `a touch plays a video, and its changes are undone`() = screens {
        openPlaylist()
        onNodeWithText(FIRST).performClick()
        press(words.undo)
        onNodeWithContentDescription(words.redo).assertIsNotEnabled()
        assertEquals(listOf("play $FIRST", "undo"), asks.asked)
    }

    @Test
    fun `holding a video picks it, and touches pick more`() = screens {
        openPlaylist()
        onNodeWithText(THIRD).performTouchInput { longClick() }
        onNodeWithText("1 video").assertIsDisplayed()
        onNodeWithText(FIRST).performClick()
        onNodeWithText("2 videos").assertIsDisplayed()
        onNodeWithText(words.play).assertIsNotEnabled()
        // in the order of the playlist
        onNodeWithText(words.remove).performClick()
        assertEquals(listOf("remove [$FIRST, $THIRD]"), asks.asked)
        gone(words.remove)
    }

    @Test
    fun `a mouse over a video finds its grip, which picks the video and drags it at once`() = screens {
        openPlaylist()
        // nothing is over a video: no grip shows
        onAllNodesWithContentDescription(words.move).assertCountEquals(0)
        val third = onNodeWithText(THIRD)
        third.performMouseInput { moveTo(Offset(width - 20f, centerY)) }
        onNodeWithContentDescription(words.move).assertIsDisplayed()
        third.performMouseInput { click(Offset(width - 20f, centerY)) }
        onNodeWithText("1 video").assertIsDisplayed()
        third.assertIsSelected()
        assertEquals(emptyList(), asks.asked)
        // another one, picked as its grip is pressed, and dragged with the first
        val first = onNodeWithText(FIRST)
        first.performMouseInput { moveTo(Offset(width - 20f, centerY)) }
        first.performMouseInput { press() }
        onNodeWithText("2 videos").assertIsDisplayed()
        first.performMouseInput {
            moveBy(Offset(0f, height * 3f))
            release()
        }
        assertEquals(listOf("move [$FIRST, $THIRD] before null"), asks.asked)
    }

    @Test
    fun `a video that is gone is picked no more`() = screens {
        openPlaylist()
        onNodeWithText(FIRST).performTouchInput { longClick() }
        shown.value = inRoom.copy(playlist = inRoom.playlist.drop(1))
        waitForIdle()
        gone(words.remove)
    }

    @Test
    fun `picked videos are dragged by their grip`() = screens {
        openPlaylist()
        onNodeWithText(FIRST).performTouchInput { longClick() }
        onNodeWithText(THIRD).performClick()
        val row = onNodeWithText(THIRD)
        row.performTouchInput {
            down(Offset(width - 20f, centerY))
            moveBy(Offset(0f, height / 2f))
            moveBy(Offset(0f, height * 3f))
            up()
        }
        row.performTouchInput {
            down(Offset(width - 20f, centerY))
            moveTo(Offset(width - 20f, centerY - height - 4f))
            up()
        }
        val both = "[$FIRST, $THIRD]"
        assertEquals(listOf("move $both before null", "move $both before $PLAYS"), asks.asked)
        onNodeWithText("2 videos").assertIsDisplayed()
    }

    @Test
    fun `the finger that holds a video drags it`() = screens {
        openPlaylist()
        onNodeWithText(FIRST).performTouchInput {
            down(center)
            advanceEventTime(viewConfiguration.longPressTimeoutMillis + 100)
            move()
        }
        onNodeWithText("1 video").assertIsDisplayed()
        onNodeWithText(FIRST).performTouchInput {
            moveBy(Offset(0f, height * 3f))
            up()
        }
        assertEquals(listOf("move [$FIRST] before null"), asks.asked)
        gone(words.remove)
    }

    @Test
    fun `a finger that moves at once drags nothing`() = screens {
        openPlaylist()
        onNodeWithText(FIRST).performTouchInput { swipeDown(centerY, centerY + height * 2f) }
        assertEquals(emptyList(), asks.asked)
        gone(words.remove)
    }

    @Test
    fun `a name is shown in full`() = screens {
        openPlaylist()
        val name = inRoom.playlist.last().name
        onNodeWithText(name).performTouchInput { longClick() }
        onNodeWithText(words.showFullName).performClick()
        onAllNodesWithText(name).assertCountEquals(2)
    }

    @Test
    fun `a video is streamed only while nothing of it is loaded`() {
        val player = StillPlayer(loaded = false)
        screens(player) {
            onNodeWithText(words.streamFromUser).performClick()
            assertEquals(listOf("stream"), asks.asked)
            player.now = Playing(0.minutes, 24.minutes, paused = true, 1.0)
            mainClock.advanceTimeBy(1_000)
            gone(words.streamFromUser)
        }
    }

    @Test
    fun `the controls move the player`() {
        val player = StillPlayer(loaded = true)
        screens(player) {
            onAllNodesWithContentDescription(words.resume).assertCountEquals(0)
            touchPicture()
            onNodeWithText("12:00").assertIsDisplayed()
            press(words.skipForward)
            assertEquals(12.minutes + 10.seconds, player.now?.position)
            onNodeWithContentDescription(words.position)
                .performSemanticsAction(SemanticsActions.SetProgress) { it(0.25f) }
            assertEquals(6.minutes, player.now?.position)
            player.seek(4.seconds)
            mainClock.advanceTimeBy(1_000)
            press(words.skipBack)
            assertEquals(0.minutes, player.now?.position)
            press(words.resume)
            assertEquals(false, player.now?.paused)
        }
    }

    @Test
    fun `the handle stays where it was let go until the player is there`() {
        val player = StillPlayer(loaded = true, arrives = false)
        screens(player) {
            touchPicture()
            onNodeWithContentDescription(words.position)
                .performSemanticsAction(SemanticsActions.SetProgress) { it(0.25f) }
            assertEquals(6.minutes, player.sought)
            mainClock.advanceTimeBy(1_000)
            onNodeWithText("6:00").assertIsDisplayed()
            gone("12:00")
            // there, and on from there
            player.now = player.now?.copy(position = 6.minutes)
            mainClock.advanceTimeBy(1_000)
            player.now = player.now?.copy(position = 6.minutes + 3.seconds)
            mainClock.advanceTimeBy(1_000)
            onNodeWithText("6:03").assertIsDisplayed()
            // a player that never gets there is shown where it is, after a while
            onNodeWithContentDescription(words.position)
                .performSemanticsAction(SemanticsActions.SetProgress) { it(0.5f) }
            mainClock.advanceTimeBy(1_000)
            onNodeWithText("12:00").assertIsDisplayed()
            mainClock.advanceTimeBy(5_000)
            onNodeWithText("6:03").assertIsDisplayed()
        }
    }

    @Test
    fun `the controls go by themselves while the video plays`() {
        val player = StillPlayer(loaded = true)
        screens(player) {
            touchPicture()
            mainClock.advanceTimeBy(10_000)
            onNodeWithContentDescription(words.resume).assertIsDisplayed()
            press(words.resume)
            mainClock.advanceTimeBy(10_000)
            onAllNodesWithContentDescription(words.pause).assertCountEquals(0)
        }
    }

    @Test
    fun `the speed is the room's, the tracks are the user's`() {
        val player = StillPlayer(loaded = true)
        screens(player) {
            press(words.playback)
            onNodeWithText("1.5×").performClick()
            assertEquals(1.5, player.now?.speed)
            onNodeWithText(words.noSubtitles).performClick()
            onNodeWithText("English").performClick()
            mainClock.advanceTimeBy(1_000)
            onNodeWithText(words.noSubtitles).assertIsSelected()
            onNodeWithText("English").assertIsSelected()
            val chosen = player.tracks().filter { it.chosen }.map { it.name }
            assertEquals(listOf("English"), chosen)
            // no glyph is marked while they lie where the chat did
            onNodeWithContentDescription(words.chat).assertIsNotSelected()
            // the button that opened them closes them, and so does a glyph
            press(words.playback)
            onNodeWithText(words.message.placeholder).assertIsDisplayed()
            onNodeWithContentDescription(words.chat).assertIsSelected()
            press(words.playback)
            openPlaylist()
            gone(words.speed)
            onNodeWithText(FIRST).assertIsDisplayed()
        }
    }

    @Test
    fun `where the video is alone its options open from the picture`() = screens(window = Sideways) {
        touchPicture()
        press(words.playback)
        onNodeWithText(words.speed).assertIsDisplayed()
    }

    @Test
    fun `found videos are added together, whatever was searched for between`() = screens {
        openPlaylist()
        press(words.addToPlaylist)
        // the page is called as its button is
        val add = onNode(hasText(words.addToPlaylist) and hasClickAction())
        add.assertIsNotEnabled()
        val field = onNode(hasSetTextAction())
        field.performTextInput("rain")
        onNodeWithText("A Short Film About Rain.webm").performClick()
        field.performTextReplacement("ferry - 07")
        gone("A Short Film About Rain.webm")
        onNodeWithText("Night Ferry - 07.mkv").performClick()
        field.performTextReplacement("nothing like it")
        onNodeWithText("Nothing found").assertIsDisplayed()
        onNodeWithText("${words.addToPlaylist} (2)").performClick()
        val both = "[A Short Film About Rain.webm, Night Ferry - 07.mkv]"
        assertEquals(listOf("add $both"), asks.asked)
        // back at the playlist
        onNodeWithText(FIRST).assertIsDisplayed()
    }

    @Test
    fun `a library without folders is not searched, and a folder is added where its videos would be`() {
        shown.value = inRoom.copy(folders = emptyList(), library = "0 videos")
        screens {
            openPlaylist()
            press(words.addToPlaylist)
            onNodeWithText(words.noFolders).assertIsDisplayed()
            onNode(hasSetTextAction()).assertDoesNotExist()
            gone(words.recentlyAdded)
            onNodeWithText(words.savedPlaylists).assertIsDisplayed()
            onNodeWithText(words.addFolder).performClick()
            assertEquals(listOf("add a folder"), asks.asked)
            // with a folder there is something to search
            shown.value = inRoom
            onNode(hasSetTextAction()).assertIsDisplayed()
            gone(words.noFolders)
        }
    }

    @Test
    fun `what the clipboard holds is added, or it is said why not`() = screens {
        openPlaylist()
        press(words.addToPlaylist)
        asks.refused = Said("This is neither a URL nor the name of a video", Tone.Error)
        onNodeWithText(words.addFromClipboard).performClick()
        onNodeWithText(asks.refused!!.text).assertIsDisplayed()
        asks.refused = null
        onNodeWithText(words.addFromClipboard).performClick()
        onNodeWithText(FIRST).assertIsDisplayed()
    }

    @Test
    fun `the menu leads to the folders, which are added and removed, and scanned`() = screens {
        press(words.menu)
        onNodeWithText(words.libraryFolders).performClick()
        onNodeWithText("SD card").assertIsDisplayed()
        onAllNodesWithContentDescription(words.removeFolder)[0].performClick()
        onNodeWithText(words.addFolder).performClick()
        onNodeWithText(words.rescanLibrary).performClick()
        shown.value = inRoom.copy(library = "Scanning 0%", scanning = true)
        onNodeWithText("Scanning 0%").assertIsDisplayed()
        onNodeWithText(words.stopScan).performClick()
        val asked = listOf("remove folder content://series", "add a folder", "rescan", "stop scan")
        assertEquals(asked, asks.asked)
    }

    @Test
    fun `the recently added videos are there until something is typed`() = screens {
        openPlaylist()
        press(words.addToPlaylist)
        onNodeWithText(words.recentlyAdded).assertIsDisplayed()
        onNodeWithText("Past day").performClick()
        onNodeWithText("Nothing was added in this time span").assertIsDisplayed()
        onNode(hasSetTextAction()).performTextInput("rain")
        gone(words.recentlyAdded)
        press(words.back)
        // the time span stays as it was picked, what was typed does not
        press(words.addToPlaylist)
        onNodeWithText("Past day").assertIsSelected()
    }

    @Test
    fun `a saved playlist is added whole`() = screens {
        openPlaylist()
        press(words.addToPlaylist)
        onNodeWithText(words.savedPlaylists).performClick()
        onNode(hasText(words.addToPlaylist) and hasClickAction()).assertIsNotEnabled()
        onNodeWithText("lounge, 2026-12-12 21:40").performClick()
        onNodeWithText("Night Ferry - 01.mkv").assertIsDisplayed()
        onNodeWithText("${words.addToPlaylist} (2)").performClick()
        assertEquals(listOf("add [Night Ferry - 01.mkv, $PLAYS]"), asks.asked)
        onNodeWithText(FIRST).assertIsDisplayed()
    }

    @Test
    fun `a video of the playlist is searched for, and gone to`() = screens {
        openPlaylist()
        press(words.searchPlaylist)
        onNode(hasSetTextAction()).performTextInput("03")
        gone(FIRST)
        onNodeWithText(THIRD).performClick()
        // it is the one picked, in the whole playlist
        onNodeWithText("1 video").assertIsDisplayed()
        onNodeWithText(THIRD).assertIsSelected()
        onNodeWithText(FIRST).assertIsDisplayed()
        assertEquals(emptyList(), asks.asked)
    }

    @Test
    fun `the way back to the playing video is there once it is out of sight`() {
        val others = (1..60).map { inRoom.playlist.first().copy(name = "Night Ferry - %02d.mkv".format(it)) }
        shown.value = inRoom.copy(playlist = inRoom.playlist + others)
        screens {
            openPlaylist()
            onAllNodesWithContentDescription(words.goToPlaying).assertCountEquals(0)
            onNode(hasScrollToIndexAction()).performScrollToIndex(50)
            gone(FIRST)
            // it lies where the last of the picked ones has its grip
            val last = onNodeWithText(others[48].name)
            last.performTouchInput { longClick() }
            onAllNodesWithContentDescription(words.goToPlaying).assertCountEquals(0)
            last.performClick()
            press(words.goToPlaying)
            onNodeWithText(FIRST).assertIsDisplayed()
        }
    }

    @Test
    fun `a switch takes effect at once, the relay and its port once confirmed`() = screens {
        press(words.menu)
        onNodeWithText(words.settings).performClick()
        val kept = inRoom.settings
        onNodeWithText(words.keepSharing).performClick()
        onNodeWithText(words.confirm).assertIsNotEnabled()
        onNodeWithText(words.port.label).performTextReplacement("port")
        onNodeWithText("The port is a number from 1 to 65535.").assertIsDisplayed()
        onNodeWithText(words.confirm).assertIsNotEnabled()
        onNodeWithText(words.port.label).performTextReplacement("7000")
        onNodeWithText(words.confirm).performClick()
        assertEquals(listOf("${kept.copy(keepSharing = true)}", "${kept.copy(port = 7000)}"), asks.asked)
    }

    @Test
    fun `a chosen theme is the look until the defaults are restored`() = screens {
        press(words.menu)
        onNodeWithText(words.theme).performClick()
        onNodeWithText(words.sameAsSystem).assertIsSelected()
        onNodeWithText(TokyoNight.name).performClick()
        assertEquals(TokyoNight, look.theme)
        runOnIdle { assertEquals(false, display.light) }
        onNodeWithText("Light").performClick()
        runOnIdle { assertEquals(true, display.light) }
        press(words.back)
        onNodeWithText(words.settings).performClick()
        onNodeWithText(words.restoreDefaults).performClick()
        assertEquals(null, look.theme)
        assertEquals(listOf("defaults"), asks.asked)
    }

    @Test
    fun `the help says what can be done, as far as it fits what is typed`() = screens {
        press(words.menu)
        onNodeWithText(words.help).performClick()
        onNodeWithText("Play this video for the room.").assertIsDisplayed()
        onNode(hasSetTextAction()).performTextInput("Join")
        gone("Play this video for the room.")
        onNodeWithText("Enter a room with a username, a room name and a password.").assertIsDisplayed()
    }

    @Test
    fun `the playing video is shared where the user has it, and that can always be stopped`() = screens {
        press(words.playback)
        val share = onNodeWithText(words.shareVideo)
        share.assertIsNotEnabled()
        shown.value = inRoom.copy(canShare = true)
        share.performClick()
        shown.value = inRoom.copy(sharing = true, sharingNote = Said("Sharing", Tone.Good))
        share.performClick()
        assertEquals(listOf("share", "share"), asks.asked)
        press(words.playback)
        onNodeWithText("Sharing").assertIsDisplayed()
    }

    @Test
    fun `what a page cannot do is offered nowhere`() {
        shown.value = inPage
        screens(StillPlayer(loaded = true, tracks = false)) {
            press(words.playback)
            onNodeWithText(words.speed).assertIsDisplayed()
            gone(words.shareVideo)
            gone(words.subtitles)
            press(words.menu)
            onNodeWithText(words.libraryFolders).performClick()
            onNodeWithText("Series").assertIsDisplayed()
            gone(words.rescanLibrary)
            press(words.back)
            onNodeWithText(words.settings).performClick()
            onNodeWithText(words.joinOnStart).assertIsDisplayed()
            gone(words.keepSharing)
        }
    }

    @Test
    fun `the button fills the screen and turns it, and its other one gives it back`() = screens {
        touchPicture()
        press(words.fullScreen)
        waitForIdle()
        assertEquals(true, display.sideways)
        assertEquals(false, display.bars)
        assertEquals(true, display.filled)
        gone("Room lounge")
        touchPicture()
        gone(words.menu)
        // the room's switch is on the picture meanwhile
        onNodeWithContentDescription(words.ready).assertIsDisplayed()
        press(words.leaveFullScreen)
        waitForIdle()
        assertEquals(false, display.sideways)
        assertEquals(true, display.bars)
        assertEquals(false, display.filled)
        onNodeWithText("Room lounge").assertIsDisplayed()
    }

    @Test
    fun `a full screen is the video alone again, paused as well`() = screens(window = Sideways) {
        touchPicture()
        onNodeWithContentDescription(words.ready).assertIsDisplayed()
        mainClock.advanceTimeBy(4_000)
        onAllNodesWithContentDescription(words.ready).assertCountEquals(0)
    }

    @Test
    fun `it is the same picture wherever it is`() {
        val player = StillPlayer(loaded = true)
        screens(player) {
            touchPicture()
            press(words.fullScreen)
            waitForIdle()
            display.small = true
            waitForIdle()
            display.small = false
            touchPicture()
            press(words.leaveFullScreen)
            waitForIdle()
            onNodeWithText("Room lounge").assertIsDisplayed()
            display.small = true
            waitForIdle()
            assertEquals(1, player.pictures)
        }
    }

    @Test
    fun `sideways the video is alone, and the user is ready from there`() = screens(window = Sideways) {
        gone("Room lounge")
        onAllNodesWithContentDescription(words.ready).assertCountEquals(0)
        assertEquals(false, display.bars)
        touchPicture()
        onNodeWithText(inRoom.roomNote.text).assertIsDisplayed()
        press(words.ready)
        assertEquals(listOf("ready"), asks.asked)
        touchPicture()
        onAllNodesWithContentDescription(words.ready).assertCountEquals(0)
    }

    @Test
    fun `a window too low for more has the menu over its video`() = screens(window = Sideways) {
        // low, and not filled by the user: it is not asked to be more than it is
        assertEquals(false, display.filled)
        touchPicture()
        gone(words.leaveFullScreen)
        press(words.menu)
        onNodeWithText(words.settings).assertIsDisplayed()
    }

    @Test
    fun `over a video that is alone stands what others did to it, for a while`() {
        val late = line("bob started playback", over = true).let { it.copy(written = it.written - 1.minutes) }
        shown.value = inRoom.now().run { copy(chat = chat + late) }
        screens(window = Sideways) {
            onNodeWithText("alice paused playback").assertIsDisplayed()
            gone("bob joined the room")
            gone("bob started playback")
            mainClock.advanceTimeBy(7_000)
            gone("alice paused playback")
            // what went wrong stays longer
            onNodeWithText("Nobody in the room shares this video.").assertIsDisplayed()
            mainClock.advanceTimeBy(7_000)
            gone("Nobody in the room shares this video.")
        }
    }

    @Test
    fun `that the room is lost stands over the video until there is one again`() {
        val why = keptOut.roomFailure!!
        shown.value = inRoom.copy(inRoom = false, room = keptOut.room, roomFailure = why)
        screens(window = Sideways) {
            // longer than a line that went wrong stays over the video, 10 s, and fades
            mainClock.advanceTimeBy(11_000)
            onNodeWithText(why.text).assertIsDisplayed()
            shown.value = inRoom
            waitForIdle()
            gone(why.text)
        }
    }

    @Test
    fun `a small window is the picture alone, whatever page was open`() {
        shown.value = inRoom.now()
        screens {
            press(words.menu)
            display.small = true
            onRoot().onChildren().assertCountEquals(1)
            gone(words.settings)
            gone("alice paused playback")
            display.small = false
            onNodeWithText(words.settings).assertIsDisplayed()
        }
    }

    @Test
    fun `sideways without a video the room stays`() {
        shown.value = inRoom.copy(playing = null)
        screens(window = Sideways) { onNodeWithText("Room lounge").assertIsDisplayed() }
    }

    @Test
    fun `on a tablet the playlist lies below the video, and beside it the chat or the users`() =
        screens(window = Tablet) {
            onNodeWithText(FIRST).assertIsDisplayed()
            onNodeWithText(words.message.placeholder).assertIsDisplayed()
            onNodeWithText("Room lounge").assertIsDisplayed()
            // the playlist has its place, and no glyph; the room's bar heads the chat
            onAllNodesWithContentDescription(words.playlist).assertCountEquals(0)
            onNodeWithContentDescription(words.chat).assertIsSelected()
            press(words.users)
            onNodeWithText("alice").assertIsDisplayed()
            gone(words.message.placeholder)
            onNodeWithText(FIRST).assertIsDisplayed()
            press(words.chat)
            onNodeWithText(words.message.placeholder).assertIsDisplayed()
            // the options lie in the playlist's place, and leave the chat alone
            press(words.playback)
            onNodeWithText(words.speed).assertIsDisplayed()
            gone(FIRST)
            onNodeWithText(words.message.placeholder).assertIsDisplayed()
            onNodeWithContentDescription(words.chat).assertIsSelected()
            press(words.playback)
            onNodeWithText(FIRST).assertIsDisplayed()
        }

    @Test
    fun `a small screen keeps room for the chat`() = screens(window = Small) {
        onNodeWithText(words.message.placeholder).assertIsDisplayed()
        onNodeWithText("Nobody in the room shares this video.").assertIsDisplayed()
    }

    @Test
    fun `a message is sent, and an empty one is not`() = screens {
        val send = onNodeWithContentDescription(words.sendMessage)
        send.performClick()
        val field = onNode(hasSetTextAction())
        field.performTextInput("found them")
        send.performClick()
        send.performClick()
        assertEquals(listOf("say found them"), asks.asked)
        assertEquals("", field.fetchSemanticsNode().config[SemanticsProperties.EditableText].text)
    }

    @Test
    fun `the switch says that the user is ready or not, and it alone takes the touch`() = screens {
        val switch = onNodeWithContentDescription(words.ready)
        switch.assertIsOn()
        // the word before it is said once, by the switch, and answers no touch
        gone(words.ready)
        switch.performClick()
        assertEquals(listOf("ready"), asks.asked)
    }

    @Test
    fun `what is done to picked videos answers a touch on itself, not on its share of the bar`() = screens {
        openPlaylist()
        onNodeWithText(THIRD).performTouchInput { longClick() }
        val remove = onNodeWithText(words.remove)
        val bar = onRoot().fetchSemanticsNode().boundsInRoot
        // a third of the bar is wider than the glyph and the name
        assertTrue(remove.fetchSemanticsNode().boundsInRoot.width < bar.width / 4)
        remove.performClick()
        assertEquals(listOf("remove [$THIRD]"), asks.asked)
    }
}
