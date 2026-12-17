package dev.n0bridge.n0te

/**
 * "Daneben öffnen" (⧉), without any screen: where in the library its window looks (opened
 * lately, pinned, all, a folder, shared with me), which notebooks it shows there, which pages
 * of this notebook match the search, and which of the two places the choice goes to. n0te
 * Laptop and n0te Tablet do the same (split.rs, `beside`).
 */
object Beside {
    /** At most this many under "Zuletzt". */
    const val RECENT = 24

    /** A notebook as the window lists it. */
    data class Book(val id: String, val title: String, val cover: String, val folder: String, val pages: Int, val opened: Long,
                    val pinned: Boolean = false, val tags: List<String> = emptyList())

    /** Where in the library the window looks (its left column; chips in a narrow window). */
    sealed class Place {
        object Recent : Place()
        object Pinned : Place()
        object All : Place()
        data class Folder(val path: String) : Place()
        object Shared : Place()
    }

    /** One entry of the left column: the place, its name, how deep (folders), how many notebooks (-1: not shown). */
    data class Entry(val place: Place, val name: String, val depth: Int, val count: Int)

    /** The tabs: notebooks, pages of this one, a web page. */
    enum class Tab(val key: String, val label: String) {
        BOOKS("books", "Notizbücher"), PAGES("pages", "Seiten von hier"), WEB("web", "Webseite");

        companion object { fun of(key: String) = entries.firstOrNull { it.key == key } ?: BOOKS }
    }

    /**
     * The left column: Zuletzt, Angeheftet (when any are), Alle, the folder tree (counts with
     * the subfolders'), Geteilt mit mir (when any are). [shared]: the notebooks joined as a guest.
     */
    fun places(books: List<Book>, shared: Set<String>): List<Entry> {
        val out = ArrayList<Entry>()
        out += Entry(Place.Recent, "Zuletzt", 0, -1)
        books.count { it.pinned }.takeIf { it > 0 }?.let { out += Entry(Place.Pinned, "Angeheftet", 0, it) }
        out += Entry(Place.All, "Alle", 0, books.size)
        LibraryOrg.tree(books.map { it.folder }).forEach { n -> out += Entry(Place.Folder(n.path), n.name, n.depth, n.count) }
        books.count { it.id in shared }.takeIf { it > 0 }?.let { out += Entry(Place.Shared, "Geteilt mit mir", 0, it) }
        return out
    }

    /** Opened lately, newest first (none opened yet: all, by name, so the window is never empty for nothing). */
    private fun recent(books: List<Book>): List<Book> =
        books.filter { it.opened > 0 }.sortedByDescending { it.opened }.take(RECENT).ifEmpty { books.sortedWith(byName) }

    private val byName = compareBy<Book>({ it.title.lowercase() }, { it.id })

    /** In folder [path] or one inside it. */
    fun inFolder(folder: String, path: String): Boolean = LibraryOrg.clean(folder).let { it == path || it.startsWith("$path/") }

    /**
     * The notebooks shown at [place]; something typed searches the whole library (title, folder,
     * tags; the ones opened lately first). [hidden]: the notebooks already on screen.
     */
    fun shown(books: List<Book>, place: Place, query: String, shared: Set<String>, hidden: Set<String> = emptySet()): List<Book> {
        val all = books.filter { it.id !in hidden }
        if (query.isNotBlank()) return all.filter { LibraryOrg.matches(it.title, it.folder, it.tags, query) }
            .sortedWith(compareByDescending<Book> { it.opened }.then(byName))
        return when (place) {
            Place.Recent -> recent(all)
            Place.Pinned -> all.filter { it.pinned }.sortedWith(byName)
            Place.All -> all.sortedWith(byName)
            is Place.Folder -> all.filter { inFolder(it.folder, place.path) }.sortedWith(byName)
            Place.Shared -> all.filter { it.id in shared }.sortedWith(byName)
        }
    }

    /** A page matches when its title or its number holds every word typed. */
    fun pageMatches(title: String, number: Int, query: String): Boolean =
        query.isBlank() || query.trim() == "$number" || LibraryOrg.matches(title, "", emptyList(), query)

    /** The two places' names: side by side Links/Rechts, upright Oben/Unten. */
    fun slotNames(sideBySide: Boolean): List<String> = if (sideBySide) listOf("Links", "Rechts") else listOf("Oben", "Unten")

    /**
     * Where the choice goes when the window opens: with two open the pane not in use (the
     * other one), alone the side used last ([remembered]: 0 left/top, 1 right/bottom).
     */
    fun firstSlot(panes: Int, activeSlot: Int, remembered: Int): Int = if (panes >= 2) 1 - activeSlot.coerceIn(0, 1) else remembered.coerceIn(0, 1)
}
