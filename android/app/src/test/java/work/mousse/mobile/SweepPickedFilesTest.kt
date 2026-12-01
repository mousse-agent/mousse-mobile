package work.mousse.mobile

import java.io.File
import java.nio.file.Files
import org.junit.Assert.assertEquals
import org.junit.Test

class SweepPickedFilesTest {
    @Test
    fun picked_copies_a_day_old_go_and_everything_else_stays() {
        val cache = Files.createTempDirectory("sweep").toFile()
        val now = 10L * 24 * 60 * 60 * 1000
        val old = now - 25L * 60 * 60 * 1000
        val fresh = now - 60L * 60 * 1000
        fun file(path: String, modified: Long) = File(cache, path).apply {
            parentFile?.mkdirs()
            writeText("x")
            setLastModified(modified)
        }
        val gone = listOf(file("picked-files/a.bin", old), file("camera/photo-1.jpg", old), file("picked-photo-1.image", old))
        val kept = listOf(
            file("picked-files/b.bin", fresh),
            file("camera/photo-2.jpg", fresh),
            file("picked-photo-2.image", fresh),
            file("pictures/old.png", old),
            file("other.bin", old),
        )
        sweepPickedFiles(cache, now)
        assertEquals(gone.map { false }, gone.map { it.exists() })
        assertEquals(kept.map { true }, kept.map { it.exists() })
        cache.deleteRecursively()
    }
}
