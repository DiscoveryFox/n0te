package dev.n0bridge.n0te

import org.junit.Assert.*
import org.junit.Test
import uniffi.n0te_ffi.*
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.TimeZone

/** What the friends screens show and send, flow by flow (no engine: plain records). */
class FriendsLogicTest {
    private val tz = TimeZone.getTimeZone("UTC")
    /** Tuesday 22.12.2026, 18:00 UTC. */
    private val now = 1_797_962_400_000L
    private val H = 3_600_000L
    private val words = object : FriendsLogic.Words {
        override fun line(m: FriendMessage) = FriendsLogic.text(m)
        override fun sent(m: FriendMessage, name: String) = "Unterwegs"
        override fun doubt(id: String, name: String, founder: String) = "Zweifel $id" to name
        override fun paused(name: String, by: String) = "$name ruht" to by
        override fun wentWith(name: String, others: List<String>) = "Mit $name" to others.joinToString()
    }

    private fun rules(send: Boolean = true, write: Boolean = true, quiet: Boolean = false) = FriendRules(true, true, true, send, write, true, quiet)
    private fun friend(name: String, online: Boolean = false, open: String = "", seen: Long = 0, shares: List<FriendShare> = emptyList(), r: FriendRules = rules(),
        blocked: Boolean = false, odd: Boolean = false, inDoubt: Boolean = false, doubtsUs: Boolean = false) =
        testFriend(name, online, open, seen, shares, r, blocked, odd, inDoubt, doubtsUs)
    private fun msg(id: String, at: Long, text: String = "Hallo", mine: Boolean = false, name: String = "Lea", stage: FriendStage? = null, parts: List<FriendPart> = listOf(FriendPart.Text(text)),
        note: Boolean = false, done: Boolean = false, deleted: Boolean = false, edited: Boolean = false, late: Boolean = false, chat: String = "cLea") =
        testMessage(id, chat, if (mine) "me" else "p$name", if (mine) "Du" else name, mine, at, parts, note, done, deleted, edited, late, stage)

    @Test fun a_release_without_friends_shows_nothing() {
        val o = testOverview(groups = listOf(testGroup("g", "Lerngruppe")))
        assertTrue(FriendsLogic.any(o, true)); assertFalse(FriendsLogic.any(o, false))
        // (FriendsWake counts nobody to wait for: no job, no line.)
        assertEquals(FriendsWake.Plan.Nothing, FriendsWake.plan(0, true))
    }

    @Test fun a_friends_program_is_only_saved() {
        listOf("Spiel.apk", "x/Spiel.APK", "Spiel.apk.", "bild.png.exe", "lies.txt\n.apk").forEach { assertTrue(it, FriendsLogic.program(it)) }
        listOf("tafel.png", "Skript.pdf", "apk", "", "jar.txt").forEach { assertFalse(it, FriendsLogic.program(it)) }
    }

    @Test fun the_button_in_a_notebook_shows_who_wrote_last() {
        val people = listOf(friend("Lea"), friend("Max"), friend("Jona"))
        fun chats(lea: Int, max: Int) = listOf(testChat("cJona", "Jona", false, null, 0), testChat("cLea", "Lea", false, null, lea), testChat("cMax", "Max", false, null, max))
        assertNull(FriendsLogic.chip(null))
        assertNull(FriendsLogic.chip(testOverview()))
        assertEquals("Jona", FriendsLogic.chip(testOverview(friends = people, chats = chats(0, 0)))?.name)
        assertEquals("Lea", FriendsLogic.chip(testOverview(friends = people, chats = chats(1, 2)))?.name)
        assertEquals("Max", FriendsLogic.chip(testOverview(friends = people, chats = chats(0, 2)))?.name)
        // A muted conversation doesn't push itself forward.
        assertEquals("Jona", FriendsLogic.chip(testOverview(friends = people, chats = chats(0, 2).map { if (it.chat == "cMax") it.copy(quiet = true) else it }))?.name)
    }

    @Test fun what_is_new_in_a_conversation() {
        val l = listOf(msg("1", now), msg("2", now, mine = true), msg("3", now), msg("4", now, deleted = true), msg("5", now))
        assertEquals("", FriendsLogic.firstNew(l, 0))
        assertEquals("5", FriendsLogic.firstNew(l, 1))
        assertEquals("3", FriendsLogic.firstNew(l, 2))
        assertEquals("1", FriendsLogic.firstNew(l, 40))
        assertEquals("", FriendsLogic.firstNew(emptyList(), 3))
        assertEquals(2, FriendsLogic.newSince(l, "1"))
        assertEquals(0, FriendsLogic.newSince(l, "5"))
        assertEquals(0, FriendsLogic.newSince(l, "weg"))
    }

