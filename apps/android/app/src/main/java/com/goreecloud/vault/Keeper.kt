// SPDX-License-Identifier: GPL-3.0-only
package com.goreecloud.vault

import android.app.Application
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ComponentName
import android.content.Context
import android.credentials.CredentialManager
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PersistableBundle
import android.os.SystemClock
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.provider.Settings
import android.util.Log
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream
import java.security.MessageDigest
import java.util.concurrent.Executors

private const val LOCK = 1
private const val CLEAR = 2
private const val LABEL = "GoreeCloud Vault"

/** No vault is near this size. A file that is bigger was picked by mistake. */
private const val BIGGEST_BACKUP = 64L * 1024 * 1024

class VaultApp : Application() {
    internal lateinit var keeper: Keeper

    override fun onCreate() {
        super.onCreate()
        keeper = Keeper(this)
    }
}

/**
 * Carries what a person does to Vault, and what Vault wants to be seen to the
 * screen. Vault works on a thread of its own, because checking a passphrase
 * takes about a second.
 */
internal class Keeper(private val app: Application) {
    private val worker = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())
    private val clipboard = app.getSystemService(ClipboardManager::class.java)
    private val jobs = app.getSystemService(JobScheduler::class.java)

    /** Android's own path leads through a link, and Vault opens no file behind one. */
    private val folder = File(app.filesDir.canonicalFile, "vault")
    private val seen = app.getSharedPreferences("tips", Context.MODE_PRIVATE)
    private var touched = 0L
    val finger = Finger(app, "finger", "Turn on opening with your fingerprint")
    private val fingerForCodes = Finger(app, "finger-codes", "Touch once more, so that your finger opens the codes too")
    val keys = Keys(app)

    /** The window, if there is one. It is told first what may be photographed. */
    var front: VaultWindow? = null

    var shown by mutableStateOf<Shown?>(null)
        private set
    var trouble by mutableStateOf<String?>(null)
        private set

    /** A passphrase is checked, or a file is written. */
    var busy by mutableStateOf(false)
        private set

    /** Nothing is drawn until Vault said how much time passed. */
    var covered by mutableStateOf(false)
        private set

    // Where somebody is on this small screen. Vault itself does not care.
    var spot by mutableStateOf<Spot>(Spot.Dashboard)
        private set
    var reading by mutableStateOf(false)
    var help by mutableStateOf<String?>(null)

    /** The way back from a page over a form, while there is one. */
    var over by mutableStateOf<(() -> Unit)?>(null)

    /** The passkey that is open while `help` says so. */
    var passkey by mutableStateOf<Int?>(null)
        private set

    /** Two logins that could be one. The first one stays. */
    var pair by mutableStateOf<Pair<Int, Int>?>(null)
        private set
    var query by mutableStateOf("")
        private set
    var filters by mutableStateOf(Filters())
    var sidebar by mutableStateOf(false)
    var profile by mutableStateOf(false)

    /** Which tip comes next. An earlier version had one, and `hold` means that it was read. */
    var tip by mutableStateOf(Tip.entries.getOrNull(seen.getInt("next", if (seen.getBoolean("hold", false)) Tip.entries.size else 0)))
        private set

    /** What is left of setting up. It says where somebody is, and nothing about the vault. */
    var guide by mutableStateOf(Step.entries.find { it.name == seen.getString("guide", null) })
        private set

    /** Somebody read the first page, and is on the way to the three bolts. */
    var begun by mutableStateOf(seen.getBoolean("begun", false))
        private set

    /** Android knows a fingerprint. */
    var fingerReady by mutableStateOf(false)
        private set

    /** Android asks Vault when a website wants a passkey. Null if this phone cannot do that. */
    var websites by mutableStateOf<Boolean?>(null)
        private set

    /** What was chosen at the icon. It waits until the vault is open. */
    var wish by mutableStateOf<Wish?>(null)
        private set

    /** The search came from the icon, so somebody wants to type. */
    var eager = false

    /** Where somebody is who adds a one-time code. */
    var coding by mutableStateOf<Coding?>(null)
        private set

    var managingCode by mutableStateOf(false)
        private set
    var editingCode by mutableStateOf(false)
        private set

    /** The codes have to be open before the passphrase changes. */
    var changing by mutableStateOf(false)
        private set

    /** A link from a browser, which can hold a key. It waits until the codes are open. */
    var link by mutableStateOf<String?>(null)
        private set

    /** Goes up with everything that Vault says, so that nothing is said twice. */
    var news by mutableStateOf(0)
        private set

    /** The export that was brought in, until somebody goes elsewhere. */
    var export by mutableStateOf<Export?>(null)
        private set

    // How far each place was read, for coming back to it. Android never stores this, and locking forgets it.
    private val columns = HashMap<Spot, ScrollState>()
    private val lists = HashMap<Spot, LazyListState>()

    fun column() = columns.getOrPut(spot) { ScrollState(0) }

    fun list() = lists.getOrPut(spot) { LazyListState() }

    private val clock = object : Runnable {
        override fun run() {
            ask("tick", quiet = true)
            main.postDelayed(this, 5_000)
        }
    }
    private val clear = Runnable { clearClipboard() }

    init {
        lookAtPhone()
        worker.execute {
            val starts = Settings.Global.getInt(app.contentResolver, Settings.Global.BOOT_COUNT, -1)
            val name = Settings.Global.getString(app.contentResolver, Settings.Global.DEVICE_NAME) ?: Build.MODEL
            val why = runCatching {
                Bridge.open(folder.path.toByteArray(), starts.toLong(), Marks(), keys, name.toByteArray())
            }.exceptionOrNull()
            main.post { if (why == null) ask("touch") else trouble = why.message ?: why.toString() }
        }
    }

    /**
     * Ask Vault to do something. A `slow` thing is not started twice. A `quiet`
     * one is only shown if Vault went somewhere else because of it.
     */
    fun ask(
        what: String,
        vararg parts: Pair<String, Any>,
        slow: Boolean = false,
        quiet: Boolean = false,
        then: (Shown) -> Unit = {},
    ) {
        if (slow && busy) return
        busy = busy || slow
        val message = JSONObject().put("ask", what)
        for ((name, value) in parts) message.put(name, value)
        worker.execute {
            val bytes = message.toString().toByteArray()
            // If this fails, the app ends and the vault is closed.
            val answer = Bridge.ask(bytes, SystemClock.elapsedRealtime() / 1_000)
            bytes.fill(0)
            val new = Shown.from(answer)
            answer.fill(0)
            main.post {
                if (slow) busy = false
                val closed = shown?.shared != null && new.shared == null
                when {
                    !quiet || closed || new.place != shown?.place -> accept(new)
                    // Only time went by. Nothing else on the screen has to move.
                    new.codes.rows != shown?.codes?.rows || new.codes.new != shown?.codes?.new ||
                        new.codes.managed != shown?.codes?.managed -> shown = shown?.copy(codes = new.codes)
                }
                then(new)
            }
        }
    }

    private fun accept(new: Shown) {
        front?.protect(new)
        if (!new.open || new.codes.lock != "open" || (shown?.codes?.managed != null && new.codes.managed == null)) {
            managingCode = false
            editingCode = false
        }
        if (shown?.open != true && new.open) main.postDelayed(clock, 5_000)
        if (!new.open) {
            main.removeCallbacks(clock)
            columns.clear()
            lists.clear()
            spot = Spot.Dashboard
            reading = false
            help = null
            passkey = null
            pair = null
            coding = null
            changing = false
            query = ""
            filters = Filters()
            sidebar = false
            profile = false
            export = null
            if (BuildConfig.DEBUG && shown?.open == true) Log.i("Vault", "Locked.")
        }
        new.copy?.let { copy(it, new.clearAfter) }
        val before = shown?.place
        if (before == "setting-up" && new.place == "locked" && !new.brought) nextStep(Step.HELLO)
        if (before == null || (before == "setting-up") != (new.place == "setting-up")) Wish.offer(app, new.place != "setting-up")
        // Vault forgot its part, so this one is good for nothing any more.
        if (new.finger == "off" && shown?.finger != "off") {
            finger.forget()
            fingerForCodes.forget()
        }
        news++
        shown = new.copy(copy = null, seal = null, sealCodes = null, website = Told())
        if (new.open) grant(new)
    }

    fun say(tone: String, note: String) {
        news++
        shown = shown?.copy(tone = tone, note = note)
    }

    // Moving around.

    /** Going somewhere covers every secret, and the hidden items too. */
    fun go(to: Spot, only: Filters = Filters()) {
        // Going back finds the place as it was. Going there anew starts at its top.
        if (to != spot && to != spot.up) {
            columns -= to
            lists -= to
        }
        spot = to
        reading = false
        help = null
        sidebar = false
        profile = false
        coding = null
        managingCode = false
        editingCode = false
        changing = false
        filters = only
        export = null
        if (query.isNotEmpty()) search("")
        ask("go", "page" to to.page)
    }

    /** Go there without covering what Vault just said. */
    fun arrive(at: Spot) {
        columns -= at
        spot = at
    }

    /** Back to the list, which shows what it showed before. */
    fun closeItem() {
        reading = false
        ask("hide-part", quiet = true)
        ask("show", "on" to false)
    }

    /** Leave a form without saving it. */
    fun leaveForm() = ask("go", "page" to spot.page)

    fun read(id: Int) = ask("pick", "id" to id) { reading = it.open }

    fun add(kind: String, then: () -> Unit = {}) {
        reading = false
        ask("new", "kind" to kind) { then() }
    }

    fun search(text: String) {
        query = text
        ask("search", "text" to text)
    }

    fun save(name: String, user: String, site: String, note: String, own: List<Own>) {
        val list = JSONArray(own.map { JSONObject(mapOf("name" to it.name, "text" to it.text, "covered" to it.covered)) })
        ask("save", "name" to name, "user" to user, "site" to site, "note" to note, "own" to list, then = ::saved)
    }

    fun saveItem(name: String, parts: List<Pair<String, String>>) {
        val list = JSONArray(parts.map { (label, text) -> JSONArray(listOf(label, text)) })
        ask("save-item", "name" to name, "parts" to list, then = ::saved)
    }

    /** What was stored is shown, with whatever Vault says about it. */
    private fun saved(now: Shown) {
        if (now.page == "edit" || !now.open) return
        query = ""
        if (spot == Spot.Adding || spot == Spot.Search || spot == Spot.Generator) spot = Spot.Dashboard
        reading = now.picked != null
    }

    fun remove() {
        val before = shown?.total ?: 0
        ask("remove") { if (it.total < before || it.note == "Removed.") reading = false }
    }

    // Passkeys.

    fun openPasskey(id: Int) {
        passkey = id
        help = "passkey"
        // What was said before is not about this one.
        say("plain", "")
    }

    /** It is somewhere else then, so go back to where it was. */
    fun movePasskey(id: Int, login: Int?) =
        ask("passkey-move", "id" to id, "login" to (login ?: JSONObject.NULL)) { if (it.tone == "good") help = null }

    fun lookAtBoth(keep: Int, other: Int) = ask("pick", "id" to keep) {
        ask("join", "id" to other) { now ->
            if (!now.open) return@ask
            pair = keep to other
            help = "join"
        }
    }

    /** The page said what will happen, and this was its last button. */
    fun makeOne(both: Pair<Int, Int>) = ask("join", "id" to both.second) {
        if (it.tone == "good" && it.joining == null) {
            help = null
            pair = null
            reading = it.picked?.id == both.first
        }
    }

    fun leaveBoth() {
        help = null
        pair = null
        ask("go", "page" to spot.page)
    }

    fun hide(on: Boolean) = ask("hide", "on" to on) { reading = false }

    fun make(what: String, vararg how: Pair<String, Any>) =
        ask("generate", "what" to JSONObject(mapOf("make" to what, *how)))

    // Setting up, and the tips.

    fun begin(on: Boolean) {
        begun = on
        seen.edit { putBoolean("begun", on) }
    }

    /** What this phone can do, and what this vault still needs. */
    fun steps() = buildList {
        if (finger.possible) add(Step.FINGER)
        if (websites != null) add(Step.WEBSITES)
        if ((shown?.total ?: 0) == 0) add(Step.FIRST)
    }

    fun guideTo(step: Step?) {
        guide = step
        seen.edit { putString("guide", step?.name) }
        say("plain", "")
    }

    fun nextStep(after: Step) = guideTo(steps().find { it > after } ?: Step.DONE)

    fun stepBefore(step: Step) = guideTo(if (step == Step.HELLO) null else steps().findLast { it < step } ?: Step.HELLO)

    fun setUpAgain() {
        go(Spot.Dashboard)
        guideTo(Step.HELLO)
    }

    /** Null brings all of them back. */
    fun seen(last: Tip?) {
        val next = last?.let { it.ordinal + 1 } ?: 0
        tip = Tip.entries.getOrNull(next)
        seen.edit { putInt("next", next) }
        if (last == null) say("good", "The tips are back.")
    }

    /** Somebody may have changed something in Android's settings. */
    fun lookAtPhone() {
        fingerReady = finger.ready
        if (Build.VERSION.SDK_INT < 34) return
        val manager = app.getSystemService(CredentialManager::class.java) ?: return
        websites = try {
            manager.isEnabledCredentialProviderService(ComponentName(app, Websites::class.java))
        } catch (why: RuntimeException) {
            // Android 14 stumbles over a password manager that it has not started. Then
            // what was known before still counts, and being started is an answer too.
            Log.w("Vault", "Android could not say who answers websites.", why)
            websites ?: false
        }
    }

    /** Android starts the part that answers websites only if somebody chose Vault for that. */
    fun wasChosen() {
        main.post { websites = true }
    }

    // What was chosen at the icon.

    fun want(what: Wish) {
        wish = what
        // The vault may have to lock first, because of the time that went by.
        if (shown != null) ask("tick")
    }

    private fun grant(now: Shown) {
        if (link != null && guide == null && now.step == 0 && now.page != "edit") takeLink(now)
        val what = wish ?: return
        wish = null
        // Nobody loses what they are writing, or the page that they are on, to this.
        if (guide != null || now.step > 0 || now.page == "edit") return
        when (what) {
            Wish.SEARCH -> { eager = true; go(Spot.Search) }
            Wish.LOGIN -> { go(Spot.Dashboard); add("password") }
            Wish.PASSWORD -> go(Spot.Generator)
        }
    }

    // Time.

    /** Somebody is there. */
    fun touch() {
        val now = SystemClock.elapsedRealtime()
        if (now - touched < 1_000) return
        touched = now
        ask("touch", quiet = true)
    }

    /** Android stops apps that nobody sees, so it has to wake Vault for this. */
    private fun later(job: Int, seconds: Int) {
        val time = seconds * 1_000L
        val info = JobInfo.Builder(job, ComponentName(app, Alarm::class.java))
        jobs.schedule(info.setMinimumLatency(time).setOverrideDeadline(time + 2_000).build())
    }

    fun left() {
        wish = null
        link = null
        val now = shown ?: return
        if (!now.open) return
        covered = true
        if (managingCode) {
            managingCode = false
            editingCode = false
            shown = shown?.copy(codes = now.codes.copy(managed = null))
            ask("code-leave")
        }
        ask("touch", quiet = true)
        later(LOCK, now.lockAfter * 60 + 1)
    }

    fun cameBack() {
        jobs.cancel(LOCK)
        // Meanwhile it can be time for the passphrase again.
        if (covered || shown?.finger == "ready") ask("tick") { covered = false }
    }

    // The finger.

    /** A vault that was made just now needs no passphrase for this. Vault decides whether that is so. */
    fun turnFingerOn(phrase: String?, done: () -> Unit = {}) = ask(
        if (phrase == null) "finger-first" else "finger-on",
        *if (phrase == null) emptyArray() else arrayOf<Pair<String, Any>>("secret" to phrase),
        slow = true,
    ) { answer ->
        val (secret, window) = (answer.seal ?: return@ask) to (front ?: return@ask)
        finger.seal(window, secret) { sealed ->
            secret.fill(0)
            if (sealed == null) {
                finger.forget()
                say("bad", "That did not work, so your fingerprint does not open Vault.")
                return@seal
            }
            ask("finger-sealed", "sealed" to numbers(sealed)) {
                // Vault may have locked itself meanwhile.
                if (it.finger == "off") {
                    finger.forget()
                } else {
                    help = null
                    done()
                }
            }
        }
    }

    fun turnFingerOff(changed: Boolean = false) = ask("finger-off", "changed" to changed)

    fun openWithFinger() = withFinger("Open your vault", "finger-open")

    fun revealWithFinger() = withFinger("Show your hidden items", "reveal-with-finger")

    private fun withFinger(why: String, what: String) {
        val (sealed, window) = (shown?.sealed ?: return) to (front ?: return)
        if (busy) return
        finger.open(window, why, sealed, gone = { turnFingerOff(changed = true) }) { secret ->
            if (secret == null) return@open
            ask(what, "secret" to numbers(secret), slow = true)
            secret.fill(0)
        }
    }

    // One-time codes. Vault asks for a finger or the passphrase once more before it shows one.

    /** With the passphrase. If a finger opens the vault, one can open the codes from then on. */
    fun openCodes(phrase: String) = ask("codes-open", "secret" to phrase, slow = true, then = ::codesOpened)

    fun makeCodes(phrase: String, paper: String) =
        ask("codes-make", "secret" to phrase, "paper" to paper, slow = true, then = ::codesOpened)

    private fun codesOpened(now: Shown) {
        if (now.codes.lock == "open") help = help.takeIf { it != "codes" }
        follow(now)
        val (secret, window) = (now.sealCodes ?: return goOn(now)) to (front ?: return goOn(now))
        fingerForCodes.seal(window, secret) { sealed ->
            secret.fill(0)
            // Without a touch everything works too. Vault asks for one again the next time.
            if (sealed == null) fingerForCodes.forget() else ask("codes-sealed", "sealed" to numbers(sealed)) { if (it.open) goOn(it) }
        }
    }

    /** What the codes had to be opened for. */
    private fun goOn(now: Shown) {
        if (changing && now.codes.lock == "open") {
            changing = false
            ask("new-passphrase")
        }
    }

    // Codes of another password manager get the same lock.

    fun moveCodes() = ask("codes-move-in", slow = true, then = ::follow)

    /** Vault decides what comes next: the lock, the end, or what went wrong. */
    fun follow(now: Shown) {
        val next = when (now.page) {
            "codes-in" -> Spot.CodesIn
            "codes-first" -> if (now.waiting?.things == null) Spot.CodesFirst else Spot.FileFirst
            "codes-moved" -> Spot.CodesMoved
            "found" -> Spot.Found
            "moved" -> Spot.Moved
            else -> return
        }
        if (!now.open || !spot.isStep || spot == next) return
        arrive(next)
        if (now.page == "codes-first" && now.codes.finger == "ready") openCodesWithFinger()
    }

    /** One step back. What was found stays, because nothing was decided yet. */
    fun back(from: Spot) {
        val up = from.up ?: Spot.Dashboard
        if (from != Spot.CodesFirst && from != Spot.FileFirst) return go(up)
        if (!busy) ask("code-leave", then = ::follow)
    }

    fun openCodesWithFinger() {
        val (sealed, window) = (shown?.codes?.sealed ?: return) to (front ?: return)
        if (busy) return
        val gone = { turnFingerOff(changed = true) }
        fingerForCodes.open(window, "Show your codes", sealed, gone = { gone() }) { secret ->
            if (secret == null) return@open
            ask("codes-with-finger", "secret" to numbers(secret), slow = true, then = ::codesOpened)
            secret.fill(0)
        }
    }

    /** From a login: a finger if there is one, and otherwise a page for the passphrase. */
    fun showCode() {
        val codes = shown?.codes ?: return
        if (codes.finger == "ready" && codes.copies.isEmpty()) openCodesWithFinger() else help = "codes"
    }

    fun changePassphrase() {
        if (shown?.codes?.lock != "shut") return ask("new-passphrase")
        go(Spot.Totp)
        changing = true
    }

    fun code(at: Coding?) {
        coding = at
        say("plain", "")
        if (at == Coding.ADD && shown?.codes?.lock == "shut" && shown?.codes?.finger == "ready") openCodesWithFinger()
    }

    /** What a camera or a picture showed. */
    fun readCode(text: String) = ask("code-read", "text" to text)

    fun typeCode(service: String, account: String, key: String, digits: Int, seconds: Int, function: String) = ask(
        "code-type", "service" to service, "account" to account, "key" to key, "digits" to digits, "seconds" to seconds, "function" to function,
    )

    fun leaveCode(to: Coding? = Coding.ADD) {
        coding = to
        ask("code-leave")
    }

    /** One step back on the way to a new code. */
    fun codeBefore() {
        val codes = shown?.codes ?: return
        when {
            codes.new?.kept == true -> leaveCode(null)
            codes.new != null || codes.wrong != null -> leaveCode()
            else -> code(if (coding == Coding.ADD) null else Coding.ADD)
        }
    }

    fun manageCode(id: Int) {
        if (covered || busy || shown?.codes?.lock != "open") return
        managingCode = true
        editingCode = false
        ask("code-manage", "id" to id) { answer ->
            when {
                // Nothing was chosen. Another question would clear the reason
                // before anybody could read it.
                answer.codes.managed == null -> managingCode = false
                !managingCode -> ask("code-leave")
            }
        }
    }

    fun editManagedCode(on: Boolean) {
        if (managingCode && !covered) editingCode = on
    }

    fun managedCodeBefore() {
        val selected = shown?.codes?.managed ?: return
        when {
            busy -> return
            selected.removing -> ask("code-cancel-remove", "handle" to selected.handle)
            editingCode -> editManagedCode(false)
            else -> {
                managingCode = false
                editingCode = false
                ask("code-leave")
            }
        }
    }

    /** The website shows some, right after the first code. */
    fun keepRecoveryCodes() {
        coding = null
        add("codes")
    }

    fun bringLink(text: String) {
        link = text
        if (shown != null) ask("tick")
    }

    private fun takeLink(now: Shown) {
        if (spot != Spot.Totp) go(Spot.Totp)
        coding = Coding.ADD
        if (now.codes.lock != "open") return
        val text = link ?: return
        link = null
        readCode(text)
    }

    fun readPicture(source: Uri) {
        if (busy) return
        busy = true
        worker.execute {
            val text = runCatching { codeIn(app.contentResolver, source) }
            main.post {
                busy = false
                val found = text.getOrNull()
                when {
                    text.isFailure -> say("bad", "That picture could not be opened.")
                    found.isNullOrEmpty() -> say("bad", "Vault found no square code in that picture, or more than one.")
                    else -> ask("code-read", "text" to found) {
                        if (it.codes.lock != "open") say("bad", "Vault locked itself before that, so nothing was read. Open it, and choose the picture once more.")
                    }
                }
            }
        }
    }

    // The clipboard.

    private fun copy(text: String, seconds: Int) {
        val clip = ClipData.newPlainText(LABEL, text)
        clip.description.extras = PersistableBundle().apply {
            putBoolean("android.content.extra.IS_SENSITIVE", true)
        }
        clipboard.setPrimaryClip(clip)
        main.removeCallbacks(clear)
        main.postDelayed(clear, seconds * 1_000L)
        later(CLEAR, seconds)
    }

    /**
     * While Vault is in the background, Android does not say what is there. Then
     * it is cleared in any case: a password must not stay.
     */
    fun clearClipboard() {
        main.removeCallbacks(clear)
        jobs.cancel(CLEAR)
        val there = clipboard.primaryClipDescription
        if (there == null || there.label == LABEL) clipboard.clearPrimaryClip()
    }

    // Files outside of Vault. They are sealed like the vault itself.

    fun backUpTo(target: Uri) = ask("back-up", slow = true) { done ->
        val made = done.open && done.tone == "good"
        val packed = File(app.cacheDir, "packed")
        if (made) ask("pack", "path" to packed.path) { store(packed, target, it.open && it.tone == "good", done) } else store(packed, target, false, done)
    }

    private fun store(packed: File, target: Uri, ready: Boolean, done: Shown) {
        val made = done.open && done.tone == "good"
        busy = true
        worker.execute {
            val there = ready && runCatching { copyTo(packed, target) }.getOrDefault(false)
            packed.delete()
            // An empty file with that name would look like a backup.
            if (!there) runCatching { DocumentsContract.deleteDocument(app.contentResolver, target) }
            main.post {
                busy = false
                when {
                    there -> say("good", "Backup made, there and on this phone.")
                    made -> say("bad", "The backup is only on this phone. It could not be stored where you wanted it.")
                    !done.open -> say("bad", "Vault locked itself before that, so no backup was made.")
                }
            }
        }
    }

    private fun copyTo(from: File, target: Uri): Boolean {
        val files = app.contentResolver
        files.openOutputStream(target, "wt").open().use { to -> from.inputStream().use { it.copyTo(to) } }
        return digest(from.inputStream()).contentEquals(digest(files.openInputStream(target).open()))
    }

    private fun <T> T?.open(): T = this ?: throw IOException("Nothing opened.")

    private fun digest(from: InputStream): ByteArray {
        val digest = MessageDigest.getInstance("SHA-256")
        from.use { copy(it, Long.MAX_VALUE) { part, length -> digest.update(part, 0, length) } }
        return digest.digest()
    }

    private fun copy(from: InputStream, most: Long, to: (ByteArray, Int) -> Unit) {
        val part = ByteArray(64 * 1024)
        var total = 0L
        while (true) {
            val length = from.read(part)
            if (length < 0) return
            total += length
            if (total > most) throw IOException("Too big.")
            to(part, length)
        }
    }

    // The export of another password manager. It is not sealed at all.

    fun lookInto(source: Uri) {
        if (busy) return
        busy = true
        worker.execute {
            val file = runCatching { app.contentResolver.openFileDescriptor(source, "r")?.detachFd() }.getOrNull()
            val new = file?.let { Shown.from(Bridge.lookInto(it, SystemClock.elapsedRealtime() / 1_000)) }
            val name = nameOf(source)
            main.post {
                busy = false
                if (new != null) accept(new)
                when {
                    new == null -> say("bad", "That file could not be read.")
                    !new.open -> say("bad", "Vault locked itself before that, so nothing was read. Open it, and choose the file once more.")
                    new.found != null -> {
                        export = Export(source, name)
                        arrive(Spot.Found)
                    }
                }
            }
        }
    }

    private fun nameOf(file: Uri) = runCatching {
        app.contentResolver.query(file, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
            if (it.moveToFirst()) it.getString(0) else null
        }
    }.getOrNull() ?: "The file"

    fun bringIn(folders: Boolean) = ask("bring-in", "folders" to folders, slow = true, then = ::follow)

    fun deleteExport() {
        val old = export ?: return
        if (busy) return
        busy = true
        worker.execute {
            val gone = runCatching { DocumentsContract.deleteDocument(app.contentResolver, old.file) }.getOrDefault(false)
            main.post {
                busy = false
                if (gone && export == old) export = old.copy(gone = true)
                if (gone) say("good", "Deleted. Look in the trash of your files app too.")
                else say("bad", "Android did not let Vault delete it. Delete it in the app that you chose it from.")
            }
        }
    }

    fun bring(source: Uri) {
        if (busy) return
        busy = true
        worker.execute {
            val copy = File(app.cacheDir, "brought.db")
            val done = runCatching {
                app.contentResolver.openInputStream(source).open().use { from ->
                    copy.outputStream().use { to: OutputStream ->
                        copy(from, BIGGEST_BACKUP) { part, length -> to.write(part, 0, length) }
                    }
                }
            }
            main.post {
                busy = false
                if (done.isSuccess) {
                    ask("bring", "path" to copy.path) { copy.delete() }
                } else {
                    copy.delete()
                    say("bad", "That file could not be read, or it is too big for a backup of Vault.")
                }
            }
        }
    }
}

/** `gone` once Android says that it deleted the file. */
internal data class Export(val file: Uri, val name: String, val gone: Boolean = false)

/** Android calls this when it is time to lock, or to clear the clipboard. */
class Alarm : JobService() {
    override fun onStartJob(job: JobParameters): Boolean {
        val keeper = (application as VaultApp).keeper
        if (job.jobId == CLEAR) {
            keeper.clearClipboard()
            return false
        }
        keeper.ask("tick", quiet = true) { jobFinished(job, false) }
        return true
    }

    override fun onStopJob(job: JobParameters) = true
}
