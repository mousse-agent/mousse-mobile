package work.mousse.mobile

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The catalogue picks desktop's icons: the cases in design/mobile-icon-map.json (the generator and
 * scripts/check-icons.swift check the same ones) hold for the phone's code, and every logo draws.
 */
class IconMapTest {
    private val cases = File("../../design/mobile-icon-map.json").readText().substringAfter("\"cases\"")

    /** One list of cases: each a row of strings. The map is ours, so a small reader does. */
    private fun section(name: String): List<List<String>> {
        val start = cases.indexOf("\"$name\": [").also { require(it >= 0) { "no $name cases" } } + name.length + 5
        var depth = 1
        var end = start
        while (depth > 0) {
            when (cases[end]) {
                '[' -> depth++
                ']' -> depth--
            }
            end++
        }
        return Regex("""\[((?:\s*"[^"]*"\s*,?)+)\]""").findAll(cases.substring(start, end - 1))
            .map { row -> Regex(""""([^"]*)"""").findAll(row.groupValues[1]).map { it.groupValues[1] }.toList() }
            .toList()
    }

    private fun mismatches(
        providers: List<List<String>>, marks: List<List<String>>, models: List<List<String>>, files: List<List<String>>,
    ): List<String> = buildList {
        for ((given, want) in providers) providerKey(given).let { if (it != want) add("provider '$given': $it, want $want") }
        for ((given, want) in marks) providerIcon(given).name.let { if (it != want) add("mark '$given': $it, want $want") }
        for ((id, label, provider, want) in models) modelBrand(id, label, provider).let { if (it != want) add("model '$id': $it, want $want") }
        for ((given, want) in files) fileIconName(given).let { if (it != want) add("file '$given': $it, want $want") }
    }

    @Test
    fun desktopRules() {
        val found = mismatches(section("providers"), section("marks"), section("models"), section("files"))
        assertEquals(emptyList<String>(), found)
        assertTrue(section("providers").size > 40)
    }

    @Test
    fun wrongCasesAreCaught() {
        // The must-fail control: a brand's name inside a custom ACP entry is not that brand, and a .kt file is code.
        val found = mismatches(listOf(listOf("acp:openai-helper", "openai")), emptyList(), emptyList(), listOf(listOf("Main.kt", "fileText")))
        assertEquals(2, found.size)
    }

    @Test
    fun threadsWithoutProviderShowTheirModelsMaker() {
        assertEquals("anthropic", providerIcon(null, "claude-opus-5-5").name)
        assertEquals("provider", providerIcon(null, null).name)
        // A provider decides when there is one, as on desktop: a local server is never its model's maker.
        assertEquals("provider", providerIcon("pi:local-ollama", "llama-4").name)
    }
}
