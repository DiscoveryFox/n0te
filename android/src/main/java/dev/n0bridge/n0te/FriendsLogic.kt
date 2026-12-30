package dev.n0bridge.n0te

import uniffi.n0te_ffi.FfiPen
import uniffi.n0te_ffi.FriendFile
import uniffi.n0te_ffi.FriendFileState
import uniffi.n0te_ffi.FriendInfo
import uniffi.n0te_ffi.FriendInk
import uniffi.n0te_ffi.FriendMessage
import uniffi.n0te_ffi.FriendPart
import uniffi.n0te_ffi.FriendRequest
import uniffi.n0te_ffi.FriendStage
import uniffi.n0te_ffi.FriendsChat
import uniffi.n0te_ffi.FriendsDevice
import uniffi.n0te_ffi.FriendsGroup
import uniffi.n0te_ffi.FriendsMember
import uniffi.n0te_ffi.FriendsNews
import uniffi.n0te_ffi.FriendsOverview
import uniffi.n0te_ffi.FriendsRelay
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.Calendar
import java.util.Locale
import java.util.TimeZone

/**
 * What the friends screens show, without a screen: names, lines, times, which own messages carry
 * a state, how handwriting is packed, what a notification says. The words for switches, rules,
 * states and troubles come from the core (`friends…Words`); these are the ones around them.
 */
object FriendsLogic {
    // --- time ---------------------------------------------------------------------------------

    private val days = arrayOf("So", "Mo", "Di", "Mi", "Do", "Fr", "Sa")

    private fun cal(ms: Long, tz: TimeZone) = Calendar.getInstance(tz).apply { timeInMillis = ms }

    /** Whole days between the two (by the calendar): 0 today, 1 yesterday; negative in the future. */
    fun daysAgo(ms: Long, now: Long, tz: TimeZone = TimeZone.getDefault()): Int {
        fun day(t: Long) = Math.floorDiv(t + tz.getOffset(t), 86_400_000L)
        return (day(now) - day(ms)).toInt()
    }

    fun clock(ms: Long, tz: TimeZone = TimeZone.getDefault()): String =
        cal(ms, tz).let { "%02d:%02d".format(Locale.ROOT, it.get(Calendar.HOUR_OF_DAY), it.get(Calendar.MINUTE)) }

    private fun weekday(ms: Long, tz: TimeZone) = days[cal(ms, tz).get(Calendar.DAY_OF_WEEK) - 1]

    private fun date(ms: Long, now: Long, tz: TimeZone): String {
        val c = cal(ms, tz)
        val short = "${c.get(Calendar.DAY_OF_MONTH)}.${c.get(Calendar.MONTH) + 1}."
        return if (c.get(Calendar.YEAR) == cal(now, tz).get(Calendar.YEAR)) short else "$short${c.get(Calendar.YEAR)}"
    }

    /** A conversation's time in the list: "18:05", "Gestern", "Mo", "3.12."; "" for none. */
    fun rowTime(ms: Long, now: Long, tz: TimeZone = TimeZone.getDefault()): String = when {
        ms <= 0 -> ""
        else -> when (daysAgo(ms, now, tz)) {
            0 -> clock(ms, tz)
            1 -> "Gestern"
            in 2..6 -> weekday(ms, tz)
            else -> date(ms, now, tz)
        }
    }

    /** The line between two days of a conversation. */
    fun dayLine(ms: Long, now: Long, tz: TimeZone = TimeZone.getDefault()): String = when (daysAgo(ms, now, tz)) {
        0 -> "Heute"
        1 -> "Gestern"
        else -> "${weekday(ms, tz)}, ${date(ms, now, tz)}"
    }

    fun lastSeen(seen: Long, now: Long, tz: TimeZone = TimeZone.getDefault()): String =
        if (seen <= 0) "Noch nicht gesehen" else "Zuletzt gesehen: " + rowTime(seen, now, tz).let { if (it == "Gestern") "gestern" else it }

    // --- people -------------------------------------------------------------------------------

    /** What stands in the round picture: the first letter (or emoji) of the name. */
    fun initial(name: String): String {
        val t = name.trim()
        if (t.isEmpty()) return "?"
        return t.substring(0, t.offsetByCodePoints(0, 1)).uppercase()
    }

    /** Black or white on a round picture of this colour. */
    fun inkOn(argb: Int): Int {
        val l = 0.299 * (argb shr 16 and 0xFF) + 0.587 * (argb shr 8 and 0xFF) + 0.114 * (argb and 0xFF)
        return if (l > 150) 0xFF111111.toInt() else 0xFFFFFFFF.toInt()
    }

    /** The eight colours to choose from for the round picture. */
    val COLOURS = listOf(0xFFE4572E, 0xFFE09F3E, 0xFF4CAF6D, 0xFF2A9D8F, 0xFF3A86FF, 0xFF7B61FF, 0xFFD65DB1, 0xFF8D6E63).map { it.toInt() }

    /** "Lea", "Lea und Max", "Lea, Max und Jona". */
    fun names(list: List<String>): String = when (list.size) {
        0 -> ""
        1 -> list[0]
        else -> list.dropLast(1).joinToString(", ") + " und " + list.last()
    }

