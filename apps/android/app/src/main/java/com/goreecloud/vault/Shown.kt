// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import org.json.JSONArray
import org.json.JSONObject

/** Something on a list. `user` is the user name, or what else tells it from others. */
internal data class Row(
    val id: Int,
    val name: String,
    val user: String,
    val changed: String,
    val changedAt: Long,
    val kind: String,
    val favorite: Boolean,
    val folders: List<Int>,
    val weak: Boolean,
    val twice: Boolean,
    val soon: Boolean,
    val passkeys: Int,
    val code: Boolean,
)

/** A one-time code. `until` is when `next` counts, in seconds since 1970. */
internal data class OneTime(
    val id: Int,
    val service: String,
    val account: String,
    val now: String,
    val next: String,
    val until: Long,
    val seconds: Int,
    val login: Int?,
)

/** A login that a new code could be for. */
internal data class LoginFor(val id: Int, val name: String, val user: String, val fits: Boolean)

internal data class NewCode(val code: OneTime, val logins: List<LoginFor>, val kept: Boolean)
internal data class ManagedCode(val handle: String, val code: OneTime, val logins: List<LoginFor>, val removing: Boolean, val linked: Boolean)

/** Something that is no one-time code. */
internal data class Wrong(val what: String, val title: String, val text: String)

/** The one-time codes, behind a lock of their own. */
internal data class Codes(
    val lock: String,
    val finger: String,
    val sealed: ByteArray?,
    val rows: List<OneTime>,
    val unreadable: Int,
    val new: NewCode?,
    val managed: ManagedCode?,
    val wrong: Wrong?,
    val copies: List<Line>,
    val pickedCopy: Int,
)

/** What Vault shows about a passkey. Its key is never here. */
internal data class Passkey(
    val id: Int,
    val name: String,
    val device: String,
    val keeper: String,
    val kept: String,
    val state: String,
    val website: String,
    val account: String,
    val made: String,
    val used: String,
    val ready: Boolean,
    val aside: Boolean,
    /** Its number at the website, by which this phone finds its key. */
    val number: String,
)

/** What becomes of two logins, while a person decides. */
internal data class Joining(val other: Int, val lines: List<Line>)

/** What a person decides about before a passkey is saved. */
internal data class Saving(
    val id: ByteArray,
    val address: String,
    val account: String,
    val login: Folder?,
    val fits: Boolean,
    val passkeys: List<Passkey>,
    val nameThere: String,
    val nameAlone: String,
)

/** What a person can sign in with. */
internal data class Offer(val ready: List<Passkey>, val securityKeys: List<Passkey>, val away: List<Passkey>)

/** What Vault says to a website. At most one of these is there. */
internal data class Told(
    val accounts: List<Pair<ByteArray, String>>? = null,
    val saving: Saving? = null,
    val offer: Offer? = null,
    val answer: String? = null,
    val refused: String? = null,
)

internal data class Folder(val id: Int, val name: String)

/** Something that a person should look at. */
internal data class Look(val what: String, val title: String, val text: String)

/** A field of an item that is no password. Without a text it is a secret. */
internal data class Part(val label: String, val name: String, val text: String?, val ending: String?)

/** A field that a person added to a login and named, with what is in it. */
internal data class Own(val name: String, val text: String, val covered: Boolean)

/** A field of a form. */
internal data class Blank(
    val label: String,
    val name: String,
    val text: String,
    val form: String,
    val choices: List<String>,
    val secret: Boolean,
)

/** What the generator made. */
internal data class Made(val text: String, val tone: String, val note: String)

/** What is in the export of another password manager. */
internal data class Found(
    val from: String,
    val all: Int,
    val new: Int,
    val codes: Int,
    val kinds: List<Pair<String, Int>>,
    val notes: List<Line>,
    val folders: List<String>,
)

/** One-time codes that lie covered beside their logins, and what happens with each. */
internal data class CodesIn(val moving: List<Line>, val different: List<Line>, val doubles: Int)

/** What goes on once the codes are open. Without `things` it is about codes that are here already. */
internal data class Waiting(val codes: Int, val things: Int?)

/** A Wi-Fi for somebody else's camera. Each row of the code is a text of 0 and 1. */
internal data class Shared(val network: String, val password: String?, val code: List<String>, val message: String)

internal data class Entry(
    val id: Int,
    val name: String,
    val user: String,
    val site: String,
    val note: String,
    val changed: String,
    val readable: Boolean,
    val kind: String,
    val kindName: String,
    val parts: List<Part>,
    /** The fields that a person added to a login. */
    val own: List<Part>,
    val hidden: Boolean,
    val hasPassword: Boolean,
    val passkeys: List<Passkey>,
    val with: List<Folder>,
)