    @Test fun timesInTheList() {
        assertEquals("", FriendsLogic.rowTime(0, now, tz))
        assertEquals("18:00", FriendsLogic.rowTime(now, now, tz))
        assertEquals("00:00", FriendsLogic.rowTime(now - 18 * H, now, tz))
        assertEquals("Gestern", FriendsLogic.rowTime(now - 18 * H - 1, now, tz))
        assertEquals("So", FriendsLogic.rowTime(now - 48 * H, now, tz))
        assertEquals("15.12.", FriendsLogic.rowTime(now - 7 * 24 * H, now, tz))
        assertEquals("22.12.2025", FriendsLogic.rowTime(now - 365 * 24 * H, now, tz))
        assertEquals("Zuletzt gesehen: gestern", FriendsLogic.lastSeen(now - 24 * H, now, tz))
        assertEquals("Noch nicht gesehen", FriendsLogic.lastSeen(0, now, tz))
        assertEquals("Heute", FriendsLogic.dayLine(now, now, tz))
        assertEquals("So, 20.12.", FriendsLogic.dayLine(now - 48 * H, now, tz))
    }

    @Test fun people() {
        assertEquals("L", FriendsLogic.initial(" lea"))
        assertEquals("?", FriendsLogic.initial("  "))
        assertEquals("\uD83D\uDE00", FriendsLogic.initial("\uD83D\uDE00Lea"))
        assertEquals("Lea, Max und Jona", FriendsLogic.names(listOf("Lea", "Max", "Jona")))
        assertEquals(8, FriendsLogic.COLOURS.distinct().size)
        assertEquals("Online · in „Analysis“", FriendsLogic.presence(friend("Lea", true, "Analysis"), now, tz))
        assertEquals("Blockiert", FriendsLogic.presence(friend("Lea", true, blocked = true), now, tz))
        // The strongest doubt is the one said.
        assertEquals("in_doubt", FriendsLogic.doubt(friend("Lea", odd = true, inDoubt = true, doubtsUs = true)))
        assertEquals("odd", FriendsLogic.doubt(friend("Lea", odd = true, doubtsUs = true)))
        assertEquals("doubts_us", FriendsLogic.doubt(friend("Lea", doubtsUs = true)))
        assertNull(FriendsLogic.doubt(friend("Lea")))
    }

    @Test fun typing() {
        fun t(n: String, l: String = "") = FriendsLogic.Typist(n, n, l, 0)
        assertNull(FriendsLogic.typing(emptyList(), false))
        assertEquals("schreibt gerade …", FriendsLogic.typing(listOf(t("Lea")), false))
        assertEquals("schreibt gerade auf Seite 4", FriendsLogic.typing(listOf(t("Lea", "Seite 4")), false))
        assertEquals("Lea schreibt gerade …", FriendsLogic.typing(listOf(t("Lea")), true))
        assertEquals("Lea und Max schreiben gerade …", FriendsLogic.typing(listOf(t("Lea"), t("Max")), true))
    }

    @Test fun nothingWithoutFriends() {
        val none = testOverview(ready = false)
        assertFalse(FriendsLogic.any(null)); assertFalse(FriendsLogic.any(none)); assertFalse(FriendsLogic.any(testOverview()))
        assertEquals("Noch keine" to false, FriendsLogic.lamp(null))
        assertEquals("Noch keine" to false, FriendsLogic.lamp(testOverview()))
        assertTrue(FriendsLogic.targets(none).isEmpty())
        assertTrue(FriendsLogic.empty(testOverview()))
        // Only invited to a group: not yet in it.
        assertFalse(FriendsLogic.any(testOverview(groups = listOf(testGroup("g", "Lerngruppe", invited = "Lea")))))
    }

    @Test fun lamp() {
        assertEquals("Niemand" to false, FriendsLogic.lamp(testOverview(friends = listOf(friend("Lea")))))
        assertEquals("1 von 2" to true, FriendsLogic.lamp(testOverview(friends = listOf(friend("Lea", true), friend("Max"), friend("Tim", true, blocked = true)))))
        assertEquals("Aus" to false, FriendsLogic.lamp(testOverview(friends = listOf(friend("Lea", true)), on = false)))
    }

    @Test fun theList() {
        val o = testOverview(
            friends = listOf(friend("Lea", true, "Analysis"), friend("Max", seen = now - 24 * H), friend("Ada", true), friend("Tim", inDoubt = true)),
            groups = listOf(testGroup("cG", "Lerngruppe", listOf(testMember("me", "Ich", true), testMember("pLea", "Lea", online = true)))),
            chats = listOf(testChat("cG", "Lerngruppe", true, msg("1", now, "Bis gleich", chat = "cG"), 2), testChat("cLea", "Lea", false, msg("2", now - H, "Hi", mine = true, stage = FriendStage.HERE), 0)))
        val r = FriendsLogic.rows(o, emptyMap(), now, words, tz)
        // Conversations as the engine orders them, then the others: who is online first.
        assertEquals(listOf("Lerngruppe", "Lea", "Ada", "Max", "Tim"), r.map { it.title })
        assertEquals("Lea: Bis gleich", r[0].line); assertEquals(2, r[0].unread); assertNull(r[0].online); assertEquals(2, r[0].members)
        // What still waits says so instead of the words.
        assertEquals("Unterwegs", r[1].line); assertEquals("17:00", r[1].time)
        assertEquals("Online", r[2].line)
        assertEquals("Zuletzt gesehen: gestern", r[3].line)
        assertTrue(r[4].warn); assertEquals("Zweifel in_doubt", r[4].line)
        val typing = FriendsLogic.rows(o, mapOf("cLea" to listOf(FriendsLogic.Typist("pLea", "Lea", "", now + 1))), now, words, tz)[1]
        assertTrue(typing.typing); assertEquals("schreibt gerade …", typing.line)
        // Arrived: the words again.
        val got = FriendsLogic.rows(o.copy(chats = listOf(testChat("cLea", "Lea", false, msg("2", now, "Hi", mine = true, stage = FriendStage.READ), 0))), emptyMap(), now, words, tz)
        assertEquals("Du: Hi", got[0].line)
    }

