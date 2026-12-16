package de.autumnal.niketsu.app

import android.content.Context
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import de.autumnal.niketsu.ui.Look
import de.autumnal.niketsu.ui.Theme

private const val THEME = "theme"

/** The theme that was chosen, kept by its name in a file of the app's own. */
internal class KeptLook(context: Context, themes: List<Theme>) : Look {
    private val kept = context.getSharedPreferences("look", Context.MODE_PRIVATE)

    override var theme by mutableStateOf(
        kept.getString(THEME, null)?.let { name -> themes.find { it.name == name } },
    )
        private set

    override fun choose(theme: Theme?) {
        this.theme = theme
        // without a name nothing is kept, which is the same as the system
        kept.edit { putString(THEME, theme?.name) }
    }
}
