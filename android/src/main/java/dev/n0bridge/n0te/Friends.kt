package dev.n0bridge.n0te

import android.content.Context
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import uniffi.n0te_ffi.FriendMessage
import uniffi.n0te_ffi.FriendPart
import uniffi.n0te_ffi.FriendsNews
import uniffi.n0te_ffi.FriendsOverview
import uniffi.n0te_ffi.SyncEngine
import java.util.concurrent.Executors

/**
 * Friends on this device as the screens see them: the engine's overview (asked again when it says
 * something changed), who is writing, the messages of open conversations, notes on pages. Every
 * call to the engine goes off the UI thread; what it refuses is a German sentence, shown as it is.
 */
object Friends {
    /** Everything but the messages; null until asked for the first time. */
    var over by mutableStateOf<FriendsOverview?>(null)
        private set
    val ready get() = over?.ready == true
    /** Whether this n0te has friends at all (the core's switch for releases without them). Off: no entry, no link, nothing in the background; what lies on the disk stays. */
    val shipped: Boolean by lazy { uniffi.n0te_ffi.friendsEnabled() }
    /** There is a friend or a group: the entries in the notebook show. */
    val any get() = FriendsLogic.any(over, shipped)
    val unread get() = if (ready) over?.unread?.toInt() ?: 0 else 0

    /** "Freunde im Notizbuch zeigen": the button beside the page number. */
    var chipOn: Boolean
        get() = Settings.str("friends_chip", "1") != "0"
        set(v) = Settings.set("friends_chip", if (v) "1" else "0")

    /** Counted up when notes or questions on pages may have changed. */
    var pageTick by mutableIntStateOf(0)
        private set
    /** Who writes where right now, by conversation. */
    val typists = mutableStateMapOf<String, List<FriendsLogic.Typist>>()
    /** Conversations on the screen: no notification for them. */
    private val shown = HashMap<String, Int>()
    /** What was brought unasked and has been looked at. */
    var looked by mutableStateOf<Set<String>>(emptySet())
        private set
    /** What was turned down here ("Nein"): only this device knows. */
    var refused by mutableStateOf<Set<String>>(emptySet())
        private set
    /** "So lassen" on another device's friends: until n0te starts anew. */
    var twinLeft by mutableStateOf(false)

    private val io = Executors.newSingleThreadExecutor { r -> Thread(r, "n0te-friends").apply { priority = Thread.NORM_PRIORITY - 1 } }
    private lateinit var app: Context

    /** The core's words for list rows and notifications. */
    val words = object : FriendsLogic.Words {
        override fun line(m: FriendMessage) = uniffi.n0te_ffi.friendsLine(m)
        override fun sent(m: FriendMessage, name: String) = m.sent?.let { uniffi.n0te_ffi.friendsSentWords(it, name).title }.orEmpty()
        override fun doubt(id: String, name: String, founder: String) = uniffi.n0te_ffi.friendsDoubtWords(id, name, founder).let { it.title to it.text }
        override fun paused(name: String, by: String) = uniffi.n0te_ffi.friendsPausedWords(name, by).let { it.title to it.text }
        override fun wentWith(name: String, others: List<String>) = uniffi.n0te_ffi.friendsWentWithWords(name, others).let { it.title to it.text }
    }

    /** Once at start (nothing is asked, connected or shown by it). */
    fun init(ctx: Context) {
        app = ctx.applicationContext
        looked = Settings.str("friends_looked", "").split(' ').filterTo(LinkedHashSet()) { it.isNotEmpty() }
        refused = Settings.str("friends_refused", "").split(' ').filterTo(LinkedHashSet()) { it.isNotEmpty() }
    }

    /**
     * Runs [work] on the friends thread, [done] with its result on the main thread. Without
     * [done] (or when it returns false) a refusal is shown as a toast.
     */
    fun <T> call(work: (SyncEngine) -> T, failed: ((String) -> Unit)? = null, done: (T) -> Unit = {}) {
        val e = SyncHub.engine
        val say = failed ?: { t: String -> toast(t) }
        if (e == null) return say(SyncHub.startError ?: "n0te startet noch, gleich noch einmal")
        io.execute {
            val r = runCatching { work(e) }
            N0te.main.post {
                r.onSuccess(done).onFailure { Log.w(N0te.TAG, "friends: ${it.message}"); say(messageOf(it)) }
            }
        }
    }

