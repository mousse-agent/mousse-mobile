package work.mousse.mobile

import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import org.json.JSONArray
import org.json.JSONObject
import uniffi.mousse_mobile_core.MobileActionFailure
import uniffi.mousse_mobile_core.MobileHome
import uniffi.mousse_mobile_core.MobileHomeView
import uniffi.mousse_mobile_core.MobileReach
import uniffi.mousse_mobile_core.MobileThreadRow
import uniffi.mousse_mobile_core.MobileThreadStartResult
import uniffi.mousse_mobile_core.MobileUsageView
import uniffi.mousse_mobile_core.NoHandle
import uniffi.mousse_mobile_core.mobileHomePreview
import uniffi.mousse_mobile_core.mobileUsagePreview

/**
 * Demo mode's home: fixtures/demo/demo.json's `home` records (desktop's own shapes) merged by the core's real merge
 * (`mobileHomePreview`). Pins, archives, read marks and new threads change the records and merge again.
 */
internal class DemoHome(fixture: JSONObject, private val usageFixture: JSONObject?) : MobileHome(NoHandle) {
    private val records = relative(JSONObject(fixture.toString())) as JSONObject
    private val state = MutableStateFlow(merge(1u))
    private var created = 0

    private fun merge(revision: ULong): MobileHomeView = mobileHomePreview(records.toString()).copy(revision = revision)
    private fun publish() { state.value = merge(state.value.revision + 1u) }

    private fun lists(computer: String): JSONObject? = records.getJSONArray("computers").let { all ->
        (0 until all.length()).map { all.getJSONObject(it) }.firstOrNull { it.getString("id") == computer }?.optJSONObject("lists")
    }

    private fun thread(computer: String, id: String): JSONObject? = lists(computer)?.optJSONArray("threads")?.let { rows ->
        (0 until rows.length()).map { rows.getJSONObject(it) }.firstOrNull { it.getString("id") == id }
    }

    override fun current() = state.value
    override suspend fun next(after: ULong) = state.first { it.revision > after }
    override fun refresh() = Unit
    override fun stop() = Unit
    override suspend fun face(computer: String, bot: String): ByteArray? = null

    override suspend fun setPinned(computer: String, thread: String, pinned: Boolean): MobileActionFailure? {
        delay(150)
        thread(computer, thread)?.put("pinnedAt", if (pinned) iso(0) else JSONObject.NULL)
        publish()
        return null
    }

    override suspend fun setArchived(computer: String, thread: String, archived: Boolean, force: Boolean): MobileActionFailure? {
        delay(150)
        thread(computer, thread)?.put("archivedAt", if (archived) iso(0) else JSONObject.NULL)
        if (archived) lists(computer)?.optJSONObject("status")?.remove(thread)
        publish()
        return null
    }

    override suspend fun markSeen(computer: String, thread: String): MobileActionFailure? {
        lists(computer)?.optJSONObject("status")?.let { status ->
            if (status.optJSONObject(thread)?.optString("state") == "completed") status.remove(thread)
        }
        publish()
        return null
    }

    override suspend fun startThread(computer: String, projectId: String?): MobileThreadStartResult {
        delay(400)
        val id = "t-new-${++created}"
        val row = JSONObject().put("id", id).put("name", "New thread").put("updatedAt", iso(0)).put("startedAt", iso(0))
        if (projectId != null) row.put("projectId", projectId)
        lists(computer)?.getJSONArray("threads")?.put(row)
        val key = lists(computer)?.optJSONArray("projects")?.let { projects ->
            (0 until projects.length()).map { projects.getJSONObject(it) }.firstOrNull { it.getString("id") == projectId }
        }?.getString("name")?.lowercase()
        val recents = records.optJSONObject("recents") ?: JSONObject().also { records.put("recents", it) }
        recents.put("last", computer)
        if (key != null) {
            val list = recents.optJSONArray("projects") ?: JSONArray()
            val kept = JSONArray().put(JSONArray().put(key).put(computer))
            for (i in 0 until list.length()) if (list.getJSONArray(i).getString(0) != key) kept.put(list.getJSONArray(i))
            recents.put("projects", kept)
        }
        publish()
        return MobileThreadStartResult(MobileThreadRow(id, "New thread", null, null, null), null)
    }

    /** Forget: the computer and everything from it leave the home. */
    fun forget(computer: String) {
        val all = records.getJSONArray("computers")
        for (i in (0 until all.length()).reversed()) if (all.getJSONObject(i).getString("id") == computer) all.remove(i)
        publish()
    }

    override fun savedUsage(): MobileUsageView? = null

    override suspend fun usage(): MobileUsageView {
        delay(500)
        return usageFixture?.let { mobileUsagePreview(relative(JSONObject(it.toString())).toString()) } ?: MobileUsageView(emptyList(), emptyList(), 0)
    }

    companion object {
        /** `@-5m`, `@+2h`, `@-3d` in the fixture are times relative to now, so ages and resets read the same every run. */
        fun relative(value: Any?): Any? = when (value) {
            is JSONObject -> value.apply { keys().asSequence().toList().forEach { put(it, relative(get(it))) } }
            is JSONArray -> value.apply { for (i in 0 until length()) put(i, relative(get(i))) }
            is String -> Regex("^@([+-]\\d+)([mhd])$").find(value)?.let { match ->
                val amount = match.groupValues[1].toLong()
                val unit = when (match.groupValues[2]) { "m" -> 60_000L; "h" -> 3_600_000L; else -> 86_400_000L }
                iso(amount * unit)
            } ?: value
            else -> value
        }

        private fun iso(offsetMs: Long): String {
            val format = java.text.SimpleDateFormat("yyyy-MM-dd'T'HH:mm:ss.SSS'Z'", java.util.Locale.US)
            format.timeZone = java.util.TimeZone.getTimeZone("UTC")
            return format.format(java.util.Date(System.currentTimeMillis() + offsetMs))
        }

        fun reach(fixture: JSONObject?, computer: String): List<MobileReach> =
            fixture?.optJSONArray(computer)?.let { rows ->
                (0 until rows.length()).map { rows.getJSONObject(it) }.map {
                    MobileReach(it.getString("kind"), it.getString("host"), it.optBoolean("last"))
                }
            }.orEmpty()
    }
}