    @Test fun requestsAndInvitations() {
        fun q(asked: Boolean = false, w: Boolean = false, me: Boolean = false, there: Boolean = false, again: Boolean = false) = testRequest(asked, if (w) listOf("a", "b", "c", "d") else emptyList(), me, there, again)
        assertEquals("Lea möchte dich hinzufügen", FriendsLogic.requestLine(q()))
        assertEquals("Anfrage an Lea ist unterwegs", FriendsLogic.requestLine(q(asked = true)))
        assertEquals("Stimmen die Wörter?", FriendsLogic.requestLine(q(asked = true, w = true)))
        assertEquals("Warte auf Lea …", FriendsLogic.requestLine(q(asked = true, w = true, me = true)))
        assertEquals("Lea möchte die vier Wörter noch einmal vergleichen.", FriendsLogic.requestLine(q(again = true)))
        val o = testOverview(requests = listOf(q(asked = true), q()), groups = listOf(testGroup("a", "A", invited = "Lea"), testGroup("b", "B")))
        assertFalse(FriendsLogic.requests(o)[0].asked)
        assertEquals(listOf("a"), FriendsLogic.invitations(o).map { it.chat })
        // An invitation is no row of its own in the list.
        assertEquals(listOf("B"), FriendsLogic.rows(o, emptyMap(), now, words, tz).map { it.title })
    }

    @Test fun targetsForSending() {
        val o = testOverview(friends = listOf(friend("Lea"), friend("Tim", blocked = true), friend("Udo", inDoubt = true), friend("Max", r = rules(write = false))),
            groups = listOf(testGroup("cG", "G"), testGroup("cX", "X", invited = "Lea"), testGroup("cY", "Y", out = true)),
            chats = listOf(testChat("cMax", "Max", false, null, 0)))
        val t = FriendsLogic.targets(o)
        assertEquals(listOf("Max", "Lea", "G"), t.map { it.name })
        assertEquals("cMax", FriendsLogic.latest(o))
        assertEquals(listOf("Max"), FriendsLogic.onlyRead(t, true)); assertTrue(FriendsLogic.onlyRead(t, false).isEmpty())
    }

    @Test fun sharingANotebook() {
        val share = FriendShare("i", "nb", "Analysis", true, true, false)
        val o = testOverview(friends = listOf(friend("Lea", shares = listOf(share)), friend("Max", true, shares = listOf(share.copy(taken = false))), friend("Ada", true), friend("Tim")))
        val t = FriendsLogic.targets(o).associateBy { it.name }
        assertEquals("Schreibt mit", FriendsLogic.shareLine(t.getValue("Lea"), o, "nb"))
        assertEquals("Noch nicht angenommen", FriendsLogic.shareLine(t.getValue("Max"), o, "nb"))
        assertEquals("Online", FriendsLogic.shareLine(t.getValue("Ada"), o, "nb"))
        assertEquals("Kommt an, sobald online", FriendsLogic.shareLine(t.getValue("Tim"), o, "nb"))
        assertEquals("Kommt an, sobald online", FriendsLogic.shareLine(t.getValue("Lea"), o, "other"))
    }

    @Test fun aConversation() {
        val list = listOf(msg("1", now - 25 * H), msg("2", now - 25 * H + 60_000), msg("3", now - H, mine = true, stage = FriendStage.LATE), msg("4", now - H + 1000, mine = true, stage = FriendStage.READ), msg("5", now))
        val l = FriendsLogic.lines(list, false, now, tz)
        assertEquals(listOf("Gestern", null, "Heute", null, null), l.map { it.day })
        assertEquals(listOf(false, true, false, true, true), l.map { it.last })
        // The state: under the last own one, and wherever something isn't there yet.
        assertEquals(listOf(false, false, true, true, false), l.map { it.state })
        assertTrue(l.none { it.name })
        assertEquals(listOf(true, false, false, false, true), FriendsLogic.lines(list, true, now, tz).map { it.name })
        assertEquals("18:00 · bearbeitet · kam später an", FriendsLogic.under(msg("1", now, edited = true, late = true), tz))
        assertEquals("Von Hand · 18:00", FriendsLogic.under(msg("1", now, parts = listOf(FriendPart.Ink(emptyList(), 1f, 1f))), tz))
    }

    @Test fun pagesOfAConversation() {
        val a = msg("a", 1); val b = msg("b", 2); val c = msg("c", 3); val d = msg("d", 4)
        assertEquals(listOf("a", "b", "c"), FriendsLogic.merge(listOf(b, c), listOf(a, b), older = true).map { it.id })
        // The newest page again: what was deleted in it is gone, older ones stay.
        assertEquals(listOf("a", "b", "d"), FriendsLogic.merge(listOf(a, b, c), listOf(b, d), older = false).map { it.id })
        assertEquals(listOf("d"), FriendsLogic.merge(listOf(a), listOf(d), older = false).map { it.id })
        assertTrue(FriendsLogic.merge(listOf(a), emptyList(), older = false).isEmpty())
    }

