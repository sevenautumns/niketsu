package de.autumnal.niketsu.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

// Every colour and every size of the screens. No other file names one.

/** Sizes that are not left to the content or to Material. */
internal object Size {
    val XS = 2.dp
    val S = 4.dp
    val M = 8.dp
    val L = 16.dp

    /** What a finger can hit. */
    val Touch = 48.dp

    /** A form is no wider, on a tablet. */
    val Form = 480.dp

    /** The shape of the picture's place, whatever shape the video has. */
    const val PICTURE = 16f / 9f
}

private val Dark = darkColorScheme()
private val Light = lightColorScheme()

/** The theme is the system's, dark or light. */
@Composable
fun NiketsuTheme(content: @Composable () -> Unit) =
    MaterialTheme(if (isSystemInDarkTheme()) Dark else Light, content = content)

/** The one mapping of a tone to a colour. Good and Warning are none of Material's. */
@Composable
@ReadOnlyComposable
internal fun Tone.colour(): Color {
    val dark = isSystemInDarkTheme()
    val colours = MaterialTheme.colorScheme
    return when (this) {
        Tone.Normal -> colours.onSurface
        Tone.Muted -> colours.onSurfaceVariant
        Tone.Accent -> colours.primary
        Tone.Good -> if (dark) Color(0xFF8BD49C) else Color(0xFF1F6E37)
        Tone.Warning -> if (dark) Color(0xFFF2C063) else Color(0xFF7D5200)
        Tone.Error -> colours.error
    }
}

/** What lies around a picture, and on it. */
internal val PictureGround = Color.Black
internal val OnPicture = Color.White
internal val PictureShade = Color.Black.copy(alpha = 0.6f)

@Composable
internal fun Toned(
    said: Said,
    modifier: Modifier = Modifier,
    style: TextStyle = MaterialTheme.typography.bodyMedium,
    lines: Int = 1,
) = Text(
    said.text,
    modifier,
    color = said.tone.colour(),
    style = style,
    maxLines = lines,
    overflow = TextOverflow.Ellipsis,
)
