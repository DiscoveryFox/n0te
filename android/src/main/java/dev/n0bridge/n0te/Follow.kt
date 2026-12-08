package dev.n0bridge.n0te

/**
 * Following in the guests menu: the owner follows a guest, guests follow the owner ("Folgt
 * mir", which they can't end), a guest follows the owner by choice. The engine leads
 * (`SyncEngine.setLead`); these are the menu's and the chip's rules.
 */
object Follow {
    /** Whether [guest] follows this view: everyone does ([all]), or it one by one. */
    fun leads(all: Boolean, guests: List<String>, guest: String) = all || guest in guests

    /** Its "Folgt mir" can be switched alone: not while everyone follows. */
    fun leadSwitchable(all: Boolean) = !all

    /**
     * The chip while following: led by the owner ([ledBy], a name) goes first and can't be
     * stopped; else whom this view follows ([following], a name). Null: no chip.
     */
    fun chip(ledBy: String?, following: String?): Pair<String, Boolean>? = when {
        ledBy != null -> "● $ledBy führt" to false
        following != null -> "● Folgt $following" to true
        else -> null
    }

    /** What the owner is told after switching "Folgt mir" for [name] (null: everyone). */
    fun told(name: String?, on: Boolean) = when {
        name == null && on -> "Alle folgen dir"
        name == null -> "Alle folgen dir nicht mehr"
        on -> "$name folgt dir"
        else -> "$name folgt dir nicht mehr"
    }
}