    @Test fun askedBeforeShowing() {
        val pen = msg("1", now, parts = listOf(FriendPart.Pen("{}")))
        assertTrue(FriendsLogic.asks(pen, false, emptySet()))
        assertFalse(FriendsLogic.asks(pen, true, emptySet())); assertFalse(FriendsLogic.asks(pen, false, setOf("1")))
        assertFalse(FriendsLogic.asks(msg("2", now), false, emptySet()))
        assertFalse(FriendsLogic.asks(pen.copy(mine = true), false, emptySet()))
    }

    @Test fun writing() {
        assertNull(FriendsLogic.parts("  \n", emptyList()))
        assertEquals(listOf(FriendPart.Text("Hi")), FriendsLogic.parts(" Hi ", emptyList()))
        val pen = FriendPart.Pen("{}")
        assertEquals(listOf(pen, FriendPart.Text("neu")), FriendsLogic.edited(msg("1", now, parts = listOf(FriendPart.Text("alt"), pen)), "neu"))
        assertEquals(listOf<FriendPart>(pen), FriendsLogic.edited(msg("1", now, parts = listOf(FriendPart.Text("alt"), pen)), ""))
        assertTrue(FriendsLogic.editable(msg("1", now, mine = true)))
        assertFalse(FriendsLogic.editable(msg("1", now))); assertFalse(FriendsLogic.editable(msg("1", now, mine = true, note = true)))
    }

    @Test fun files() {
        fun f(what: String = "pdf", size: Long = 2_500_000, pages: Int = 3, st: FriendFileState = FriendFileState.HERE, done: Long = 0) = FriendFile("h", "a.pdf", size.toULong(), what, pages.toUInt(), st, done.toULong(), "")
        assertEquals("PDF · 3 Seiten · 2,5 MB", FriendsLogic.fileFacts(f()))
        assertEquals("999 B", FriendsLogic.fileFacts(f("file", 999, 0)))
        assertNull(FriendsLogic.progress(f())); assertEquals(0.5f, FriendsLogic.progress(f(size = 10, st = FriendFileState.COMING, done = 5))!!, 0.001f)
        assertNull(FriendsLogic.progress(f(size = 0, st = FriendFileState.COMING)))
        assertTrue(FriendsLogic.fetchable(FriendFileState.OFFERED)); assertFalse(FriendsLogic.fetchable(FriendFileState.HERE))
        assertEquals("notebook", FriendsLogic.kindOf("Analysis.n0te", "application/octet-stream")); assertEquals("picture", FriendsLogic.kindOf("x", "image/png"))
        // A name from someone else can't leave its folder or hide.
        assertEquals("passwd", FriendsLogic.safeName("../../etc/passwd")); assertEquals("x.pdf", FriendsLogic.safeName("C:\\a\\.x.pdf"))
        assertEquals("Datei", FriendsLogic.safeName("..")); assertEquals("Datei", FriendsLogic.safeName("a/"))
        FriendsLogic.safeName("a".repeat(300) + ".pdf").let { assertEquals(80, it.length); assertTrue(it.endsWith(".pdf")) }
    }

    @Test fun pens() {
        val p = FfiPen("FOUNTAIN", 0x112233u, 1.4f, 2u)
        assertEquals(p, FriendsLogic.pen(FriendsLogic.penJson(p)))
        assertEquals("Füller 1,4", FriendsLogic.penName(p))
        assertNull(FriendsLogic.pen("{\"kind\":\"HAMMER\",\"color\":1,\"width\":1}")); assertNull(FriendsLogic.pen("")); assertNull(FriendsLogic.pen("x".repeat(5_000)))
        FriendsLogic.pen("{\"kind\":\"PENCIL\",\"color\":4294967295,\"width\":1e9,\"dash\":77}")!!.let { assertEquals(14f, it.width, 0f); assertEquals(3, it.dash.toInt()); assertEquals(0xFFFFFFu, it.color) }
    }

    @Test fun handwriting() {
        assertNull(FriendsLogic.ink(emptyList()))
        val i = FriendsLogic.ink(listOf(FriendsLogic.PadStroke(0xFF112233.toInt(), 2f, 0.5f, 0, floatArrayOf(100f, 50f, 0.5f, 0f, 120f, 60f, 0.7f, 8f))))!!
        // Moved to its own box with a margin (6 + half the width).
        assertEquals(34f, i.w, 0.01f); assertEquals(24f, i.h, 0.01f)
        val b = ByteBuffer.wrap(i.strokes[0].samples).order(ByteOrder.LITTLE_ENDIAN)
        assertEquals(32, i.strokes[0].samples.size); assertEquals(7f, b.getFloat(0), 0.01f); assertEquals(7f, b.getFloat(4), 0.01f); assertEquals(0.5f, b.getFloat(8), 0.01f); assertEquals(27f, b.getFloat(16), 0.01f)
        assertTrue(FriendsLogic.drawable(i)); assertFalse(FriendsLogic.drawable(FriendPart.Ink(emptyList(), Float.NaN, 5f))); assertFalse(FriendsLogic.drawable(FriendPart.Ink(emptyList(), 1e9f, 5f)))
    }