    fun count(n: Int, one: String, many: String) = "$n ${if (n == 1) one else many}"

    /** What is unclear about a friend's devices: a key of `friendsDoubtWords`, or null. */
    fun doubt(f: FriendInfo): String? = when {
        f.inDoubt -> "in_doubt"
        f.odd -> "odd"
        f.doubtsUs -> "doubts_us"
        else -> null
    }

    /** Where they are, in one line ("Online · in „Analysis“", "Zuletzt gesehen: gestern"). */
    fun presence(f: FriendInfo, now: Long, tz: TimeZone = TimeZone.getDefault()): String = when {
        f.blocked -> "Blockiert"
        !f.online -> lastSeen(f.seen.toLong(), now, tz)
        f.open.isNotEmpty() -> "Online · in „${f.open}“"
        else -> "Online"
    }

    /** Someone writing in a conversation, until when it is believed (ms). */
    data class Typist(val person: String, val name: String, val label: String, val until: Long)

    /** "schreibt gerade auf Seite 4", "Lea schreibt gerade …"; null when nobody writes. */
    fun typing(who: List<Typist>, group: Boolean): String? = when {
        who.isEmpty() -> null
        group && who.size > 1 -> "${names(who.map { it.name })} schreiben gerade …"
        else -> (if (group) "${who[0].name} " else "") + if (who[0].label.isBlank()) "schreibt gerade …" else "schreibt gerade auf ${who[0].label}"
    }

    /** Who is in it: someone only invited isn't yet. */
    fun joined(g: FriendsGroup): Int = g.members.count { !it.waiting }
    fun persons(g: FriendsGroup): String = count(joined(g), "Person", "Personen")
    fun people(g: FriendsGroup): String = "${persons(g)}, ${g.members.count { it.online && !it.me }} online"

    /** "Freunde online" on the settings' start page, and whether its light is on. */
    fun lamp(o: FriendsOverview?): Pair<String, Boolean> {
        val list = o?.friends.orEmpty().filter { !it.blocked }
        if (o == null || !o.ready || list.isEmpty()) return "Noch keine" to false
        if (!o.settings.on) return "Aus" to false
        val n = list.count { it.online }
        return if (n == 0) "Niemand" to false else "$n von ${list.size}" to true
    }

    // --- the list -----------------------------------------------------------------------------

    /** A row of "Gespräche": a conversation, or a friend nobody has written to yet. */
    data class Row(
        val chat: String, val title: String, val line: String, val time: String, val unread: Int, val quiet: Boolean, val colour: Int,
        /** Null: a group. */
        val online: Boolean?, val members: Int, val warn: Boolean, val typing: Boolean,
        /** Someone who is no friend any more: only to be read. */
        val former: Boolean = false,
    )

    const val GROUP_COLOUR = 0xFF6B7280.toInt()

    /** The words a row needs from the core ([Friends.coreWords]; plain ones in the tests). */
    interface Words {
        fun line(m: FriendMessage): String
        /** The title of an own message's state. */
        fun sent(m: FriendMessage, name: String): String
        /** Title and text of a doubt. */
        fun doubt(id: String, name: String, founder: String = ""): Pair<String, String>
        fun paused(name: String, by: String): Pair<String, String>
        fun wentWith(name: String, others: List<String>): Pair<String, String>
    }

    const val READ_ONLY = "Nur noch zum Nachlesen"

    /** A conversation kept after its friend was removed. */
    fun former(c: FriendsChat) = c.former.isNotEmpty()

    /** An own device as the person is asked about it: on the list, in question, or [off]: taken off already (one that rests was, too, by another own device). */
    data class Own(val id: String, val name: String, val here: Boolean = false, val added: Long = 0, val off: Boolean = false) {
        /** The same device in the same state: one removed meanwhile is another question. */
        fun same(o: Own) = id == o.id && off == o.off
    }

    fun own(d: FriendsDevice) = Own(d.id, deviceName(d.name), d.`this`, d.added.toLong())
    fun deviceName(name: String) = name.ifBlank { "Unbekanntes Gerät" }

    /** Under its name in such a question. */
    fun deviceLine(d: Own, now: Long, tz: TimeZone = TimeZone.getDefault()): String =
        if (d.here) "Dieses Gerät" else if (d.added == 0L) "" else "Hinzugefügt am ${date(d.added, now, tz)}"

    /**
     * "Welche davon gehören dir?": every own device there is, on the list, resting and in question.
     * What isn't named in the answer goes for good, so none may be missing in the question.
     */
    fun allOwn(o: FriendsOverview): List<Own> =
        (o.me.devices.map { own(it) } + o.unclear.map { own(it) } + o.paused.map { Own(it.id, deviceName(it.name), off = true) }).distinctBy { it.id }.sortedByDescending { it.here }

    /** Own devices that came by way of [d]: the person says which of them they have before it goes. */
    fun brought(o: FriendsOverview, d: FriendsDevice): List<Own> = o.me.devices.filter { it.id in d.brings && it.id != d.id && !it.`this` }.map { own(it) }

