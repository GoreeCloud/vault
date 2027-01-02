// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

/** A kind of item as this app shows it. `word` is what `core/records` calls it. */
internal class Kind(val word: String, val one: String, val many: String, val icon: String)

/** In the order in which they are offered. */
internal val KINDS = listOf(
    Kind("password", "Login", "Logins", "M3.5 5H20.5V19H3.5ZM3.5 9.5H20.5M6.5 7.2V7.3M12 12V16.8M9.9 13.2L14.1 15.6M14.1 13.2L9.9 15.6"),
    Kind("card", "Card", "Cards", "M3 6H21V18H3ZM3 10.3H21M6.5 14.5H10"),
    Kind("bank", "Bank account", "Bank accounts", "M3.5 9.5L12 4.5L20.5 9.5ZM6 10V16.5M10 10V16.5M14 10V16.5M18 10V16.5M3.5 19.5H20.5"),
    Kind("person", "Personal details", "Personal details", "M12 11.6A3.8 3.8 0 1 0 12 4A3.8 3.8 0 0 0 12 11.6ZM4.5 20C5.2 16.5 8.2 14.7 12 14.7S18.8 16.5 19.5 20"),
    Kind("wifi", "Wi-Fi", "Wi-Fi", "M3.5 9.5A12 12 0 0 1 20.5 9.5M6.6 13A7.6 7.6 0 0 1 17.4 13M9.6 16.3A3.4 3.4 0 0 1 14.4 16.3M12 19.4V19.5"),
    Kind("note", "Secure note", "Secure notes", "M5 4H19V20H5ZM8.5 8.5H15.5M8.5 12H15.5M8.5 15.5H12.5"),
    Kind("document", "Document", "Documents", "M6 3.5H18V20.5H6ZM12 12.4A2.8 2.8 0 1 0 12 6.8A2.8 2.8 0 0 0 12 12.4ZM9 16.5H15"),
    Kind("insurance", "Insurance", "Insurance", "M3.5 12.5A8.5 8.5 0 0 1 20.5 12.5ZM12 12.5V18A2 2 0 0 1 8 18M12 4V2.6"),
    Kind("membership", "Membership", "Memberships", "M4 6V18M7.5 6V18M10.5 6V18M14.5 6V18M17 6V18M20 6V18"),
    Kind("medical", "Medical card", "Medical cards", "M9.5 4.5H14.5V9.5H19.5V14.5H14.5V19.5H9.5V14.5H4.5V9.5H9.5Z"),
    Kind("license", "Software license", "Software licenses", "M4 7L12 3L20 7V17L12 21L4 17ZM4 7L12 11L20 7M12 11V21"),
    Kind("ssh-key", "SSH key", "SSH keys", "M3.5 5H20.5V19H3.5ZM7 9.5L10 12L7 14.5M12.5 15H16.5"),
    Kind("token", "Token", "Tokens", "M8 15.5A3.5 3.5 0 1 0 8 8.5A3.5 3.5 0 0 0 8 15.5ZM11.5 12H20.5V15.5M16.5 12V14.5"),
    Kind("server", "Server", "Servers", "M4 5H20V10.5H4ZM4 13.5H20V19H4ZM7.5 7.7V7.8M7.5 16.2V16.3"),
    Kind("database", "Database", "Databases", "M4.5 6.5C4.5 4.8 7.9 3.8 12 3.8S19.5 4.8 19.5 6.5S16.1 9.2 12 9.2S4.5 8.2 4.5 6.5ZM4.5 6.5V17.5C4.5 19.2 7.9 20.2 12 20.2S19.5 19.2 19.5 17.5V6.5M4.5 12C4.5 13.7 7.9 14.7 12 14.7S19.5 13.7 19.5 12"),
    Kind("email", "Email account", "Email accounts", "M3.5 6H20.5V18H3.5ZM3.5 7L12 13.5L20.5 7"),
    Kind("vpn", "VPN", "VPNs", "M12 3.5L19 6V11.5C19 16 16.2 19.2 12 20.8C7.8 19.2 5 16 5 11.5V6ZM9.5 12L11.4 14L15 9.8"),
    Kind("certificate", "Certificate", "Certificates", "M12 14A5 5 0 1 0 12 4A5 5 0 0 0 12 14ZM9 13.2L7.5 20.5L12 18L16.5 20.5L15 13.2"),
    Kind("codes", "Recovery codes", "Recovery codes", "M5 7H7M5 12H7M5 17H7M10.5 7H19M10.5 12H19M10.5 17H19"),
    Kind("wallet", "Crypto wallet", "Crypto wallets", "M4 7.5H19.5V19H4ZM4 7.5L15.5 4V7.5M15.5 13.2V13.3"),
    Kind("other", "Something else", "Something else", "M5 5H19V19H5ZM12 9V15M9 12H15"),
)

internal fun kind(word: String) = KINDS.find { it.word == word }