    /** The engine's own sentence. */
    fun messageOf(e: Throwable): String = (e as? uniffi.n0te_ffi.N0teException.Failed)?.msg ?: e.message?.ifBlank { null } ?: "Das ging nicht"

    fun toast(text: String) = android.widget.Toast.makeText(app, text, if (text.length > 40) android.widget.Toast.LENGTH_LONG else android.widget.Toast.LENGTH_SHORT).show()

    // --- the overview -------------------------------------------------------------------------

    private var asking = false
    private var again = false
    private var lastAsk = 0L

    /** Asks the overview again: at most four times a second, never two at once. */
    fun refresh() {
        if (SyncHub.engine == null || !shipped) return
        if (asking) { again = true; return }
        asking = true
        val wait = (lastAsk + 250 - System.nanoTime() / 1_000_000).coerceIn(0, 250)
        N0te.main.postDelayed({
            lastAsk = System.nanoTime() / 1_000_000
            call({ it.friends() }, failed = { asked() }) { o ->
                val first = over == null
                if (over != o) over = o
                asked()
                if (first || o.ready) FriendsNotify.permission()
            }
        }, wait)
    }
    private fun asked() { asking = false; if (again) { again = false; refresh() } }

    /** The engine runs: how things are here. */
    fun started() = refresh()

    // --- news ---------------------------------------------------------------------------------

    /** From the engine (main thread, [SyncHub.onEvent]). */
    fun onNews(n: FriendsNews) {
        if (!shipped) return
        when (n) {
            is FriendsNews.Changed -> { refresh(); pageTick++ }
            is FriendsNews.Chat -> { refresh(); pageTick++; talks[n.chat]?.reload() }
            is FriendsNews.Message -> { typists[n.chat] = typists[n.chat].orEmpty().filter { it.person != n.person }; refresh(); pageTick++; talks[n.chat]?.reload() }
            is FriendsNews.Typing -> typing(n)
            is FriendsNews.File -> talks.values.forEach { it.file(n) }
            else -> refresh()
        }
        val notice = FriendsLogic.notice(n, if (SyncHub.inFront != null) shown.keys else emptySet(), words) ?: return
        val front = SyncHub.inFront ?: return FriendsNotify.show(app, notice)
        val book = front as? NotebookActivity
        // In front of others nobody reads along: it stays unread.
        if (book?.presenting == true) return
        // Over a notebook: a small card with an answer; else a toast.
        if (n is FriendsNews.Message && book?.quickFits == true && (!quickOpen || quick?.chat == n.chat)) { quick = FriendsQuick(n.chat, n.id, notice.title, notice.text); return }
        toast(FriendsLogic.toast(notice).take(140))
    }

    private const val TYPING_MS = 6_000L

    private fun typing(n: FriendsNews.Typing) {
        val now = System.nanoTime() / 1_000_000
        typists[n.chat] = typists[n.chat].orEmpty().filter { it.person != n.person && it.until > now } + FriendsLogic.Typist(n.person, n.name, n.label, now + TYPING_MS)
        N0te.main.postDelayed({
            val t = System.nanoTime() / 1_000_000
            typists[n.chat]?.let { l -> l.filter { it.until > t }.let { if (it.size != l.size) typists[n.chat] = it } }
        }, TYPING_MS + 50)
    }

    /** The message shown small over a notebook, and whether it is unfolded for an answer. */
    var quick by mutableStateOf<FriendsQuick?>(null)
        private set
    var quickOpen by mutableStateOf(false)
    fun quickAway() { quick = null; quickOpen = false }

    // --- conversations ------------------------------------------------------------------------

    private val talks = HashMap<String, Talk>()

    /** The conversation [chat], shared by every screen that shows it. */
    fun talk(chat: String): Talk = talks.getOrPut(chat) { Talk(chat) }