    /** Those of them that are off already, maybe the very one that was lost: asked about apart. */
    fun broughtOff(o: FriendsOverview, d: FriendsDevice): List<Own> = d.bringsOff.filter { x -> x.id != d.id && o.me.devices.none { it.id == x.id } }.map { Own(it.id, deviceName(it.name), added = it.added.toLong(), off = true) }

    /**
     * A question about own devices, exactly as it is on the screen: [devices], and apart below them [off], removed already.
     * It isn't read anew while it is open; the answer names every one that was shown, as ticked or as not ticked.
     */
    data class Question(val devices: List<Own>, val off: List<Own> = emptyList()) {
        val all get() = devices + off
        /** Ticked when it opens: only this device, which is never in question. */
        fun on(d: Own, ticked: Set<String>) = d.here || d.id in ticked
        fun mine(ticked: Set<String>) = all.filter { on(it, ticked) }.map { it.id }
        fun others(ticked: Set<String>) = all.filter { !on(it, ticked) }.map { it.id }
    }

    /**
     * An open question: what is ticked, and when it may be confirmed. Against a double tap it rests for a second when
     * it came at a tap of its own accord: back with a changed list, or [after] the plain "Entfernen?". Else the second
     * tap would answer a list nobody has read. Opened on purpose, there is no wait.
     */
    class Hold(private val after: Boolean = false) {
        private var shown: Question? = null
        private var until = 0L
        var ticked = emptySet<String>()
            private set
        /** A tick stays only while its device is still asked about in the same state. */
        fun show(q: Question, now: Long) {
            val was = shown
            if (was == q) return
            if (was != null || after) until = now + 1000
            ticked = ticked.filter { id -> val a = was?.all?.firstOrNull { it.id == id }; a != null && q.all.any { it.same(a) } }.toSet()
            shown = q
        }
        fun tick(id: String, on: Boolean) { ticked = if (on) ticked + id else ticked - id }
        fun left(now: Long) = (until - now).coerceAtLeast(0)
        /** The answer to [q], or nothing while it rests and when [q] isn't what is on the screen any more. */
        fun answer(q: Question, now: Long): Pair<List<String>, List<String>>? = if (q != shown || left(now) > 0) null else q.mine(ticked) to q.others(ticked)
    }

    /** The question before the lost [d] goes. */
    fun lost(o: FriendsOverview, d: FriendsDevice) = Question(brought(o, d), broughtOff(o, d))

    /** Whether [now] says of the device [id] that others came with it which the person wasn't [asked] about, or not in the state they are in now: then the question comes (again) before it goes. */
    fun unasked(now: FriendsOverview, id: String, asked: Question?): Boolean =
        now.me.devices.firstOrNull { it.id == id }?.let { d -> lost(now, d).all.any { x -> asked == null || asked.all.none { it.same(x) } } } == true

    /** There may be friends, but this n0te can't read them: then "Noch niemand hier" would be untrue. */
    fun unread(o: FriendsOverview) = o.trouble.isNotEmpty() && empty(o)
    fun nobody(o: FriendsOverview) = o.trouble.isEmpty() && empty(o)

    /** Friends can be started anew here: the key is gone, or they are a test version's. Never for a newer n0te's. */
    fun anew(trouble: String) = trouble == "key" || trouble == "old"

    /** Whether an own device is in [now] that the question about [asked] didn't name, or that was taken off or came back since. */
    fun another(now: FriendsOverview, asked: List<Own>) = allOwn(now).any { d -> asked.none { it.same(d) } }

    /** The own device behind the paired [node], when others came in through it: taking it off asks about them. */
    fun letIn(o: FriendsOverview?, node: String): FriendsDevice? = o?.me?.devices?.firstOrNull { it.node == node && !it.`this` && unasked(o, it.id, null) }

    /** Sync rests with a device of this name: another own one took it off. */
    fun rests(o: FriendsOverview?, name: String) = o?.paused?.any { it.name == name } == true

    fun rows(o: FriendsOverview, typists: Map<String, List<Typist>>, now: Long, w: Words, tz: TimeZone = TimeZone.getDefault()): List<Row> {
        val friends = o.friends.associateBy { it.chat }
        val groups = o.groups.associateBy { it.chat }
        fun row(chat: String, c: FriendsChat?): Row? {
            val f = friends[chat]
            val g = groups[chat]
            // An invitation isn't a conversation yet: it stands above the list.
            if (g != null && g.invited.isNotEmpty()) return null
            val group = c?.group ?: (g != null)
            val title = f?.name ?: g?.name ?: c?.title ?: return null
            val who = typists[chat].orEmpty()
            val last = c?.last
            val doubt = f?.let { doubt(it) }
            val former = f == null && g == null && c != null && former(c)
            val text = when {
                former -> if (last == null || last.deleted) READ_ONLY else if (last.mine) "Du: ${w.line(last)}" else w.line(last)
                doubt != null -> w.doubt(doubt, title).first
                who.isNotEmpty() -> typing(who, group).orEmpty()
                last == null && f != null -> if (f.online && f.open.isNotEmpty()) "In „${f.open}“" else presence(f, now, tz)
                last == null -> g?.let { people(it) }.orEmpty()
                last.mine && !last.deleted && last.sent?.let { waiting(it.stage) } == true -> w.sent(last, if (group) "alle" else title)
                last.deleted -> "Gelöscht"
                last.mine -> "Du: ${w.line(last)}"
                group -> "${last.name}: ${w.line(last)}"
                else -> w.line(last)
            }
            return Row(chat, title, text, rowTime(last?.at?.toLong() ?: 0L, now, tz), c?.unread?.toInt() ?: 0, c?.quiet ?: (f?.rules?.quiet == true),
                f?.colour?.toInt() ?: GROUP_COLOUR, if (group) null else f?.online == true, g?.let { joined(it) } ?: 0, doubt != null, who.isNotEmpty(), former)
        }
        val have = o.chats.mapTo(HashSet()) { it.chat }
        val rest = (o.friends.map { it.chat } + o.groups.map { it.chat }).filter { it !in have }.mapNotNull { row(it, null) }
        return o.chats.mapNotNull { row(it.chat, it) } + rest.sortedWith(compareBy({ it.online != true }, { it.title.lowercase() }))
    }

