package dev.n0bridge.n0te

/**
 * The selection's "Mehr" menu (0.53.0): the bar keeps the colours, copy, cut, delete and the
 * picture; the rest is here, only what applies to the selection, in this order ("-" a line).
 * Pure, so it is tested on the JVM; NotebookActivity's SelMoreMenu draws it.
 */
object SelectionMenu {
    /**
     * The keys for a selection: [single] on one page (several pages: no reading of handwriting,
     * no heading, no straightening, no graph), [dashable] strokes that can take a line, a graph
     * [nearGraph] beside it, written while a [video] ran.
     */
    fun more(single: Boolean, dashable: Boolean, nearGraph: Boolean, video: Boolean): List<String> = buildList {
        add("send")
        if (single) add("text")
        add("latex")
        if (single) { add("heading"); add("straighten") }
        add("-")
        if (dashable) add("line")
        add("arrows")
        if (single) add(if (nearGraph) "into_graph" else "graph")
        if (video) add("video")
    }

    fun title(key: String): String = when (key) {
        "send" -> "Senden an"
        "text" -> "In Text umwandeln"
        "latex" -> "Als Formel (LaTeX)"
        "heading" -> "Als Überschrift"
        "straighten" -> "Begradigen"
        "line" -> "Linie"
        "arrows" -> "Pfeil"
        "into_graph" -> "In den Graphen"
        "graph" -> "Als Graph"
        "video" -> "Zur Videostelle"
        else -> ""
    }

    fun glyph(key: String): Glyph = when (key) {
        "send" -> Glyph.SEND
        "text" -> Glyph.TO_TEXT
        "latex" -> Glyph.FORMULA
        "heading" -> Glyph.HEADING
        "straighten" -> Glyph.STRAIGHTEN
        "line" -> Glyph.LINE
        "arrows" -> Glyph.ARROW_RIGHT
        "into_graph", "graph" -> Glyph.PLOT
        "video" -> Glyph.PLAY
        else -> Glyph.MORE
    }
}
