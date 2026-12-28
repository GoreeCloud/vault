// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import android.content.Context
import android.content.Intent
import android.content.pm.ShortcutInfo
import android.content.pm.ShortcutManager
import android.graphics.drawable.Icon
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

/**
 * What somebody wants who holds the icon of Vault. Any app can ask for these, so all
 * they do is to open a page, and only once the vault is open.
 */
internal enum class Wish(val title: String, val says: String, val icon: String, val drawn: Int) {
    SEARCH("Search Vault", "Open it, and the search is ready.", LENS, R.drawable.shortcut_search),
    LOGIN("New login", "Open it, and a new login is ready.", PLUS, R.drawable.shortcut_login),
    PASSWORD("Make a password", "Open it, and the generator is ready.", Spot.Generator.icon, R.drawable.shortcut_password),
    ;

    private val action get() = "com.goreecloud.vault.$name"

    companion object {
        fun of(intent: Intent?) = entries.find { it.action == intent?.action }

        /** They say nothing about what is in a vault. Without one there are none. */
        fun offer(app: Context, on: Boolean) {
            val manager = app.getSystemService(ShortcutManager::class.java) ?: return
            manager.dynamicShortcuts = if (!on) emptyList() else entries.map {
                ShortcutInfo.Builder(app, it.name.lowercase())
                    .setShortLabel(it.title)
                    .setIcon(Icon.createWithResource(app, it.drawn))
                    .setIntent(Intent(app, MainActivity::class.java).setAction(it.action))
                    .setRank(it.ordinal)
                    .build()
            }
        }
    }
}

/** At the door: what comes after it. */
@Composable
internal fun Awaited(wish: Wish) = Awaited(wish.icon, wish.says)

@Composable
internal fun Awaited(icon: String, says: String) = Row(
    Modifier.fillMaxWidth().ruled(top = true).heightIn(min = 54.dp).padding(vertical = 10.dp),
    Arrangement.spacedBy(14.dp),
    Alignment.CenterVertically,
) {
    Icon(icon, LocalColors.current.wheel, 26.dp, 2f)
    Say(says, Modifier.weight(1f), 17)
}