    /** People becoming friends: the ones waiting for an answer here first, own ones under way last. */
    fun requests(o: FriendsOverview): List<FriendRequest> = o.requests.sortedWith(compareBy({ it.asked && it.words.isEmpty() }, { it.name.lowercase() }))
    fun invitations(o: FriendsOverview): List<FriendsGroup> = o.groups.filter { it.invited.isNotEmpty() && !it.out }

    fun requestLine(r: FriendRequest): String = when {
        r.asked && r.words.isEmpty() -> "Anfrage an ${r.name} ist unterwegs"
        r.confirmed && !r.confirmedThere -> "Warte auf ${r.name} …"
        r.asked -> "Stimmen die Wörter?"
        r.again -> "${r.name} möchte die vier Wörter noch einmal vergleichen."
        else -> "${r.name} möchte dich hinzufügen"
    }

    /** Nobody and nothing here yet. */
    fun empty(o: FriendsOverview) = o.friends.isEmpty() && o.groups.isEmpty() && o.requests.isEmpty() && o.chats.isEmpty()

    /** Whom something can be sent to. */
    data class Target(val chat: String, val name: String, val colour: Int, val online: Boolean, val group: Boolean, val person: String, val members: Int, val mayWrite: Boolean)

    /** Friends (not blocked, no doubt about them) and groups, the latest conversations first. */
    fun targets(o: FriendsOverview?): List<Target> {
        if (o == null || !o.ready) return emptyList()
        val order = o.chats.withIndex().associate { (i, c) -> c.chat to i }
        val f = o.friends.filter { !it.blocked && !it.inDoubt }.map { Target(it.chat, it.name, it.colour.toInt(), it.online, false, it.person, 0, it.rules.write) }
        val g = o.groups.filter { !it.out && it.invited.isEmpty() }.map { x -> Target(x.chat, x.name, GROUP_COLOUR, x.members.any { it.online && !it.me }, true, "", x.members.size, true) }
        return (f + g).sortedBy { order[it.chat] ?: Int.MAX_VALUE }
    }

    /** Whom the button in a notebook shows: the latest conversation with something unread, else the latest. */
    fun chip(o: FriendsOverview?): Target? {
        val all = targets(o)
        val new = o?.chats?.filter { it.unread > 0u && !it.quiet }?.mapTo(HashSet()) { it.chat }.orEmpty()
        return all.firstOrNull { it.chat in new } ?: all.firstOrNull()
    }

    /** The quick answers. */
    val QUICK = listOf("Ja", "Nein", "Gleich", "Danke")

    /** The first of the last [n] messages by others in [list] (fewer loaded: the first of them); "": none. */
    fun firstNew(list: List<FriendMessage>, n: Int): String = if (n <= 0) "" else list.filter { !it.mine && !it.deleted }.takeLast(n).firstOrNull()?.id.orEmpty()

    /** How many messages by others stand below the one with this [id]. */
    fun newSince(list: List<FriendMessage>, id: String): Int = list.indexOfLast { it.id == id }.let { at -> if (at < 0) 0 else list.drop(at + 1).count { !it.mine && !it.deleted } }

    /** What is said after something went from the page: "An Lea: Unterwegs". */
    fun sentToast(name: String, state: String) = if (state.isEmpty()) "An $name" else "An $name: $state"

    /** The conversation shown first beside a notebook: the latest one that still goes on. */
    fun latest(o: FriendsOverview?): String? = targets(o).firstOrNull()?.chat

    /** There is a friend or a group (else the entries in the notebook stay hidden). */
    fun any(o: FriendsOverview?, shipped: Boolean = true) = shipped && o != null && o.ready && (o.friends.isNotEmpty() || o.groups.any { it.invited.isEmpty() })

    /** What "Beim nächsten Treffen" needs. */
    const val LATE_NEEDS = "Dafür müssen sich eure Geräte direkt verbinden können."

    // --- a conversation -----------------------------------------------------------------------

    fun waiting(s: FriendStage) = s != FriendStage.ARRIVED && s != FriendStage.READ