    @Test fun notesOnAPage() {
        val w = 595f; val h = 842f
        assertEquals(100f to 200f, FriendsLogic.notePlace(listOf(100f, 200f), w, h, 0))
        // Never off the page, whatever the message says.
        assertEquals(w - FriendsLogic.NOTE_W to h - FriendsLogic.NOTE_H, FriendsLogic.notePlace(listOf(9e9f, 9e9f), w, h, 0))
        assertEquals(0f to 0f, FriendsLogic.notePlace(listOf(-5f, -5f), w, h, 0))
        assertTrue(FriendsLogic.notePlace(listOf(Float.NaN, Float.NaN), w, h, 0).let { it.first.isFinite() && it.second.isFinite() })
        val col = (0..2).map { FriendsLogic.notePlace(emptyList(), w, h, it).second }
        assertTrue(col[1] - col[0] >= FriendsLogic.NOTE_H && col[2] - col[1] >= FriendsLogic.NOTE_H)
        assertEquals(-3f to 7f, FriendsLogic.notePlace(listOf(-3f, 7f), 0f, 0f, 0))
        // Several at one spot, also at the foot of the page and on a board: each one can be seen and hit.
        for ((at, pw, ph) in listOf(Triple(listOf(100f, 200f), w, h), Triple(listOf(9e9f, 9e9f), w, h), Triple(listOf(0f, 0f), 0f, 0f), Triple(emptyList(), w, h))) {
            val all = FriendsLogic.notePlaces(List(12) { at }, pw, ph)
            assertEquals("$at", 12, all.size)
            for (i in all.indices) for (j in 0 until i) assertTrue("$at $i $j ${all[i]} ${all[j]}", kotlin.math.abs(all[i].first - all[j].first) >= 24f || kotlin.math.abs(all[i].second - all[j].second) >= 30f)
            if (pw > 0f) assertTrue(all.all { it.first in 0f..(pw - FriendsLogic.NOTE_W) && it.second in 0f..(ph - FriendsLogic.NOTE_H) })
        }
        assertEquals(listOf(100f to 200f, 300f to 200f), FriendsLogic.notePlaces(listOf(listOf(100f, 200f), listOf(300f, 200f)), w, h))
        assertTrue(listOf("a", "b", "xyz").all { kotlin.math.abs(FriendsLogic.lean(it)) <= 2.5f })
        val n = msg("1", now, note = true)
        assertEquals(1, FriendsLogic.open(listOf(n, n.copy(done = true), n.copy(deleted = true), msg("2", now))).size)
    }

    @Test fun questionsAtASpot() {
        fun place(at: List<Float>, sheet: String = "s") = FriendPart.Place(notebook = "nb", sheet = sheet, at = at, title = "Analysis", label = "Seite 4", picture = ByteArray(0), here = true)
        val q = msg("1", now, parts = listOf(place(listOf(1f, 2f)), FriendPart.Text("Warum?")))
        assertEquals(1, FriendsLogic.questions(listOf(q), "nb", "s").size)
        assertEquals(0, FriendsLogic.questions(listOf(q), "nb", "t").size)
        assertEquals(0, FriendsLogic.questions(listOf(q.copy(mine = true), msg("2", now, parts = listOf(place(emptyList()), FriendPart.Text("Seite"))), msg("3", now, parts = listOf(place(listOf(1f, 2f))))), "nb", "s").size)
    }

    @Test fun groups() {
        val g = testGroup("g", "G", listOf(testMember("me", "Ich", true, online = true), testMember("pLea", "Lea", online = true), testMember("pMax", "Max")), founder = "me")
        assertTrue(FriendsLogic.leads(g)); assertEquals("Ich", FriendsLogic.founderName(g))
        assertEquals("du · leitet", FriendsLogic.memberLine(g.members[0], "me"))
        assertEquals("3 Personen, 1 online", FriendsLogic.people(g))
        assertEquals(listOf("Lea") to listOf("Max"), FriendsLogic.study(g).let { (a, b) -> a.map { it.name } to b })
    }

    @Test fun ways() {
        assertEquals("nos.lol", FriendsLogic.relayName("wss://nos.lol/"))
        assertEquals(listOf("wss://a", "wss://b"), FriendsLogic.relayLines(" wss://a\n\nwss://b \nwss://a"))
        assertEquals("Gleiches WLAN", FriendsLogic.line("wifi")); assertEquals("Nicht verbunden", FriendsLogic.line(""))
    }

    @Test fun notifications() {
        val m = testNews()
        assertEquals(FriendsLogic.Notice("m:cLea", "Lea", "Hi", chat = "cLea"), FriendsLogic.notice(m, emptySet(), words))
        assertNull(FriendsLogic.notice(m, setOf("cLea"), words)); assertNull(FriendsLogic.notice(m.copy(quiet = true), emptySet(), words))
        assertEquals("Lea in Lerngruppe", FriendsLogic.notice(m.copy(title = "Lerngruppe"), emptySet(), words)!!.title)
        assertEquals("Lea möchte dir etwas schicken", FriendsLogic.notice(m.copy(ask = true), emptySet(), words)!!.text)
        assertEquals("nb" to "s", FriendsLogic.notice(m.copy(notebook = "nb", sheet = "s"), emptySet(), words)!!.page)
        assertNull(FriendsLogic.notice(FriendsNews.Changed, emptySet(), words))
        assertEquals("Lea: Hi", FriendsLogic.toast(FriendsLogic.Notice("", "Lea", "Hi"))); assertEquals("An Lea: Unterwegs", FriendsLogic.sentToast("Lea", "Unterwegs"))
    }