internal data class Line(val title: String, val text: String)

/** Bytes in a message. Here and in Rust they are a list of numbers. */
internal fun numbers(bytes: ByteArray) = JSONArray(bytes.map { it.toInt() and 0xff })

/** Everything that Vault wants to be seen. `bridge/src/message.rs` writes it. */
internal data class Shown(
    val place: String,
    val page: String,
    val tone: String,
    val note: String,
    val step: Int,
    val replacing: Boolean,
    val brought: Boolean,
    val groups: List<String>,
    val rows: List<Row>,
    val total: Int,
    val picked: Entry?,
    val password: String?,
    val fresh: String?,
    val form: Int,
    val editing: Boolean,
    val backups: List<Line>,
    val copies: List<Line>,
    val pickedCopy: Int,
    val lockAfter: Int,
    val clearAfter: Int,
    val dark: Boolean,
    val screenshots: String,
    val secretScreenshots: String,
    val hiddenInRecents: Boolean,
    val labsDot: Boolean,
    val private: Boolean,
    val copy: String?,
    val finger: String,
    val sealed: ByteArray?,
    val seal: ByteArray?,
    val sealCodes: ByteArray?,
    val codes: Codes,
    val folders: List<Folder>,
    val looks: List<Look>,
    val hidden: List<Row>?,
    val part: Line?,
    val made: Made?,
    val formName: String?,
    val blanks: List<Blank>,
    val own: List<Own>,
    val found: Found?,
    val moved: Int?,
    val movedCodes: Int,
    val codesIn: CodesIn?,
    val waiting: Waiting?,
    val shared: Shared?,
    val loose: List<Passkey>,
    val same: List<List<Int>>,
    val joining: Joining?,
    val worksHere: Int,
    val worksEverywhere: Int,
    val justMade: Boolean,
    val website: Told,
) {
    val open get() = place == "open"

    companion object {
        private fun <T> JSONArray.each(read: JSONArray.(Int) -> T) = List(length()) { read(it) }

        private fun JSONObject.text(name: String) = if (isNull(name)) null else getString(name)

        private fun JSONObject.bytes(name: String) =
            optJSONArray(name)?.run { ByteArray(length()) { getInt(it).toByte() } }

        private fun JSONObject.lines(name: String) = getJSONArray(name).each {
            getJSONObject(it).run { Line(getString("title"), getString("text")) }
        }

        private fun JSONObject.rows(name: String) = getJSONArray(name).each {
            getJSONObject(it).run {
                Row(
                    getInt("id"), getString("name"), getString("user"), getString("changed"), getLong("changedAt"), getString("kind"),
                    getBoolean("favorite"), getJSONArray("folders").each { at -> getInt(at) },
                    getBoolean("weak"), getBoolean("twice"), getBoolean("soon"), getInt("passkeys"), getBoolean("code"),
                )
            }
        }

        private fun JSONObject.passkeys(name: String) = getJSONArray(name).each {
            getJSONObject(it).run {
                Passkey(
                    getInt("id"), getString("name"), getString("device"), getString("keeper"), getString("kept"),
                    getString("state"), getString("website"), getString("account"), getString("made"), getString("used"),
                    getBoolean("ready"), getBoolean("aside"), getString("number"),
                )
            }
        }

        private fun JSONObject.parts(name: String) = getJSONArray(name).each {
            getJSONObject(it).run { Part(getString("label"), getString("name"), text("text"), text("ending")) }
        }

        private fun JSONObject.named(name: String) = getJSONArray(name).each {
            getJSONObject(it).run { Folder(getInt("id"), getString("name")) }
        }

        private fun JSONObject.told() = Told(
            optJSONArray("accounts")?.each { getJSONObject(it).run { bytes("user")!! to getString("name") } },
            optJSONObject("saving")?.run {
                Saving(
                    bytes("id")!!, getString("address"), getString("account"),
                    optJSONObject("login")?.run { Folder(getInt("id"), getString("name")) }, getBoolean("fits"),
                    passkeys("passkeys"), getString("nameThere"), getString("nameAlone"),
                )
            },
            optJSONObject("offer")?.run { Offer(passkeys("ready"), passkeys("securityKeys"), passkeys("away")) },
            text("answer"), text("refused"),
        )

        private fun JSONObject.oneTime() = OneTime(
            getInt("id"), getString("service"), getString("account"), getString("now"), getString("next"),
            getLong("until"), getInt("seconds"), if (isNull("login")) null else getInt("login"),
        )

        private fun JSONObject.codes() = Codes(
            getString("lock"), getString("finger"), bytes("sealed"), getJSONArray("rows").each { getJSONObject(it).oneTime() }, getInt("unreadable"),
            optJSONObject("new")?.run {
                NewCode(
                    getJSONObject("code").oneTime(),
                    getJSONArray("logins").each {
                        getJSONObject(it).run { LoginFor(getInt("id"), getString("name"), getString("user"), getBoolean("fits")) }
                    },
                    getBoolean("kept"),
                )
            },
            optJSONObject("managed")?.run {
                ManagedCode(
                    getString("handle"), getJSONObject("code").oneTime(),
                    getJSONArray("logins").each {
                        getJSONObject(it).run { LoginFor(getInt("id"), getString("name"), getString("user"), getBoolean("fits")) }
                    },
                    getBoolean("removing"), getBoolean("linked"),
                )
            },
            optJSONObject("wrong")?.run { Wrong(getString("what"), getString("title"), getString("text")) },
            lines("copies"), getInt("pickedCopy"),
        )

        fun from(answer: ByteArray) = JSONObject(String(answer)).run {
            Shown(
                place = getString("place"),
                page = getString("page"),
                tone = getString("tone"),
                note = getString("note"),
                step = getInt("step"),
                replacing = getBoolean("replacing"),
                brought = getBoolean("brought"),
                groups = getJSONArray("groups").each { getString(it) },
                rows = rows("rows"),
                total = getInt("total"),
                picked = optJSONObject("picked")?.run {
                    Entry(
                        getInt("id"), getString("name"), getString("user"), getString("site"),
                        getString("note"), getString("changed"), getBoolean("readable"),
                        getString("kind"), getString("kindName"),
                        parts("parts"), parts("own"),
                        getBoolean("hidden"), getBoolean("hasPassword"), passkeys("passkeys"), named("with"),
                    )
                },
                password = text("password"),
                fresh = text("fresh"),
                form = getInt("form"),
                editing = getBoolean("editing"),
                backups = lines("backups"),
                copies = lines("copies"),
                pickedCopy = getInt("pickedCopy"),
                lockAfter = getInt("lockAfter"),
                clearAfter = getInt("clearAfter"),
                dark = getBoolean("dark"),
                screenshots = getString("screenshots"),
                secretScreenshots = getString("secretScreenshots"),
                hiddenInRecents = getBoolean("hiddenInRecents"),
                labsDot = getBoolean("labsDot"),
                private = getBoolean("private"),
                copy = optJSONObject("copy")?.getString("text"),
                finger = getString("finger"),
                sealed = bytes("sealed"),
                seal = bytes("seal"),
                sealCodes = bytes("sealCodes"),
                codes = getJSONObject("codes").codes(),
                folders = named("folders"),
                looks = getJSONArray("looks").each {
                    getJSONObject(it).run { Look(getString("what"), getString("title"), getString("text")) }
                },
                hidden = if (isNull("hidden")) null else rows("hidden"),
                part = optJSONObject("part")?.run { Line(getString("title"), getString("text")) },
                made = optJSONObject("made")?.run { Made(getString("text"), getString("tone"), getString("note")) },
                formName = text("formName"),
                blanks = getJSONArray("blanks").each {
                    getJSONObject(it).run {
                        Blank(
                            getString("label"), getString("name"), getString("text"), getString("form"),
                            getJSONArray("choices").each { at -> getString(at) }, getBoolean("secret"),
                        )
                    }
                },
                own = getJSONArray("own").each {
                    getJSONObject(it).run { Own(getString("name"), getString("text"), getBoolean("covered")) }
                },
                found = optJSONObject("found")?.run {
                    Found(
                        getString("from"), getInt("all"), getInt("new"), getInt("codes"),
                        getJSONArray("kinds").each { getJSONObject(it).run { getString("word") to getInt("count") } },
                        lines("notes"), getJSONArray("folders").each { getString(it) },
                    )
                },
                moved = if (isNull("moved")) null else getInt("moved"),
                movedCodes = getInt("movedCodes"),
                codesIn = optJSONObject("codesIn")?.run { CodesIn(lines("moving"), lines("different"), getInt("doubles")) },
                waiting = optJSONObject("waiting")?.run { Waiting(getInt("codes"), if (isNull("things")) null else getInt("things")) },
                shared = optJSONObject("shared")?.run {
                    Shared(getString("network"), text("password"), getJSONArray("code").each { getString(it) }, getString("message"))
                },
                loose = passkeys("loose"),
                same = getJSONArray("same").each { getJSONArray(it).each { at -> getInt(at) } },
                joining = optJSONObject("joining")?.run { Joining(getInt("other"), lines("lines")) },
                worksHere = getInt("worksHere"),
                worksEverywhere = getInt("worksEverywhere"),
                justMade = getBoolean("justMade"),
                website = optJSONObject("website")?.told() ?: Told(),
            )
        }
    }
}
