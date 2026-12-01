package work.mousse.mobile

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/** The listening wave's meter: smoothed between reports, quiet again on its own, one bar per slot. */
class LevelMeterTest {
    private val frame = 16_666_667L

    /** Runs [frames] display frames from [start] and returns the time after them. */
    private fun LevelMeter.run(start: Long, frames: Int, each: (Long) -> Unit = {}): Long {
        var now = start
        repeat(frames) {
            each(now)
            advance(now)
            now += frame
        }
        return now
    }

    @Test
    fun aReportRisesOverAFewFramesInsteadOfJumping() {
        val meter = LevelMeter()
        var now = meter.run(1_000_000_000L, 2)
        meter.report(1f)
        meter.advance(now)
        val firstFrame = meter.level
        // One frame in, it has moved but not jumped: the wave doesn't step.
        assertTrue("first frame $firstFrame", firstFrame > 0.05f && firstFrame < 0.6f)
        now += frame
        meter.run(now, 5) { meter.report(1f) }
        assertTrue("after 100 ms ${meter.level}", meter.level > 0.85f)
    }

    @Test
    fun silenceBetweenSentencesLetsTheWaveSettle() {
        val meter = LevelMeter()
        var now = meter.run(1_000_000_000L, 30) { meter.report(0.9f) }
        assertTrue(meter.level > 0.8f)
        // The recognizer stops reporting: the shown level falls back without a report of silence.
        now = meter.run(now, 60)
        assertTrue("after 1 s quiet ${meter.level}", meter.level < 0.05f)
    }

    @Test
    fun eachSlotBecomesOneBarHoldingItsLoudest() {
        val meter = LevelMeter(bars = 8, slotMs = 70)
        val start = 1_000_000_000L
        meter.advance(start)
        // A loud burst in the first 70 ms slot.
        var now = meter.run(start + frame, 3) { meter.report(1f) }
        now = meter.run(now, 1)
        assertEquals("nothing finished yet", 0f, meter.bar(0), 0f)
        now = meter.run(now, 1)
        assertTrue("loudest of the slot ${meter.bar(0)}", meter.bar(0) > 0.6f)
        assertEquals(0f, meter.bar(1), 0f)
        meter.run(now, 30)
        // Quiet slots since; the burst has moved left (older).
        assertTrue(meter.bar(0) < meter.bar(6))
    }

    @Test
    fun aPreviewHoldsStill() {
        val meter = LevelMeter.preview(listOf(0.1f, 0.5f, 0.9f))
        meter.run(1_000_000_000L, 120)
        assertEquals(0.9f, meter.bar(0), 0f)
        assertEquals(0.1f, meter.bar(2), 0f)
        assertEquals(0.9f, meter.level, 0f)
    }
}
