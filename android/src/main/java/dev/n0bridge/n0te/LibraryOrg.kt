package dev.n0bridge.n0te

/**
 * How the library is organised, without any screen: folders nest with "/" ("Uni/WS26"), tags
 * are names with a colour of their own, notebooks can be pinned. The same rules as the laptop.
 */
object LibraryOrg {
    /** Where the library looks: everything, the pinned ones, a folder, a tag. */
    sealed class Place {
        /** The start: recently opened, pinned, the folders, what is in none. */
        object Home : Place()
        object All : Place()
        object Pinned : Place()
        data class Folder(val path: String) : Place()
        data class Tag(val name: String) : Place()
        /** Notebooks others shared with us (joined as a guest): whose, whether one can join now. */
        object Shared : Place()
    }

    /** A folder in the sidebar: its path, name, depth, how many notebooks (with its subfolders'), whether it has subfolders. */
    data class Node(val path: String, val name: String, val depth: Int, val count: Int, val hasChildren: Boolean)

    /** The tag colours (the pen's inks and a few more), the same on the laptop. */
    val TAG_COLORS = longArrayOf(0xFF1E5BD8, 0xFFD71921, 0xFF138A47, 0xFFE08A00, 0xFF7B3FD0, 0xFF0AA4B8, 0xFF8C6239, 0xFFAD1457)

    /** A tag's colour: always the same for the same name (ignoring case). */
    fun tagColor(tag: String): Long = TAG_COLORS[tag.lowercase().sumOf { it.code } % TAG_COLORS.size]

    fun parent(path: String) = path.substringBeforeLast('/', "")
    fun name(path: String) = path.substringAfterLast('/')

    /** A folder path tidied: parts trimmed, empty ones left out (like the core). */
    fun clean(path: String) = path.split('/').map { it.trim() }.filter { it.isNotEmpty() }.joinToString("/")

    /**
     * Where folder [path] goes when it is named [typed] (a "/" in it doesn't nest); null when
     * nothing changes: the same name, or none typed (it keeps its own, it isn't merged into its
     * parent).
     */
    fun renamedTo(path: String, typed: String): String? {
        val name = typed.replace("/", " ").trim()
        if (name.isEmpty()) return null
        val to = clean(parent(path) + "/" + name)
        return to.takeIf { it.isNotEmpty() && it != path }
    }

    /** Below this window width (dp) the library's sidebar is folded away (☰ brings it out): a tablet held upright too, the notebooks get its room. */
    const val NARROW_DP = 840
    /** Below this it is a phone's width. */
    const val PHONE_DP = 600

    /** A window's width in dp as the text sees it: larger letters leave less room. */
    fun room(widthDp: Int, fontScale: Float): Int = (widthDp / fontScale.coerceAtLeast(1f)).toInt()

    /** Do the library's buttons fit on one line with the mark? Else they get a line of their own: none wraps alone. */
    fun oneLine(room: Int, laptop: Boolean, update: Boolean): Boolean = room >= 680 + (if (laptop) 200 else 0) + (if (update) 230 else 0)

    /**
     * The drop target under [at]; with the sidebar lying over the notebooks ([side]: how wide it
     * is) only its own rows count on it, not the tiles hidden behind.
     */
    fun targetAt(targets: Map<String, androidx.compose.ui.geometry.Rect>, at: androidx.compose.ui.geometry.Offset, side: Float?): String? {
        fun ofSide(k: String) = k == "pin" || k == "top" || k.startsWith("folder:") || k.startsWith("tag:")
        return targets.entries.firstOrNull { (k, r) -> r.contains(at) && (side == null || ofSide(k) == at.x < side) }?.key
    }

    /** Every folder (with the ones above it) of [folders] and [extra] (made but still empty), sorted. */
    fun allFolders(folders: Collection<String>, extra: Collection<String> = emptyList()): List<String> {
        val out = sortedSetOf(compareBy<String>({ it.lowercase() }, { it }))
        for (f in folders + extra) {
            var p = clean(f)
            while (p.isNotEmpty()) { out += p; p = parent(p) }
        }
        return out.toList()
    }

