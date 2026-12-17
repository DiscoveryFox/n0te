package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** "Daneben öffnen": the window's places, what it lists there, the pages' search, where the choice goes. */
class BesidePickerTest {
    private val books = listOf(
        Beside.Book("a", "Analysis Kapitel 4", "", "Uni/Analysis", 4, opened = 500),
        Beside.Book("b", "Lineare Algebra", "", "Uni", 42, opened = 900, pinned = true),
        Beside.Book("c", "Physik Mitschrift", "", "Uni/Physik", 18, opened = 0, tags = listOf("Klausur")),
        Beside.Book("d", "Ideen", "", "", 8, opened = 100),
        Beside.Book("e", "Rezepte", "", "", 2, opened = 0),
    )

    @Test fun theColumnShowsOnlyWhatThereIs() {
        val names = Beside.places(books, shared = emptySet()).map { it.name }
        assertEquals(listOf("Zuletzt", "Angeheftet", "Alle", "Uni", "Analysis", "Physik"), names)
        val withShared = Beside.places(books.filter { !it.pinned }, shared = setOf("e"))
        assertEquals(listOf("Zuletzt", "Alle", "Uni", "Analysis", "Physik", "Geteilt mit mir"), withShared.map { it.name })
        // Folders nest and count their subfolders' notebooks.
        val uni = withShared.first { it.name == "Uni" }
        assertEquals(0 to 2, uni.depth to uni.count)
        assertEquals(1, withShared.first { it.name == "Physik" }.depth)
    }

    @Test fun eachPlaceListsItsNotebooks() {
        fun ids(p: Beside.Place, q: String = "", hidden: Set<String> = emptySet()) = Beside.shown(books, p, q, setOf("e"), hidden).map { it.id }
        assertEquals("opened lately, newest first", listOf("b", "a", "d"), ids(Beside.Place.Recent))
        assertEquals(listOf("b"), ids(Beside.Place.Pinned))
        assertEquals(listOf("a", "d", "b", "c", "e"), ids(Beside.Place.All))
        assertEquals("with its subfolders", listOf("a", "b", "c"), ids(Beside.Place.Folder("Uni")))
        assertEquals(listOf("a"), ids(Beside.Place.Folder("Uni/Analysis")))
        assertEquals(listOf("e"), ids(Beside.Place.Shared))
        // What is on screen already is left out.
        assertEquals(listOf("a", "d"), ids(Beside.Place.Recent, hidden = setOf("b")))
        // Nothing opened yet: all of them, so the window isn't empty for nothing.
        assertEquals(listOf("c", "e"), Beside.shown(books.filter { it.opened == 0L }, Beside.Place.Recent, "", emptySet()).map { it.id })
    }

    @Test fun aSearchLooksThroughTheWholeLibrary() {
        fun found(q: String) = Beside.shown(books, Beside.Place.Pinned, q, emptySet()).map { it.id }
        assertEquals(listOf("a"), found("uni kap"))
        assertEquals("tags count", listOf("c"), found("klausur"))
        assertEquals("folder words count", listOf("b", "a", "c"), found("uni"))
        assertEquals(emptyList<String>(), found("nichts davon"))
    }

    @Test fun pagesMatchByTitleOrNumber() {
        assertTrue(Beside.pageMatches("V02 · Vollständigkeit", 3, "voll"))
        assertTrue(Beside.pageMatches("", 12, "12"))
        assertFalse(Beside.pageMatches("Deckblatt", 1, "12"))
        assertTrue(Beside.pageMatches("Deckblatt", 1, " "))
    }

    @Test fun theChoiceGoesBesideOrIntoTheOtherPane() {
        assertEquals(listOf("Links", "Rechts"), Beside.slotNames(true))
        assertEquals(listOf("Oben", "Unten"), Beside.slotNames(false))
        // Alone: the side used last; two open: the one not in use.
        assertEquals(1, Beside.firstSlot(1, 0, 1))
        assertEquals(0, Beside.firstSlot(1, 0, 0))
        assertEquals(1, Beside.firstSlot(2, 0, 0))
        assertEquals(0, Beside.firstSlot(2, 1, 1))
    }
}