    /** A message as laid out: the day above it, the sender's name, whether a run ends, whether it says where it is. */
    data class Line(val m: FriendMessage, val day: String?, val name: Boolean, val last: Boolean, val state: Boolean)

    /** How far apart messages of one person still count as one run (their time stands under the last). */
    const val RUN_MS = 5 * 60_000L

    /** [list], oldest first. */
    fun lines(list: List<FriendMessage>, group: Boolean, now: Long, tz: TimeZone = TimeZone.getDefault()): List<Line> {
        val lastOwn = list.indexOfLast { it.mine && !it.deleted }
        fun sameDay(a: FriendMessage, b: FriendMessage) = daysAgo(a.at.toLong(), now, tz) == daysAgo(b.at.toLong(), now, tz)
        fun run(a: FriendMessage, b: FriendMessage) = a.person == b.person && a.mine == b.mine && sameDay(a, b) && kotlin.math.abs(b.at.toLong() - a.at.toLong()) < RUN_MS
        return list.mapIndexed { i, m ->
            val before = list.getOrNull(i - 1)
            val after = list.getOrNull(i + 1)
            val sent = m.sent
            Line(m,
                day = if (before == null || !sameDay(before, m)) dayLine(m.at.toLong(), now, tz) else null,
                name = group && !m.mine && (before == null || !run(before, m)),
                last = after == null || !run(m, after),
                state = m.mine && !m.deleted && sent != null && (i == lastOwn || waiting(sent.stage)))
        }
    }

    /** The small line under a message: "Von Hand · 18:05", "18:05 · bearbeitet", "18:05 · kam später an". */
    fun under(m: FriendMessage, tz: TimeZone = TimeZone.getDefault()): String = listOfNotNull(
        if (!m.deleted && m.parts.any { it is FriendPart.Ink }) "Von Hand" else null,
        clock(m.at.toLong(), tz),
        if (m.edited && !m.deleted) "bearbeitet" else null,
        if (m.late) "kam später an" else null,
    ).joinToString(" · ")

    /** The messages known, with an [older] page before them or the newest page again, without doubles. */
    fun merge(old: List<FriendMessage>, page: List<FriendMessage>, older: Boolean): List<FriendMessage> {
        if (older) { val ids = page.mapTo(HashSet()) { it.id }; return page + old.filter { it.id !in ids } }
        // The newest page replaces everything from its first message on.
        val first = page.firstOrNull() ?: return emptyList()
        val at = old.indexOfFirst { it.id == first.id }
        return if (at >= 0) old.subList(0, at) + page else page
    }

    /** It brings things (files, pens, notebooks); words, handwriting and what is unknown isn't one. */
    fun brings(m: FriendMessage) = m.parts.any { it !is FriendPart.Text && it !is FriendPart.Ink && it !is FriendPart.Unknown }

    /** Ask before showing what it brings: they may not send unasked, and nobody looked yet. */
    fun asks(m: FriendMessage, maySend: Boolean, looked: Set<String>) = !m.mine && !m.deleted && !m.note && !maySend && brings(m) && m.id !in looked

    /** The words of a message, to copy or edit. */
    fun text(m: FriendMessage): String = m.parts.filterIsInstance<FriendPart.Text>().joinToString("\n") { it.text }

    fun editable(m: FriendMessage) = m.mine && !m.deleted && !m.note && m.parts.any { it is FriendPart.Text }

    /** What goes out: what is attached, then the words. Null: nothing to send. */
    fun parts(text: String, attached: List<FriendPart>): List<FriendPart>? {
        val t = text.trim()
        return (attached + if (t.isEmpty()) emptyList() else listOf(FriendPart.Text(t))).ifEmpty { null }
    }

    /** An edited message: its other parts as they were, the words new. Null: nothing would be left. */
    fun edited(m: FriendMessage, text: String): List<FriendPart>? = parts(text, m.parts.filter { it !is FriendPart.Text })

    /** Something attached, as a chip. */
    fun chip(p: FriendPart): String = when (p) {
        is FriendPart.Text -> p.text.take(24)
        is FriendPart.Ink -> "Von Hand"
        is FriendPart.Place -> if (p.at.size >= 2) "Ausschnitt · ${p.label}" else p.label.ifBlank { p.title }
        is FriendPart.File -> p.file.name
        is FriendPart.Pen -> pen(p.json)?.let { penName(it) } ?: "Stift"
        is FriendPart.Bar -> "Leiste"
        is FriendPart.Design -> "Design"
        is FriendPart.Share -> p.title
        else -> "?"
    }

    // --- files --------------------------------------------------------------------------------

    fun size(bytes: Long): String = when {
        bytes < 1_000 -> "$bytes B"
        bytes < 1_000_000 -> "${(bytes + 500) / 1_000} KB"
        bytes < 1_000_000_000 -> "%.1f MB".format(Locale.GERMANY, bytes / 1_000_000.0)
        else -> "%.1f GB".format(Locale.GERMANY, bytes / 1_000_000_000.0)
    }