    @Test fun studyRoom() {
        val t = StudyRoom.Timer(true, now + 90_500, 0, 1500)
        assertEquals("1:31", StudyRoom.face(StudyRoom.seconds(t, now))); assertFalse(StudyRoom.over(t, now)); assertTrue(StudyRoom.over(t, now + 91_000))
        assertEquals("25:00", StudyRoom.face(StudyRoom.seconds(StudyRoom.Timer(false, 0, 1500, 1500), now))); assertEquals("1:00:00", StudyRoom.face(3600))
        // Never started: not "over".
        assertFalse(StudyRoom.over(StudyRoom.Timer(false, 0, 0, 0), now))
        val a = StudyRoom.Task("1", "Aufgabe 2", "pLea", "Lea", false)
        assertEquals("Aufgabe 2 · Lea", StudyRoom.chip(a)); assertEquals("Aufgabe 2 · frei", StudyRoom.chip(a.copy(person = "", name = ""))); assertEquals("Aufgabe 2", StudyRoom.chip(a.copy(done = true)))
    }

    @Test fun a_former_friends_conversation_stays_to_be_read() {
        val c = testChat("cMax", "Max", false, msg("1", now, mine = true, stage = FriendStage.HERE, chat = "cMax"), 0, former = "pMax")
        val r = FriendsLogic.rows(testOverview(chats = listOf(c)), emptyMap(), now, words, tz).single()
        // Never "unterwegs": nothing goes there any more.
        assertTrue(r.former); assertEquals("Max", r.title); assertEquals("Du: Hallo", r.line)
        assertEquals(FriendsLogic.READ_ONLY, FriendsLogic.rows(testOverview(chats = listOf(c.copy(last = null))), emptyMap(), now, words, tz).single().line)
        // Friends again: an ordinary row.
        assertFalse(FriendsLogic.rows(testOverview(friends = listOf(friend("Max")), chats = listOf(c.copy(former = "", person = "pMax"))), emptyMap(), now, words, tz).single().former)
    }

    private fun own(d: FriendsDevice) = FriendsLogic.own(d)
    private fun asked(vararg ids: String) = FriendsLogic.Question(ids.map { FriendsLogic.Own(it, it) })
    @Test fun which_devices_are_mine() {
        val here = testDevice("a", here = true); val old = testDevice("b", brings = listOf("a", "b", "c", "weg")); val c = testDevice("c", added = now - 48 * H)
        val o = testOverview(devices = listOf(here, old, c))
        // This device is never in question, nor the lost one itself, nor one that is gone already.
        assertEquals(listOf(own(c)), FriendsLogic.brought(o, old)); assertTrue(FriendsLogic.brought(o, c).isEmpty())
        // Nothing ticked: only this device.
        val all = listOf(here, old, c).map { own(it) }
        assertEquals(listOf("a"), FriendsLogic.Question(all).mine(emptySet())); assertEquals(listOf("a", "c"), FriendsLogic.Question(all).mine(setOf("c", "x")))
        assertEquals(emptyList<String>(), FriendsLogic.Question(listOf(own(c))).mine(emptySet()))
        assertEquals("Dieses Gerät", FriendsLogic.deviceLine(own(here), now, tz)); assertEquals("Hinzugefügt am 20.12.", FriendsLogic.deviceLine(own(c), now, tz)); assertEquals("", FriendsLogic.deviceLine(own(old), now, tz))
        assertEquals("Zweifel own", FriendsLogic.notice(FriendsNews.DevicesUnclear, emptySet(), words)!!.title)
    }

    @Test fun a_device_removed_already_is_kept_only_when_ticked_by_hand() {
        val lost = testDevice("b", brings = listOf("c", "x"), off = listOf("x", "c"))
        val o = testOverview(devices = listOf(testDevice("a", here = true), lost, testDevice("c")))
        val asked = FriendsLogic.brought(o, lost); val off = FriendsLogic.broughtOff(o, lost)
        assertEquals(listOf("c"), asked.map { it.id }); assertEquals(listOf("x"), off.map { it.id })
        assertEquals(emptyList<String>(), FriendsLogic.Question(asked + off).mine(emptySet())); assertEquals(listOf("c"), FriendsLogic.Question(asked + off).mine(setOf("c")))
        assertEquals(listOf("x"), FriendsLogic.Question(asked + off).mine(setOf("x")))
        // Who was shown and not ticked is named as well; both together are all that was asked about.
        assertEquals(listOf("c"), FriendsLogic.Question(asked + off).others(setOf("x"))); assertEquals(emptyList<String>(), FriendsLogic.Question(listOf(FriendsLogic.Own("a", "A", here = true))).others(emptySet()))
        // It isn't let go unasked, not even when only such devices came with it.
        assertTrue(FriendsLogic.unasked(o, "b", asked("c"))); assertFalse(FriendsLogic.unasked(o, "b", FriendsLogic.lost(o, lost)))
        assertTrue(FriendsLogic.unasked(testOverview(devices = listOf(testDevice("b", off = listOf("x")))), "b", null))
    }