/** A place in the app. `page` is what Vault calls it: it has only a few. */
internal sealed class Spot(val name: String, val icon: String = "", val page: String = "passwords") {
    data object Dashboard : Spot("Dashboard", "M4 17.5A8.7 8.7 0 1 1 20 17.5M12 13.5L15.8 9.2M12 13.6V13.5")
    data object Logins : Spot("Logins", KINDS[0].icon)
    data object Send : Spot("Send", "M20.5 3.5L3.5 10L10.5 13.5L14 20.5ZM10.5 13.5L20.5 3.5")
    data object Generator : Spot(
        "Generator",
        "M7.5 4H16.5A3.5 3.5 0 0 1 20 7.5V16.5A3.5 3.5 0 0 1 16.5 20H7.5A3.5 3.5 0 0 1 4 16.5V7.5A3.5 3.5 0 0 1 7.5 4Z " +
            "M8.6 8.5V8.6M15.4 8.5V8.6M12 12V12.1M8.6 15.4V15.5M15.4 15.4V15.5",
    )
    data object Totp : Spot("TOTP", "M12 21A8.5 8.5 0 1 0 12 4A8.5 8.5 0 0 0 12 21ZM12 8V12.5L15 14.5M9.5 2.5H14.5")
    data object Favorites : Spot("Favorites", STARRED)
    data object Types : Spot("Types", "M4 4H10.5V10.5H4ZM13.5 4H20V10.5H13.5ZM4 13.5H10.5V20H4ZM13.5 13.5H20V20H13.5Z")
    data object Folders : Spot("Folders", FOLDER)
    data object Collections : Spot(
        "Collections",
        "M9 11A3 3 0 1 0 9 5A3 3 0 0 0 9 11ZM3 18.5C3.4 15.6 5.8 14 9 14S14.6 15.6 15 18.5M16 11A2.6 2.6 0 1 0 15.2 5.9M17.2 14C19.4 14.5 20.8 16 21 18.5",
    )
    data object Hidden : Spot(
        "Hidden Items",
        "M4 4L20 20M9.8 5.4A9.5 9.5 0 0 1 21 12A12 12 0 0 1 18.4 15.2M14.5 17.7A9.6 9.6 0 0 1 3 12A12 12 0 0 1 6.6 7.9M10 10A3 3 0 0 0 14 14",
    )
    data object Settings : Spot("Settings", SLIDERS, "settings")
    data object Backups : Spot("Backups", BOX, "backups")
    data object Search : Spot("Search")
    data object Adding : Spot("Add something")
    data object Icons : Spot("Website icons", page = "settings")
    data object Assistant : Spot("AI", page = "settings")
    data object Labs : Spot("GoreeCloud Labs", page = "settings")
    data object MoveIn : Spot("Move in", page = "settings")
    data object Found : Spot("What was found", page = "settings")
    data object Moved : Spot("Done", page = "settings")
    data object CodesIn : Spot("Codes", page = "codes-in")

    /** The lock of the codes has to be open first, for codes that are here or for those of a file. */
    data object CodesFirst : Spot("Codes")
    data object FileFirst : Spot("What was found")
    data object CodesMoved : Spot("Done")
    data class OfKind(val word: String) : Spot(kind(word)?.many ?: "Items")
    data class InFolder(val id: Int) : Spot("Folder")

    /** Where the arrow at the top and the back gesture lead. */
    val up: Spot?
        get() = when (this) {
            Dashboard -> null
            is OfKind -> Types
            is InFolder -> Folders
            Icons, Assistant, Labs, MoveIn -> Settings
            Found -> MoveIn
            CodesFirst -> CodesIn
            FileFirst -> Found
            else -> Dashboard
        }
}

/** One thing after the other, without the buttons that lead elsewhere. */
internal val Spot.isStep
    get() = this in setOf(Spot.MoveIn, Spot.Found, Spot.Moved, Spot.CodesIn, Spot.CodesFirst, Spot.FileFirst, Spot.CodesMoved)

/** The four buttons, and the sidebar. */
internal val BUTTONS get() = listOf(Spot.Dashboard, Spot.Logins, Spot.Send, Spot.Generator)
internal val PLACES
    get() = listOf(Spot.Totp, Spot.Favorites, Spot.Types, Spot.Folders, Spot.Collections, Spot.Hidden, Spot.Settings)

/** What a search is narrowed down to. Nothing means everything. */
internal data class Filters(
    val kind: String? = null,
    val folder: Int? = null,
    val only: Set<String> = emptySet(),
    val since: String? = null,
) {
    fun fits(row: Row, now: Long): Boolean {
        val days = (now - row.changedAt) / 86_400
        return (kind == null || row.kind == kind) &&
            (folder == null || folder in row.folders) &&
            ("favorite" !in only || row.favorite) &&
            ("twice" !in only || row.twice) &&
            ("weak" !in only || row.weak) &&
            ("soon" !in only || row.soon) &&
            when (since) {
                "week" -> days < 7
                "month" -> days < 31
                "year" -> days >= 365
                else -> true
            }
    }
}

internal const val DONE = "M5 12.5L10 17.5L19.5 7"
internal const val STARRED = "M12 3.6L14.5 9L20.4 9.7L16 13.7L17.2 19.5L12 16.6L6.8 19.5L8 13.7L3.6 9.7L9.5 9Z"
internal const val FOLDER = "M3.5 18.5V5.5H9.5L11.5 8H20.5V18.5Z"
internal const val SLIDERS = "M4 7H11M17 7H20M4 17H7M13 17H20M14 4.5V9.5M10 14.5V19.5"
internal const val BOX = "M4 8H20V19H4ZM7 8V5H17V8M12 11.5V16M9.8 14L12 16.2L14.2 14"
internal const val COPY = "M8.5 8.5H19.5V19.5H8.5ZM4.5 15.5V4.5H15.5"
internal const val LENS = "M10.5 17A6.5 6.5 0 1 0 10.5 4A6.5 6.5 0 0 0 10.5 17ZM15.3 15.3L20 20"
internal const val PLUS = "M12 4.5V19.5M4.5 12H19.5"
internal const val LEFT = "M15 5L8 12L15 19"
internal const val RIGHT = "M9 5L16 12L9 19"
internal const val MENU = "M4 7H20M4 12H20M4 17H14"
internal const val CLOCK = "M12 20.5A8.5 8.5 0 1 0 12 3.5A8.5 8.5 0 0 0 12 20.5ZM12 7.5V12.5L15 14.5"