    /**
     * The folder tree for the sidebar: depth first, children under their parent, sorted by name;
     * [collapsed] folders' children left out. Counts include the subfolders.
     */
    fun tree(folders: Collection<String>, extra: Collection<String> = emptyList(), collapsed: Set<String> = emptySet()): List<Node> {
        val all = allFolders(folders, extra)
        val notebooks = folders.map { clean(it) }
        fun count(p: String) = notebooks.count { it == p || it.startsWith("$p/") }
        val out = ArrayList<Node>()
        fun walk(parent: String, depth: Int) {
            val kids = all.filter { parent(it) == parent }.sortedWith(compareBy({ name(it).lowercase() }, { it }))
            for (k in kids) {
                val sub = all.any { parent(it) == k }
                out += Node(k, name(k), depth, count(k), sub)
                if (k !in collapsed) walk(k, depth + 1)
            }
        }
        walk("", 0)
        return out
    }

    /** A notebook's folder after folder [old] is renamed [new] (null: not in it). Its subfolders go along. */
    fun renamed(folder: String, old: String, new: String): String? = when {
        folder == old -> clean(new)
        folder.startsWith("$old/") -> clean(new + folder.removePrefix(old))
        else -> null
    }

    /** A notebook's folder after folder [path] is dissolved: everything in it one level up (null: not in it). */
    fun dissolved(folder: String, path: String): String? = when {
        folder == path -> parent(path)
        folder.startsWith("$path/") -> clean(parent(path) + "/" + folder.removePrefix("$path/"))
        else -> null
    }

    /**
     * The invite link in [text] ("Hier: n0te://invite/AbC…." from a chat, a link with "?…" or a
     * "/" behind it, an upper-case scheme), as the core reads it; null if there is none. The core
     * decodes everything after the prefix, so a full stop behind the link made it "beschädigt".
     */
    fun inviteIn(text: String?): String? =
        text?.let { INVITE.find(it) ?: WEB_INVITE.find(it) }?.let { "n0te://invite/" + it.groupValues[1] }
    private val INVITE = Regex("(?i)n0te://invite/([A-Za-z0-9_-]+)")
    /** The web form, clickable in every chat: https://discoveryfox.github.io/n0te/j#… (also j.html#, j/#). */
    private val WEB_INVITE = Regex("(?i)https://discoveryfox\\.github\\.io/n0te/j(?:\\.html|/)?#([A-Za-z0-9_-]+)")

    /** The notebooks picked after a tap on [id] (null: not picking). */
    fun toggled(picked: Set<String>?, id: String): Set<String>? = picked?.let { if (id in it) it - id else it + id }

    /** Folders made but still empty ([extra]) after folder [path] is dissolved: the ones inside one level up, none lost. */
    fun dissolvedFolders(extra: List<String>, path: String): List<String> =
        extra.map { dissolved(it, path) ?: it }.filter { it.isNotEmpty() }.distinct()

    /** When notebooks were opened last, from what the settings keep ("id:ms;id:ms"). */
    fun opened(stored: String): Map<String, Long> =
        stored.split(';').mapNotNull { p -> p.split(':').takeIf { it.size == 2 }?.let { (id, t) -> t.toLongOrNull()?.let { id to it } } }.toMap()

    /** The same with [id] opened at [at], kept to the [keep] latest. */
    fun openedNow(stored: String, id: String, at: Long, keep: Int = 40): String =
        (opened(stored) + (id to at)).entries.sortedByDescending { it.value }.take(keep).joinToString(";") { "${it.key}:${it.value}" }

    /** A notebook card's sync mark: which glyph, in the accent (somewhere it hasn't got to yet) or muted. */
    data class SyncMark(val glyph: Glyph, val accent: Boolean)

    /**
     * The mark for a notebook's sync verdict (the engine's sync_states): a check when it is on
     * every own device (and the cloud), arrows going round while it is on its way (muted) or not
     * there yet (accent); nothing without other devices or a cloud, or for a verdict unknown here.
     */
    fun syncMark(verdict: String): SyncMark? = when (verdict) {
        "synced" -> SyncMark(Glyph.SYNCED, accent = false)
        "syncing" -> SyncMark(Glyph.UNSYNCED, accent = false)
        "behind" -> SyncMark(Glyph.UNSYNCED, accent = true)
        else -> null
    }