    @Test fun what_was_shown_is_what_is_handed_over() {
        val lost = testDevice("b", brings = listOf("c"), off = listOf("x"))
        var o = testOverview(devices = listOf(testDevice("a", here = true), lost, testDevice("c")))
        val q = FriendsLogic.lost(o, lost)
        // Apart, and nothing ticked beforehand.
        assertEquals(listOf("c"), q.devices.map { it.id }); assertEquals(listOf("x"), q.off.map { it.id }); assertTrue(q.all.none { q.on(it, emptySet()) })
        // Another one turns up while it is open: the answer still names exactly what was on the screen, and it is asked again.
        o = testOverview(devices = listOf(testDevice("a", here = true), lost.copy(brings = listOf("c", "d")), testDevice("c"), testDevice("d")))
        assertEquals(listOf("c"), q.mine(setOf("c"))); assertEquals(listOf("x"), q.others(setOf("c")))
        for (t in listOf(emptySet(), setOf("x"), setOf("c", "x"), setOf("d"))) assertEquals(setOf("c", "x"), (q.mine(t) + q.others(t)).toSet())
        assertTrue(FriendsLogic.unasked(o, "b", q))
    }

    @Test fun a_question_that_comes_back_changed_rests_a_second() {
        val a = FriendsLogic.Own("a", "A"); val b = FriendsLogic.Own("b", "B")
        val q = FriendsLogic.Question(listOf(a)); val more = FriendsLogic.Question(listOf(a, b)); val h = FriendsLogic.Hold()
        // Opened on purpose: no wait. Shown again unchanged: none either.
        h.show(q, 5000); h.tick("a", true); h.show(q, 5010); assertEquals(listOf("a") to emptyList<String>(), h.answer(q, 5010))
        // Back with one more: the double tap's second half decides nothing, neither for the new list nor for the old one.
        h.show(more, 5200); assertEquals(null, h.answer(more, 5300)); assertEquals(null, h.answer(q, 5300)); assertEquals(null, h.answer(more, 6199))
        assertEquals(null, h.answer(q, 9000)); assertEquals(listOf("a") to listOf("b"), h.answer(more, 6200))
    }

    @Test fun the_question_that_follows_the_plain_one_rests_too() {
        // "Entfernen?" was tapped, and a device had turned up: its double tap would answer with nothing ticked, everything gone for good.
        val lost = testDevice("b"); val now = testOverview(devices = listOf(lost.copy(brings = listOf("c")), testDevice("c")))
        assertFalse(FriendsLogic.unasked(testOverview(devices = listOf(lost)), "b", null)); assertTrue(FriendsLogic.unasked(now, "b", null))
        val q = FriendsLogic.lost(now, now.me.devices.first()); val h = FriendsLogic.Hold(after = true)
        h.show(q, 5000); assertEquals(null, h.answer(q, 5000)); assertEquals(null, h.answer(q, 5999)); assertEquals(1L, h.left(5999))
        assertEquals(emptyList<String>() to listOf("c"), h.answer(q, 6000))
        // Drawn again unchanged it doesn't start over.
        h.show(q, 6500); assertEquals(0L, h.left(6500))
    }

    @Test fun a_device_taken_off_meanwhile_is_another_question_and_loses_its_tick() {
        val here = testDevice("a", here = true)
        val before = testOverview(devices = listOf(here, testDevice("b", brings = listOf("c", "d")), testDevice("c"), testDevice("d")))
        val after = testOverview(devices = listOf(here, testDevice("b", brings = listOf("c", "d"), off = listOf("c")), testDevice("d")))
        val q = FriendsLogic.lost(before, before.me.devices[1]); val r = FriendsLogic.lost(after, after.me.devices[1])
        // The same ids, but c is off now: asked again, and back the other way as well.
        assertEquals(q.all.map { it.id }.toSet(), r.all.map { it.id }.toSet())
        assertFalse(FriendsLogic.unasked(before, "b", q)); assertTrue(FriendsLogic.unasked(after, "b", q)); assertTrue(FriendsLogic.unasked(before, "b", r))
        val h = FriendsLogic.Hold(); h.show(q, 0); h.tick("c", true); h.tick("d", true); h.show(r, 10)
        assertEquals(setOf("d"), h.ticked); assertEquals(listOf("d") to listOf("c"), h.answer(r, 1010))
        // Who isn't asked about for a while and comes back isn't ticked either.
        h.show(FriendsLogic.Question(emptyList(), r.off), 2000); h.show(r, 3000); assertEquals(emptySet<String>(), h.ticked)
        // "Welche davon gehören dir?": one that another own device took off meanwhile rests, and is asked about anew.
        val all = FriendsLogic.allOwn(before)
        val rests = testOverview(devices = listOf(here, testDevice("b"), testDevice("d")), paused = listOf(FriendsPausedDevice("c", "Gerät c", "Handy")))
        assertFalse(FriendsLogic.another(before, all)); assertTrue(FriendsLogic.another(rests, all))
        val k = FriendsLogic.Hold(); k.show(FriendsLogic.Question(all), 0); k.tick("c", true); k.tick("d", true); k.show(FriendsLogic.Question(FriendsLogic.allOwn(rests)), 10)
        assertEquals(setOf("d"), k.ticked)
    }