    fun fileFacts(f: FriendFile): String = listOfNotNull(
        when (f.what) { "pdf" -> "PDF"; "sheets" -> "Seiten"; "notebook" -> "Notizbuch"; "picture" -> "Bild"; else -> null },
        if (f.pages > 0u) count(f.pages.toInt(), "Seite", "Seiten") else null, size(f.size.toLong())).joinToString(" · ")

    /** How far it is (0 to 1) while it is coming. */
    fun progress(f: FriendFile): Float? = if (f.state != FriendFileState.COMING || f.size == 0uL) null else (f.done.toDouble() / f.size.toDouble()).toFloat().coerceIn(0f, 1f)

    /** Tapping it asks for it. */
    fun fetchable(s: FriendFileState) = s == FriendFileState.OFFERED || s == FriendFileState.FAILED

    /** What goes into the library with one tap. */
    fun intoLibrary(what: String) = what == "pdf" || what == "sheets" || what == "notebook"

    private val PROGRAMS = setOf("apk", "apks", "apkm", "xapk", "aab", "dex", "jar", "sh", "exe", "msi", "bat", "cmd", "ps1", "com", "scr", "vbs", "js", "appimage", "deb", "rpm", "run", "dmg", "pkg", "desktop", "lnk")

    /** A program: from a friend it can be saved, but isn't opened (and so installed) with one tap. */
    fun program(name: String) = safeName(name).trimEnd('.', ' ').substringAfterLast('.', "").lowercase() in PROGRAMS

    /** What a picked file is, by name and type. */
    fun kindOf(name: String, mime: String?): String = when {
        name.endsWith(".n0te", true) -> "notebook"
        mime == "application/pdf" || name.endsWith(".pdf", true) -> "pdf"
        mime?.startsWith("image/") == true -> "picture"
        else -> "file"
    }

    /** A file's name without path tricks, short enough to show; it comes from someone else. */
    fun safeName(name: String, fallback: String = "Datei"): String {
        val t = name.substringAfterLast('/').substringAfterLast('\\').filter { !it.isISOControl() && it !in "<>:\"|?*" }.trim().trimStart('.')
        if (t.isEmpty()) return fallback
        if (t.length <= 80) return t
        val ext = t.substringAfterLast('.', "").takeIf { it.length in 1..8 }
        return if (ext == null) t.take(80) else t.take(79 - ext.length) + "." + ext
    }

    // --- pens (core bars::Pen as JSON) --------------------------------------------------------

    private val KINDS = setOf("FOUNTAIN", "BALLPOINT", "PENCIL", "BRUSH", "MARKER")

    fun penJson(p: FfiPen): String = "{\"kind\":\"${p.kind}\",\"color\":${p.color},\"width\":${p.width},\"dash\":${p.dash}}"

    /** A pen from someone else's message; null when it isn't one, everything in range otherwise. */
    fun pen(json: String): FfiPen? {
        if (json.length > 2_000) return null
        fun word(k: String) = Regex("\"$k\"\\s*:\\s*\"([^\"]*)\"").find(json)?.groupValues?.get(1)
        fun number(k: String) = Regex("\"$k\"\\s*:\\s*(-?[0-9][0-9.eE+-]*)").find(json)?.groupValues?.get(1)?.toDoubleOrNull()?.takeIf { it.isFinite() }
        val kind = word("kind")?.takeIf { it in KINDS } ?: return null
        val color = number("color")?.toLong()?.takeIf { it in 0..0xFFFFFFFFL } ?: return null
        val width = number("width")?.toFloat() ?: return null
        return FfiPen(kind, (color and 0xFFFFFF).toUInt(), width.coerceIn(0.15f, if (kind == "MARKER") 40f else 14f), (number("dash") ?: 0.0).toInt().coerceIn(0, 3).toUByte())
    }

    fun penName(p: FfiPen): String = when (p.kind) { "BALLPOINT" -> "Kugelschreiber"; "PENCIL" -> "Bleistift"; "BRUSH" -> "Pinsel"; "MARKER" -> "Marker"; else -> "Füller" } +
        " " + "%.1f".format(Locale.GERMANY, p.width)

    // --- handwriting --------------------------------------------------------------------------

    /** A stroke on the pad: x, y (pad units), pressure, ms since its start, four floats a point. */
    class PadStroke(val colour: Int, val width: Float, val thinning: Float, val kind: Int, val samples: FloatArray)

    /** The pad's strokes as a message, moved to their own box: an empty half page isn't sent along. Null: nothing written. */
    fun ink(strokes: List<PadStroke>, margin: Float = 6f): FriendPart.Ink? {
        val full = strokes.filter { it.samples.size >= 4 }
        if (full.isEmpty()) return null
        var l = Float.MAX_VALUE; var t = Float.MAX_VALUE; var r = -Float.MAX_VALUE; var b = -Float.MAX_VALUE
        for (s in full) for (i in 0 until s.samples.size / 4) {
            val h = s.width / 2 + margin
            val x = s.samples[i * 4]; val y = s.samples[i * 4 + 1]
            l = minOf(l, x - h); t = minOf(t, y - h); r = maxOf(r, x + h); b = maxOf(b, y + h)
        }
        return FriendPart.Ink(full.map { s ->
            val buf = ByteBuffer.allocate(s.samples.size / 4 * 16).order(ByteOrder.LITTLE_ENDIAN)
            for (i in 0 until s.samples.size / 4) {
                buf.putFloat(s.samples[i * 4] - l).putFloat(s.samples[i * 4 + 1] - t).putFloat(s.samples[i * 4 + 2]).putFloat(s.samples[i * 4 + 3])
            }
            FriendInk(s.width, s.thinning, s.colour.toUInt(), s.kind.toUByte(), buf.array())
        }, r - l, b - t)
    }