    /**
     * The quiet line in a notebook's menu: where it is not yet ([behind]: device names), whether
     * the cloud still lacks some of it ([cloud] false), or that it is everywhere. Null: nothing
     * to say (no other device, no cloud).
     */
    fun syncLine(verdict: String, behind: List<String>, cloud: Boolean?): String? {
        if (verdict == "none") return null
        if (verdict == "synced") return if (cloud == true) "Auf allen Geräten und in der Cloud" else "Auf allen Geräten"
        val parts = ArrayList<String>()
        // Each name once (two devices called alike read as one).
        if (behind.isNotEmpty()) parts += (if (verdict == "syncing") "Wird übertragen: " else "Noch nicht auf: ") + behind.distinct().joinToString(", ")
        if (cloud == false) parts += "Cloud: noch nicht hochgeladen"
        return parts.joinToString(" · ").ifEmpty { null }
    }

    /** Lower case, umlauts spelled out ("Übung" finds "uebung"): how the searches compare. */
    fun plain(s: String) = s.lowercase().replace("ä", "ae").replace("ö", "oe").replace("ü", "ue").replace("ß", "ss")

    // --- 1.0: moving with "Rückgängig", what a drag would do --------------------------------------

    /** A notebook's folder, tags and pin before a change (to take it back). */
    data class Was(val id: String, val folder: String, val tags: List<String>, val pinned: Boolean)

    /** A toast: what was done, and what "Rückgängig" brings back (null: nothing to take back); [at] tells two alike apart. */
    data class Toast(val text: String, val before: List<Was>? = null, val at: Long = System.nanoTime())

    /** What a few notebooks are called in a sentence: „Analysis“, or "3 Notizbücher". */
    fun about(titles: List<String>): String = if (titles.size == 1) "„${titles[0]}“" else "${titles.size} Notizbücher"

    /** "„Analysis“ liegt in WS26" after a move to [to] ("": no folder; the board's words). */
    fun movedWords(what: String, many: Boolean, to: String): String = when {
        to.isEmpty() -> "$what ${if (many) "liegen" else "liegt"} in keinem Ordner"
        else -> "$what ${if (many) "liegen" else "liegt"} in ${name(to)}"
    }

    /** The folder a drop target puts notebooks into ("folder:", "tile:", "crumb:", "top"), else null. */
    fun folderOf(key: String): String? = when {
        key == "top" -> ""
        key.startsWith("folder:") -> key.removePrefix("folder:")
        key.startsWith("tile:") -> key.removePrefix("tile:")
        key.startsWith("crumb:") -> key.removePrefix("crumb:")
        else -> null
    }

    /** "Loslassen: „Analysis“ kommt in „Übungen“": what letting go over drop target [key] does. */
    fun dropWords(what: String, many: Boolean, key: String): String {
        val verb = { one: String, more: String -> if (many) more else one }
        val f = folderOf(key)
        return "Loslassen: $what " + when {
            key == "pin" -> verb("wird", "werden") + " angeheftet"
            key.startsWith("tag:") -> verb("bekommt", "bekommen") + " den Tag „${key.removePrefix("tag:")}“"
            key.startsWith("newfolder:") -> verb("kommt", "kommen") + " in einen neuen Ordner"
            f == null || f.isEmpty() -> verb("kommt", "kommen") + " in keinen Ordner"
            else -> verb("kommt", "kommen") + " in „${name(f)}“"
        }
    }

    /** How long a dragged notebook rests over a closed folder or a folder's tile before it opens (ms). */
    const val SPRING_MS = 700L

    /** Whether a notebook matches what was typed into the search (title, folder, tags; case and umlauts don't matter). */
    fun matches(title: String, folder: String, tags: List<String>, query: String): Boolean {
        val q = plain(query.trim())
        if (q.isEmpty()) return true
        return q.split(' ').filter { it.isNotEmpty() }.all { w -> plain(title).contains(w) || plain(folder).contains(w) || tags.any { plain(it).contains(w) } }
    }
}