    @Test fun the_question_names_every_own_device() {
        val p = FriendsPausedDevice("p", "ThinkPad", "Handy")
        val o = testOverview(devices = listOf(testDevice("b"), testDevice("a", here = true)), unclear = listOf(testDevice("b"), testDevice("u")), paused = listOf(p, FriendsPausedDevice("q", "", "")))
        // Who isn't in the answer goes for good: the list, the ones in question and the resting ones, each once.
        assertEquals(listOf("a", "b", "u", "p", "q"), FriendsLogic.allOwn(o).map { it.id }); assertEquals("Unbekanntes Gerät", FriendsLogic.allOwn(o).last().name)
        assertTrue(FriendsLogic.rests(o, "ThinkPad")); assertFalse(FriendsLogic.rests(o, "Gerät b")); assertFalse(FriendsLogic.rests(null, "ThinkPad"))
        assertEquals("ThinkPad ruht", FriendsLogic.notice(FriendsNews.Paused("ThinkPad", "Handy"), emptySet(), words)!!.title)
        assertEquals("Mit ThinkPad", FriendsLogic.notice(FriendsNews.WentWith("ThinkPad", listOf("Uhr")), emptySet(), words)!!.title)
val lets = testOverview(devices = listOf(testDevice("b", brings = listOf("c")), testDevice("c")))
        assertEquals("b", FriendsLogic.letIn(lets, "nb")?.id); assertEquals(null, FriendsLogic.letIn(lets, "nc")); assertEquals(null, FriendsLogic.letIn(null, "nb"))
        // One more since the question came: it is asked again.
        val asked = FriendsLogic.allOwn(o)
        assertFalse(FriendsLogic.another(o, asked)); assertTrue(FriendsLogic.another(o, asked.drop(1))); assertFalse(FriendsLogic.another(lets, asked + FriendsLogic.allOwn(lets)))
    }

    @Test fun friends_that_cant_be_read_are_not_nobody() {
        val o = testOverview()
        assertTrue(FriendsLogic.nobody(o)); assertFalse(FriendsLogic.unread(o))
        for (t in listOf("old", "newer", "key", "disk")) { assertFalse(FriendsLogic.nobody(o.copy(trouble = t))); assertTrue(FriendsLogic.unread(o.copy(trouble = t))) }
    }

    @Test fun only_a_lost_key_or_a_test_version_starts_anew() {
        assertTrue(FriendsLogic.anew("key")); assertTrue(FriendsLogic.anew("old"))
        listOf("newer", "newer_own", "busy", "disk", "stopped", "", "neu").forEach { assertFalse(it, FriendsLogic.anew(it)) }
    }

    @Test fun invited_members_and_the_groups_study() {
        val m = testMember("pMax", "Max", waiting = true)
        assertEquals("eingeladen", FriendsLogic.memberLine(m, "pLea"))
        assertEquals(FriendsLogic.GROUP_COLOUR, FriendsLogic.faceColour(0)); assertEquals(0xFF3A86FF.toInt(), FriendsLogic.faceColour(0xFF3A86FF.toInt()))
        val g = testGroup("g", "Mathe", listOf(testMember("me", "Ich", me = true), testMember("pLea", "Lea", online = true), m))
        assertEquals(listOf("Lea") to emptyList<String>(), FriendsLogic.study(g).let { (a, b) -> a.map { it.name } to b })
        assertNull(FriendsLogic.room(g))
        val s = FriendsStudy(FriendsTimer(true, (now + 1000).toULong(), 0u, 1500u, "Lea"), listOf(FriendsTask("1", "Lesen", "", "", true, "Lea")))
        assertEquals(StudyRoom(StudyRoom.Timer(true, now + 1000, 0, 1500, "Lea"), listOf(StudyRoom.Task("1", "Lesen", "", "", true, "Lea"))), FriendsLogic.room(g.copy(study = s)))
    }

    @Test fun a_device_that_turned_up_meanwhile_is_asked_about() {
        val here = testDevice("a", here = true); val c = testDevice("c")
        fun o(vararg brings: String) = testOverview(devices = listOf(here, testDevice("b", brings = brings.toList()), c, testDevice("d")))
        assertFalse(FriendsLogic.unasked(o(), "b", null)); assertTrue(FriendsLogic.unasked(o("c"), "b", null))
        assertFalse(FriendsLogic.unasked(o("c"), "b", asked("c"))); assertTrue(FriendsLogic.unasked(o("c", "d"), "b", asked("c")))
        // Gone meanwhile: nothing to ask. Off already ("weg"): not in the list, and never handed over by itself.
        assertFalse(FriendsLogic.unasked(o("c"), "z", null)); assertFalse(FriendsLogic.unasked(o("weg"), "b", null))
        assertEquals("Unbekanntes Gerät", FriendsLogic.deviceName(" "))
    }

    @Test fun who_is_only_invited_is_not_counted() {
        val g = testGroup("g", "Mathe", listOf(testMember("me", "Ich", me = true), testMember("pLea", "Lea", online = true), testMember("pMax", "Max", waiting = true)))
        assertEquals("2 Personen, 1 online", FriendsLogic.people(g)); assertEquals("2 Personen", FriendsLogic.persons(g))
    }
}
