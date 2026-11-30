package work.mousse.mobile

import org.junit.Assert.assertEquals
import org.junit.Test

/** Where a let-go swipe leaves the detail panel: a flick decides, else the nearer side. */
class DetailPanelTest {
    @Test
    fun settlesWhereThePersonMeantIt() {
        // progress (0 closed, 1 open), speed in panel widths a second toward open, where it settles
        val rows = listOf(
            Triple(0.2f, 2.0f, 1f), // a short, fast flick to the left opens it
            Triple(0.8f, -2.0f, 0f), // a fast flick to the right closes it, even from nearly open
            Triple(0.6f, 0.0f, 1f), // let go past the middle: open
            Triple(0.4f, 0.0f, 0f), // let go before the middle: closed
            Triple(0.4f, 1.0f, 0f), // a slow drift is not a flick
            Triple(0.5f, 0.0f, 1f),
        )
        rows.forEach { (progress, speed, target) ->
            assertEquals("progress $progress, speed $speed", target, detailPanelTarget(progress, speed), 0f)
        }
    }
}