    fun show(chat: String) {
        val new = if (shown[chat] == null) over?.chats?.firstOrNull { it.chat == chat }?.unread?.toInt() ?: 0 else -1
        shown[chat] = (shown[chat] ?: 0) + 1
        FriendsNotify.clear(app, "m:$chat")
        talk(chat).apply { if (new >= 0) opened(new); reload(); read() }
    }
    fun hide(chat: String) {
        val n = (shown[chat] ?: 1) - 1
        if (n > 0) shown[chat] = n else { shown.remove(chat); talks[chat]?.let { if (it.draft.isBlank() && it.attached.isEmpty()) talks.remove(chat) } }
    }
    fun isShown(chat: String) = chat in shown

    /** The messages of one conversation as loaded so far. */
    class Talk(val chat: String) {
        var list by mutableStateOf<List<FriendMessage>>(emptyList())
            private set
        /** Loaded at least once; [end]: nothing older is left. */
        var loaded by mutableStateOf(false)
            private set
        var end by mutableStateOf(false)
            private set
        /** The first message that was unread when the conversation was opened ("Neu" stands above it). */
        var newFrom by mutableStateOf("")
            private set
        private var unread = 0
        fun opened(unread: Int) { this.unread = unread; newFrom = "" }
        private var loading = false
        private var more = false
        /** The draft: not sent yet, it is still there when the conversation is opened again. */
        var draft by mutableStateOf("")
        var attached by mutableStateOf<List<FriendPart>>(emptyList())
        var reply by mutableStateOf<FriendMessage?>(null)
        var editing by mutableStateOf<FriendMessage?>(null)

        fun reload() {
            if (loading) { more = true; return }
            loading = true
            call({ it.friendsMessages(chat, "", PAGE.toUInt()) }, failed = { loading = false }) { page ->
                loading = false
                list = FriendsLogic.merge(list, page, older = false)
                if (page.size < PAGE) end = true
                loaded = true
                if (unread > 0) { newFrom = FriendsLogic.firstNew(list, unread); unread = 0 }
                if (more) { more = false; reload() } else if (chat in shown && SyncHub.inFront != null) read()
            }
        }

        fun older() {
            val first = list.firstOrNull() ?: return
            if (loading || end) return
            loading = true
            call({ it.friendsMessages(chat, first.cursor, PAGE.toUInt()) }, failed = { loading = false }) { page ->
                loading = false
                list = FriendsLogic.merge(list, page, older = true)
                if (page.size < PAGE) end = true
                if (more) { more = false; reload() }
            }
        }

        fun read() = call({ it.friendsRead(chat) }, failed = {})

        /** How far a file is: shown at once, the message itself follows with the next reload. */
        fun file(n: FriendsNews.File) {
            if (list.none { m -> m.parts.any { it is FriendPart.File && it.file.hash == n.hash } }) return
            list = list.map { m ->
                if (m.parts.none { it is FriendPart.File && it.file.hash == n.hash }) m
                else m.copy(parts = m.parts.map { p ->
                    if (p is FriendPart.File && p.file.hash == n.hash) p.copy(file = p.file.copy(state = n.state, done = n.done, path = n.path.ifEmpty { p.file.path })) else p
                })
            }
        }
        private companion object { const val PAGE = 40 }
    }

    /** A message they may not send unasked, shown now. */
    fun look(id: String) {
        looked = looked + id
        Settings.set("friends_looked", looked.toList().takeLast(300).joinToString(" "))
    }

    fun refuse(id: String) {
        refused = refused + id
        Settings.set("friends_refused", refused.toList().takeLast(300).joinToString(" "))
    }

    /** What was done with a group's timer or tasks. */
    fun studyDo(chat: String, d: StudyDo) = call({
        when (d) {
            is StudyDo.Start -> it.friendsStudyTimer(chat, "start", d.seconds.toUInt())
            is StudyDo.Pause -> it.friendsStudyTimer(chat, "pause", 0u)
            is StudyDo.Reset -> it.friendsStudyTimer(chat, "reset", 0u)
            is StudyDo.Put -> { it.friendsStudyTask(chat, d.id, d.text, d.person, d.done); Unit }
            is StudyDo.Delete -> it.friendsStudyTaskDelete(chat, d.id)
        }
    }) { refresh() }