    /** Someone else's handwriting: only what can be drawn. */
    fun drawable(p: FriendPart.Ink): Boolean = p.w in 1f..20_000f && p.h in 1f..20_000f && p.strokes.sumOf { it.samples.size } <= 4_000_000

    // --- notes on pages -----------------------------------------------------------------------

    /** A note's size on the page (sheet points). */
    const val NOTE_W = 132f
    const val NOTE_H = 96f

    /**
     * Where note [k] of a page lies (sheet points, its top left): at its spot but on the page;
     * without one along the right edge, below each other. [w] = 0: a board, without edges.
     */
    fun notePlace(at: List<Float>, w: Float, h: Float, k: Int): Pair<Float, Float> {
        val x = at.getOrNull(0)?.takeIf { it.isFinite() }
        val y = at.getOrNull(1)?.takeIf { it.isFinite() }
        if (w <= 0f || h <= 0f) return (x ?: 0f) to (y ?: (k * (NOTE_H + 12f)))
        val free = maxOf(1f, h - NOTE_H - 14f)
        return (x ?: (w - NOTE_W - 14f)).coerceIn(0f, maxOf(0f, w - NOTE_W)) to (y ?: (14f + (k * (NOTE_H + 12f)) % free)).coerceIn(0f, maxOf(0f, h - NOTE_H))
    }

    /** Where a page's notes lie ([ats]: their spots, the oldest first): none hides another, a later one at the same spot hangs below the first lines and the name. */
    fun notePlaces(ats: List<List<Float>>, w: Float, h: Float): List<Pair<Float, Float>> {
        val out = ArrayList<Pair<Float, Float>>()
        ats.forEachIndexed { k, at ->
            val first = notePlace(at, w, h, k)
            var p = first
            var n = 0
            while (n < 60 && out.any { kotlin.math.abs(it.first - p.first) < 24f && kotlin.math.abs(it.second - p.second) < 30f }) {
                n++
                val y = p.second + 58f
                // At the foot of the page the next pile begins, a bit to the left.
                p = if (h > 0f && y > h - NOTE_H) (if (p.first >= 44f) p.first - 44f else maxOf(0f, w - NOTE_W)) to maxOf(0f, first.second - 32f * (n % 7)) else p.first to y
            }
            out += p
        }
        return out
    }

    /** A note leans a little, each its own way, always the same (degrees). */
    fun lean(id: String): Float = ((id.hashCode() and 0xFF) / 255f - 0.5f) * 5f

    fun place(m: FriendMessage): FriendPart.Place? = m.parts.firstNotNullOfOrNull { it as? FriendPart.Place }

    /** The notes still on the page. */
    fun open(list: List<FriendMessage>) = list.filter { it.note && !it.done && !it.deleted }

    /** Others' questions at a spot of this page ("Lea fragt hier"): a spot together with words. */
    fun questions(list: List<FriendMessage>, notebook: String, sheet: String): List<FriendMessage> = list.filter { m ->
        !m.mine && !m.note && !m.deleted && m.parts.any { it is FriendPart.Text } &&
            m.parts.any { it is FriendPart.Place && it.at.size >= 2 && it.notebook == notebook && it.sheet == sheet }
    }

    // --- sharing ------------------------------------------------------------------------------

    /** The line under a friend when sharing [notebook]. */
    fun shareLine(t: Target, o: FriendsOverview, notebook: String): String {
        val s = if (t.group) null else o.friends.firstOrNull { it.chat == t.chat }?.shares?.firstOrNull { it.notebook == notebook }
        return when {
            s != null && !s.taken -> "Noch nicht angenommen"
            s != null -> if (s.write) "Schreibt mit" else "Liest mit"
            t.group -> count(t.members, "Person", "Personen")
            t.online -> "Online"
            else -> "Kommt an, sobald online"
        }
    }

    /** Who may only read although "Mitschreiben" is chosen. */
    fun onlyRead(picked: List<Target>, write: Boolean): List<String> = if (!write) emptyList() else picked.filter { !it.mayWrite }.map { it.name }

    // --- groups -------------------------------------------------------------------------------

    const val GROUP_MAX = 8

    fun memberLine(m: FriendsMember, founder: String): String = listOfNotNull(
        if (m.me) "du" else null,
        if (m.person == founder) "leitet" else null,
        if (m.waiting) "eingeladen" else if (m.leaving) "möchte gehen" else if (m.online && !m.me) "online" else null,
    ).joinToString(" · ")

    fun founderName(g: FriendsGroup) = g.members.firstOrNull { it.person == g.founder }?.name.orEmpty()
    /** Someone in a group whose colour nobody told us yet has none (0): grey, not black. */
    fun faceColour(c: Int) = if (c == 0) GROUP_COLOUR else c
    fun leads(g: FriendsGroup) = g.members.any { it.me && it.person == g.founder }

