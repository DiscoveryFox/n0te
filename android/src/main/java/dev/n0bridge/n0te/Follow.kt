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

    /**
     * One guest's following in the guests menu (0.53.0), one of three: 0 "Aus", 1 "Ich folge"
     * (this view follows the guest), 2 "Folgt mir" (the guest follows this view; first if both).
     */
    fun mode(following: Boolean, led: Boolean) = if (led) 2 else if (following) 1 else 0

    /** The segments' names, in [mode]'s order. */
    val MODES = listOf("Aus", "Ich folge", "Folgt mir")

    /** An avatar's letter: the name's first letter or digit, upper case ("?" for none). */
    fun initial(name: String) = name.firstOrNull { it.isLetterOrDigit() }?.uppercaseChar()?.toString() ?: "?"

    /**
     * Whether an invite's validity chip ([choice] days, 0 = "Unbegrenzt") is the one picked:
     * the engine says which ([days], 0.53.0; null: another date or an older engine), and an
     * invite without an end is "Unbegrenzt" anyway.
     */
    fun expiryPicked(choice: Int, expires: ULong, days: UInt?) = if (choice == 0) expires == 0uL else expires != 0uL && days?.toInt() == choice

    /** What the owner is told after switching "Folgt mir" for [name] (null: everyone). */
    fun told(name: String?, on: Boolean) = when {
        name == null && on -> "Alle folgen dir"
        name == null -> "Alle folgen dir nicht mehr"
        on -> "$name folgt dir"
        else -> "$name folgt dir nicht mehr"
    }
}
