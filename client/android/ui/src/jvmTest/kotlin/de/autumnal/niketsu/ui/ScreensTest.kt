package de.autumnal.niketsu.ui

import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.ComposeUiTest
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.SkikoComposeUiTest
import androidx.compose.ui.geometry.Size as Window
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.test.performTextInput
import androidx.compose.ui.unit.Density
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.time.Duration.Companion.minutes

private val Upright = Window(720f, 1440f)
private val Sideways = Window(1440f, 720f)

@OptIn(ExperimentalTestApi::class)
class ScreensTest {
    private val asks = Asked()
    private val shown = mutableStateOf(inRoom)

    private fun screens(
        player: StillPlayer = StillPlayer(loaded = true),
        window: Window = Upright,
        test: ComposeUiTest.() -> Unit,
    ) = SkikoComposeUiTest(window.width.toInt(), window.height.toInt(), density = Density(2f)).runTest {
        setContent { NiketsuTheme { Niketsu(shown.value, words, asks, player) } }
        test()
    }

    private fun ComposeUiTest.gone(text: String) = onAllNodesWithText(text).assertCountEquals(0)

    @Test
    fun `the join form is asked for on start and joins with what is typed`() {
        shown.value = alone
        screens {
            onNodeWithText(words.username.label).performTextInput("bob")
            onNodeWithText(words.room.label).performTextInput("lounge")
            onNodeWithText(words.password.label).performTextInput("secret")
            onAllNodesWithText(words.joinRoom)[1].performClick()
            assertEquals(listOf("join ${JoinForm("bob", "lounge", "secret")}"), asks.asked)
            onNodeWithText("Not in a room").assertIsDisplayed()
        }
    }

    @Test
    fun `the join form is not asked for when niketsu joins by itself, and can be left`() = screens {
        onNodeWithText("Room lounge").assertIsDisplayed()
        onNodeWithText(words.joinRoom).performClick()
        gone("Room lounge")
        onNodeWithText(words.back).performClick()
        onNodeWithText("Room lounge").assertIsDisplayed()
        assertEquals(emptyList(), asks.asked)
    }

    @Test
    fun `why there is no room stands below the heading`() {
        shown.value = keptOut
        screens { onNodeWithText(keptOut.roomFailure!!.text).assertIsDisplayed() }
    }

    @Test
    fun `what can be done to a video shows once it is picked`() = screens {
        gone(words.play)
        onNodeWithText("Harbour Lights - 01.mkv").performClick()
        onNodeWithText(words.play).performClick()
        onNodeWithText(words.remove).performClick()
        val video = "Harbour Lights - 01.mkv"
        assertEquals(listOf("play $video", "remove $video"), asks.asked)
        // it is gone, and nothing else is picked in its place
        shown.value = inRoom.copy(playlist = inRoom.playlist.drop(1))
        waitForIdle()
        gone(words.remove)
    }

    @Test
    fun `a video is streamed only while nothing of it is loaded`() {
        val player = StillPlayer(loaded = false)
        screens(player) {
            onNodeWithText(words.streamFromUser).performClick()
            assertEquals(listOf("stream"), asks.asked)
            player.now = Playing(0.minutes, 24.minutes, paused = true)
            mainClock.advanceTimeBy(1_000)
            gone(words.streamFromUser)
        }
    }

    @Test
    fun `the controls move the player`() {
        val player = StillPlayer(loaded = true)
        screens(player) {
            onNodeWithText("12:00 / 24:00").assertIsDisplayed()
            onNodeWithContentDescription(words.resume).performClick()
            assertEquals(false, player.now?.paused)
            mainClock.advanceTimeBy(1_000)
            onNodeWithContentDescription(words.pause).performClick()
            assertEquals(true, player.now?.paused)
            onNodeWithContentDescription(words.position)
                .performSemanticsAction(SemanticsActions.SetProgress) { it(0.25f) }
            assertEquals(6.minutes, player.now?.position)
        }
    }

    @Test
    fun `sideways the video is alone, and a touch shows its controls`() = screens(window = Sideways) {
        gone("Room lounge")
        onAllNodesWithText("12:00 / 24:00").assertCountEquals(0)
        onRoot().performClick()
        onNodeWithText("12:00 / 24:00").assertIsDisplayed()
        onRoot().performClick()
        gone("12:00 / 24:00")
    }

    @Test
    fun `sideways without a video the room stays`() {
        shown.value = inRoom.copy(playing = null)
        screens(window = Sideways) { onNodeWithText("Room lounge").assertIsDisplayed() }
    }

    @Test
    fun `a message is sent, and an empty one is not`() = screens {
        onNodeWithText(words.chat).performClick()
        val send = onNodeWithContentDescription(words.sendMessage)
        send.performClick()
        onNodeWithText(words.message.placeholder).performTextInput("found them")
        send.performClick()
        send.performClick()
        assertEquals(listOf("say found them"), asks.asked)
    }

    @Test
    fun `the switch says that the user is ready or not`() = screens {
        onNodeWithText(words.ready).performClick()
        assertEquals(listOf("ready"), asks.asked)
    }
}