    /** Puts [sign] under [m], or takes it back if it is there. */
    fun react(m: FriendMessage, sign: String) = call({ it.friendsReact(m.chat, m.id, if (m.signs.any { s -> s.mine && s.sign == sign }) "" else sign) }) { talks[m.chat]?.reload(); pageTick++ }

    /** Notes on pages changed by something done here. */
    fun pagesChanged() { pageTick++ }

    // --- writing ------------------------------------------------------------------------------

    private var typedAt = 0L

    /** While somebody types or writes by hand: the others hear it every three seconds at most. */
    fun wrote(chat: String, label: String) {
        val now = System.nanoTime() / 1_000_000
        if (typedAt != 0L && now - typedAt < 3_000) return
        typedAt = now
        call({ it.friendsTyping(chat, label) }, failed = {})
    }

    /** Sends [parts]; [then] with the message's state words ("Unterwegs"). */
    fun send(chat: String, parts: List<FriendPart>, reply: String = "", failed: ((String) -> Unit)? = null, then: (String) -> Unit = {}) =
        call({ e -> e.friendsSend(chat, parts, reply).let { id -> stateOf(e, chat, id) } }, failed) { typedAt = 0L; talks[chat]?.reload(); then(it) }

    /** Sticks a note: [parts] starts with its place. */
    fun stick(chat: String, parts: List<FriendPart>, failed: ((String) -> Unit)? = null, then: (String) -> Unit = {}) =
        call({ e -> e.friendsStick(chat, parts).let { id -> stateOf(e, chat, id) } }, failed) { pageTick++; talks[chat]?.reload(); then(it) }

    fun share(chat: String, notebook: String, write: Boolean, text: String, failed: ((String) -> Unit)? = null, then: () -> Unit) =
        call({ it.friendsShare(chat, notebook, write, text) }, failed) { talks[chat]?.reload(); refresh(); then() }

    private fun stateOf(e: SyncEngine, chat: String, id: String): String {
        val sent = runCatching { e.friendsMessage(chat, id)?.sent }.getOrNull() ?: return ""
        val name = over?.friends?.firstOrNull { it.chat == chat }?.name ?: "alle"
        return uniffi.n0te_ffi.friendsSentWords(sent, name).title
    }

    /**
     * The notes on [sheets] of [notebook], and the questions others asked at a spot of it: in the
     * latest messages, not answered and not put away here.
     */
    fun pageNotes(notebook: String, sheets: List<String>, done: (Map<String, List<FriendMessage>>, List<FriendMessage>) -> Unit) {
        val chats = over?.chats?.map { it.chat }.orEmpty()
        call({ e ->
            val notes = sheets.associateWith { e.friendsNotes(notebook, it) }.filterValues { it.isNotEmpty() }
            val asked = chats.flatMap { c ->
                val list = runCatching { e.friendsMessages(c, "", 40u) }.getOrDefault(emptyList())
                val answered = list.filter { it.mine }.mapTo(HashSet()) { it.reply }
                sheets.flatMap { FriendsLogic.questions(list, notebook, it) }.filter { it.id !in answered }
            }
            notes to asked
        }, failed = {}) { (notes, asked) -> done(notes, asked.filter { it.id !in refused }) }
    }

    /** The round picture's colour of who wrote [m]. */
    fun colourOf(m: FriendMessage): Int {
        val o = over ?: return FriendsLogic.GROUP_COLOUR
        if (m.mine) return o.me.colour.toInt()
        // (Somebody of a group who is no friend has none yet: 0 drew their name transparent.)
        return FriendsLogic.faceColour((o.friends.firstOrNull { it.person == m.person }?.colour ?: o.groups.firstNotNullOfOrNull { g -> g.members.firstOrNull { it.person == m.person }?.colour })?.toInt() ?: 0)
    }

    /** [m]'s writer's name as text: their colour, or the design's quiet one while they have none here. */
    fun nameColour(m: FriendMessage) = colourOf(m).let { if (it == FriendsLogic.GROUP_COLOUR) Ui.Muted else androidx.compose.ui.graphics.Color(it or 0xFF000000.toInt()) }

    fun rule(person: String, rule: String, on: Boolean) = call({ it.friendsRule(person, rule, on) }) { refresh() }
}
