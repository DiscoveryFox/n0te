package dev.n0bridge.n0te

import uniffi.n0te_ffi.FfiOutlineRow
import uniffi.n0te_ffi.FfiSheetSpec

/**
 * Every page's format and place for the export's preview, from the whole outline (also pages in
 * folded groups): main pages by their number ("3"), side pages with theirs ("3 L1" next to it on
 * the left, "3 R2" second on the right), as the PDF's preview names them.
 */
class PageFacts(val spec: Map<String, FfiSheetSpec>, val label: Map<String, String>)

fun pageFacts(rows: List<FfiOutlineRow>): PageFacts {
    val spec = HashMap<String, FfiSheetSpec>()
    val label = HashMap<String, String>()
    var n = 0
    for (r in rows) if (r is FfiOutlineRow.Sheet) {
        n++
        spec[r.sheetId] = r.spec
        label[r.sheetId] = "$n"
        r.left.forEachIndexed { i, s -> spec[s.sheetId] = s.spec; label[s.sheetId] = "$n L${i + 1}" }
        r.right.forEachIndexed { i, s -> spec[s.sheetId] = s.spec; label[s.sheetId] = "$n R${i + 1}" }
    }
    return PageFacts(spec, label)
}

/** The pages picked, in the notebook's order (each page's left side pages, it, its right ones): what the export is given. */
fun pickedInOrder(rows: List<FfiOutlineRow>, picked: Set<String>): List<String> =
    rows.filterIsInstance<FfiOutlineRow.Sheet>().flatMap { r -> r.left.reversed().map { it.sheetId } + r.sheetId + r.right.map { it.sheetId } }.filter { it in picked }
