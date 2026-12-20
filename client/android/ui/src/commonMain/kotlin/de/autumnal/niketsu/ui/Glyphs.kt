package de.autumnal.niketsu.ui

import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** The glyphs, each a path on a square of 24. An icon takes the colour around it. */
internal object Glyphs {
    val Play = filled("M7 4.5v15l12-7.5z")
    val Pause = filled("M6 5h4v14h-4zM14 5h4v14h-4z")
    val Send = filled("M3 20l18-8-18-8v6l12 2-12 2z")
    val More = filled(
        "M12 3.4a1.6 1.6 0 1 0 0 3.2a1.6 1.6 0 1 0 0-3.2z" +
            "M12 10.4a1.6 1.6 0 1 0 0 3.2a1.6 1.6 0 1 0 0-3.2z" +
            "M12 17.4a1.6 1.6 0 1 0 0 3.2a1.6 1.6 0 1 0 0-3.2z",
    )
    val Next = drawn("M9 6l6 6-6 6")
    val Back = drawn("M19 12H5M11 6l-6 6 6 6")
    val SkipBack = drawn("M4 4v5h5M4.6 9A8.5 8.5 0 1 1 3.5 13")
    val SkipForward = drawn("M20 4v5h-5M19.4 9A8.5 8.5 0 1 0 20.5 13")
    val Full = drawn("M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5")
    val LeaveFull = drawn("M9 4v5H4M20 9h-5V4M15 20v-5h5M4 15h5v5")
    val Tune = drawn(
        "M4 7h9M17 7h3M4 17h3M11 17h9M17 7a2 2 0 1 0-4 0a2 2 0 1 0 4 0" +
            "M11 17a2 2 0 1 0-4 0a2 2 0 1 0 4 0",
    )
    val Undo = drawn("M8 5L4 9l4 4M4 9h10a5.5 5.5 0 0 1 0 11h-4")
    val Redo = drawn("M16 5l4 4-4 4M20 9H10a5.5 5.5 0 0 0 0 11h4")
    val Close = drawn("M6 6l12 12M18 6L6 18")
    val Remove = drawn("M5 7h14M9 7V4h6v3M7 7l1 13h8l1-13")
    val Name = drawn("M4 7h16M4 12h16M4 17h10")
    val Grip = drawn("M5 9h14M5 15h14")
    val Add = drawn("M12 5v14M5 12h14")
    val Folder = drawn("M3 7a2 2 0 0 1 2-2h4l2 2.5h8a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z")
    val Search = drawn("M17.5 11a6.5 6.5 0 1 0-13 0a6.5 6.5 0 1 0 13 0M16 16l4.5 4.5")
    val Clipboard = drawn("M8 5h8a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2zM9.5 5V3h5v2")
    val Target = drawn("M17.5 12a5.5 5.5 0 1 0-11 0a5.5 5.5 0 1 0 11 0M12 3v4M12 17v4M3 12h4M17 12h4")
    val List = drawn("M4 6h16M4 12h16M4 18h10")
    val Check = drawn("M5 12.5l4.5 4.5L19 7.5")
    val Chat = drawn("M6 5h12a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-7l-5 4v-4a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z")
    val Users = drawn(
        "M12.5 8.5a3.5 3.5 0 1 0-7 0a3.5 3.5 0 1 0 7 0M2.5 20a6.5 6.5 0 0 1 13 0" +
            "M16 5.2a3.5 3.5 0 0 1 0 6.6M18.5 14.4a6.5 6.5 0 0 1 3 5.6",
    )

    private fun filled(path: String) =
        square { addPath(addPathNodes(path), fill = SolidColor(Color.Black)) }

    private fun drawn(path: String) = square {
        addPath(
            addPathNodes(path),
            stroke = SolidColor(Color.Black),
            strokeLineWidth = 1.8f,
            strokeLineCap = StrokeCap.Round,
            strokeLineJoin = StrokeJoin.Round,
        )
    }

    private fun square(draw: ImageVector.Builder.() -> Unit): ImageVector {
        val side = 24
        return ImageVector.Builder(
            defaultWidth = side.dp,
            defaultHeight = side.dp,
            viewportWidth = side.toFloat(),
            viewportHeight = side.toFloat(),
        ).apply(draw).build()
    }
}

/** A button that shows a glyph, and says its [name] to who does not see that. */
@Composable
internal fun GlyphButton(
    glyph: ImageVector,
    name: String,
    press: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    size: Dp = Size.Glyph,
    colour: Color = LocalContentColor.current,
) = Named(name, modifier) {
    IconButton(press, Modifier.size(Size.Touch), enabled) {
        val faded = if (enabled) colour else colour.faded()
        Icon(glyph, name, Modifier.size(size), faded)
    }
}