    /** A study room: who is there (not me), and the names of those who aren't. */
    fun study(g: FriendsGroup): Pair<List<FriendsMember>, List<String>> = g.members.filter { !it.me && !it.waiting }.partition { it.online }.let { (a, b) -> a to b.map { it.name } }

    /** The group's timer and tasks as they are drawn; null: none (then they aren't shown). */
    fun room(g: FriendsGroup): StudyRoom? = g.study?.let { s ->
        StudyRoom(StudyRoom.Timer(s.timer.running, s.timer.until.toLong(), s.timer.left.toInt(), s.timer.total.toInt(), s.timer.by),
            s.tasks.map { StudyRoom.Task(it.id, it.text, it.person, it.name, it.done, it.doneBy) })
    }

    // --- ways ---------------------------------------------------------------------------------

    fun relayState(r: FriendsRelay, now: Long, tz: TimeZone = TimeZone.getDefault()): String = when (r.state) {
        "line" -> "verbunden"
        "good" -> "erreichbar"
        "rests" -> "antwortet nicht, neuer Versuch um ${clock(maxOf(r.until.toLong(), now), tz)}"
        "reads" -> "nimmt nichts an"
        else -> "noch nicht benutzt"
    }

    /** "wss://nos.lol/" as "nos.lol". */
    fun relayName(url: String) = url.substringAfter("://").trimEnd('/')
    fun reachable(list: List<FriendsRelay>) = list.count { it.state == "line" || it.state == "good" }

    fun line(l: String): String = when (l) {
        "wifi" -> "Gleiches WLAN"
        "direct" -> "Direkt"
        "relay" -> "Über einen Vermittler"
        else -> "Nicht verbunden"
    }

    /** The own relays as typed: one per line. */
    fun relayLines(text: String) = text.lines().map { it.trim() }.filter { it.isNotEmpty() }.distinct()

    // --- notifications ------------------------------------------------------------------------

    /** A notification: [key] replaces an earlier one of the same matter; [chat], [person], [page] say where a tap leads. */
    data class Notice(val key: String, val title: String, val text: String, val chat: String = "", val person: String = "", val page: Pair<String, String>? = null)

    /** What [n] says to someone not looking at it. Null: nothing. [open]: the conversations on the screen now. */
    fun notice(n: FriendsNews, open: Set<String>, w: Words): Notice? = when (n) {
        is FriendsNews.Message -> if (n.quiet || n.chat in open) null else Notice("m:${n.chat}",
            if (n.title.isNotEmpty() && n.title != n.name) "${n.name} in ${n.title}" else n.name,
            if (n.ask) "${n.name} möchte dir etwas schicken" else n.text, chat = n.chat,
            page = if (n.notebook.isNotEmpty() && n.sheet.isNotEmpty()) n.notebook to n.sheet else null)
        is FriendsNews.Request -> Notice("r:${n.person}", "Freundschaftsanfrage", when {
            n.again && n.newDevice -> "${n.name} möchte die vier Wörter noch einmal vergleichen, von einem Gerät, das hier nicht bekannt ist."
            n.again -> "${n.name} möchte die vier Wörter noch einmal vergleichen."
            else -> "${n.name} möchte dich hinzufügen"
        }, person = n.person)
        is FriendsNews.Words -> Notice("r:${n.person}", "Wörter vergleichen", "Du und ${n.name} seht jetzt dieselben vier Wörter.", person = n.person)
        is FriendsNews.Friend -> Notice("r:${n.person}", "${n.name} ist jetzt dein Freund", "")
        is FriendsNews.Invited -> Notice("g:${n.chat}", "Einladung", "${n.name} lädt dich in „${n.title}“ ein")
        is FriendsNews.Nudge -> Notice("n:${n.person}", "${n.name} stupst dich an", "")
        is FriendsNews.InDoubt -> w.doubt(if (n.group.isEmpty()) "in_doubt" else "group", n.name, n.group).let { Notice("d:${n.person}", it.first, it.second) }
        is FriendsNews.DoubtsUs -> w.doubt("doubts_us", n.name).let { Notice("d:${n.person}", it.first, it.second) }
        is FriendsNews.RemovedHere -> w.doubt("removed_here", "").let { Notice("removed", it.first, it.second) }
        is FriendsNews.DevicesUnclear -> w.doubt("own", "").let { Notice("own", it.first, it.second) }
        is FriendsNews.Paused -> w.paused(n.name, n.by).let { Notice("paused:${n.name}", it.first, it.second) }
        is FriendsNews.WentWith -> w.wentWith(n.name, n.others).let { Notice("went:${n.name}", it.first, it.second) }
        is FriendsNews.Damaged -> Notice("damaged", "Freunde: etwas war beschädigt", "n0te hat es beiseite gelegt, der Rest geht weiter.")
        else -> null
    }

    /** The same as one line, for a small toast while another screen of n0te is open. */
    fun toast(n: Notice) = if (n.text.isEmpty()) n.title else "${n.title}: ${n.text}"
}
