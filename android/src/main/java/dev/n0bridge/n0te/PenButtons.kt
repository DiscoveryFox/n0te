package dev.n0bridge.n0te

/**
 * The pen's buttons and its eraser end, without any screen: which of them an event comes from
 * and what n0te does with it (Settings › Eingabe › Stifttasten). Pens report their buttons
 * differently, so each one has two bits: button 1 is the stylus's primary button or the
 * secondary mouse button, button 2 its secondary one or the tertiary mouse button.
 */
object PenButtons {
    /** What a pen input can be: the tip as it is, a button held, the eraser end. */
    enum class Input { TIP, BUTTON1, BUTTON2, ERASER_END }

    // MotionEvent's values (here as numbers, so the JVM tests need no Android).
    const val TOOL_TYPE_ERASER = 4
    const val BUTTON_SECONDARY = 2
    const val BUTTON_TERTIARY = 4
    const val BUTTON_STYLUS_PRIMARY = 32
    const val BUTTON_STYLUS_SECONDARY = 64
    private const val ONE = BUTTON_STYLUS_PRIMARY or BUTTON_SECONDARY
    private const val TWO = BUTTON_STYLUS_SECONDARY or BUTTON_TERTIARY

    /** The choices for each (Settings values) and their names. */
    val CHOICES = listOf("erase" to "Radieren", "mark" to "Markieren", "select" to "Auswählen", "laser" to "Laserpointer", "none" to "Nichts")

    /** The inputs with their settings key and name, as the settings list them. */
    val INPUTS = listOf(Input.BUTTON1 to "pen_button", Input.BUTTON2 to "pen_button2", Input.ERASER_END to "pen_eraser_end")

    fun name(i: Input): String = when (i) {
        Input.TIP -> "Spitze"
        Input.BUTTON1 -> "Stifttaste 1"
        Input.BUTTON2 -> "Stifttaste 2"
        Input.ERASER_END -> "Radierer-Ende"
    }

    /** Which input an event with [toolType] and [buttons] (MotionEvent's buttonState) comes from: the eraser end first, then button 1, then 2. */
    fun input(toolType: Int, buttons: Int): Input = when {
        toolType == TOOL_TYPE_ERASER -> Input.ERASER_END
        (buttons and ONE) != 0 -> Input.BUTTON1
        (buttons and TWO) != 0 -> Input.BUTTON2
        else -> Input.TIP
    }

    /**
     * What [i] does, given the three settings: "erase", "mark", "select", "laser" or "none"
     * (nothing of its own: the pen writes as with its tip). The tip is always "none".
     */
    fun action(i: Input, button1: String, button2: String, eraserEnd: String): String = when (i) {
        Input.TIP -> "none"
        Input.BUTTON1 -> button1
        Input.BUTTON2 -> button2
        Input.ERASER_END -> eraserEnd
    }.takeIf { v -> CHOICES.any { it.first == v } } ?: "none"

    /** The same with the settings as they are. */
    fun action(i: Input): String = action(i, Settings.penButton, Settings.penButton2, Settings.penEraserEnd)

    /** What n0te does with the pen used like this, for the pen test ("Stifttaste 2: markiert damit"). */
    fun describe(i: Input, action: String): String {
        val what = when (action) {
            "erase" -> "radiert damit"
            "mark" -> "markiert damit"
            "select" -> "wählt damit aus"
            "laser" -> "zeigt mit dem Laserpointer"
            else -> if (i == Input.TIP) "schreibt damit" else "nichts (schreibt damit)"
        }
        return if (i == Input.TIP) what else "${name(i)}: $what"
    }
}
