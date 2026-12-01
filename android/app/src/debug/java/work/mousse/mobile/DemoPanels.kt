package work.mousse.mobile

import android.content.Context
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.TimeZone
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import org.json.JSONArray
import org.json.JSONObject
import uniffi.mousse_mobile_core.MobileActionFailure
import uniffi.mousse_mobile_core.MobileBotBrowser
import uniffi.mousse_mobile_core.MobileBotDetails
import uniffi.mousse_mobile_core.MobileBotLive
import uniffi.mousse_mobile_core.MobileBotMessage
import uniffi.mousse_mobile_core.MobileBotModelRow
import uniffi.mousse_mobile_core.MobileBotPanel
import uniffi.mousse_mobile_core.MobileBotPermission
import uniffi.mousse_mobile_core.MobileBotReminder
import uniffi.mousse_mobile_core.MobileBotRow
import uniffi.mousse_mobile_core.MobileBotSchedule
import uniffi.mousse_mobile_core.MobileBotSubagent
import uniffi.mousse_mobile_core.MobileBotTask
import uniffi.mousse_mobile_core.MobileBotThread
import uniffi.mousse_mobile_core.MobileBotView
import uniffi.mousse_mobile_core.MobileBotWatcher
import uniffi.mousse_mobile_core.MobileBotWork
import uniffi.mousse_mobile_core.MobileBrowserFrame
import uniffi.mousse_mobile_core.MobileBrowserState
import uniffi.mousse_mobile_core.MobileBrowserView
import uniffi.mousse_mobile_core.MobileChildThread
import uniffi.mousse_mobile_core.MobileChildThreads
import uniffi.mousse_mobile_core.MobileTalkUsage
import uniffi.mousse_mobile_core.MobileUsageLimit
import uniffi.mousse_mobile_core.MobileWorkTone
import uniffi.mousse_mobile_core.NoHandle

/**
 * Debug-only: a bot's panel from `botPanels` in fixtures/demo/demo.json (docs/phone-bot-panel.md). Times are written
 * as minutes or hours from now, so the pictures read the same whenever they are taken.
 */
internal class DemoPanels(private val context: Context, private val data: JSONObject?) {
    private fun of(bot: String?) = bot?.let { data?.optJSONObject(it) }

    fun messages(bot: String?): List<MobileBotMessage> = of(bot)?.optJSONArray("messages").objects().map {
        MobileBotMessage(it.getString("id"), it.getBoolean("owner"), it.getString("text"), null, emptyList(), emptyList(), null,
            reaction = it.optString("reaction").takeIf { reaction -> reaction.isNotEmpty() && !it.getBoolean("owner") })
    }

    fun live(bot: String?): MobileBotLive? {
        val value = of(bot)?.optJSONObject("live") ?: return null
        return MobileBotLive(
            line = value.text("line"),
            browsing = value.optBoolean("browsing"),
            error = value.text("error"),
            held = value.text("held"),
            work = value.optJSONArray("work").objects().map {
                MobileBotWork(
                    it.getString("id"), it.getString("title"), it.getString("label"), tone(it.getString("tone")), it.text("detail"),
                    ago(minutes = it.optInt("startedMinutes")), it.optBoolean("scheduled"), it.text("model"),
                    it.optJSONArray("subagents").objects().map { agent -> MobileBotSubagent(agent.getString("title"), agent.text("model")) },
                )
            },
            threads = value.optJSONArray("threads").objects().map {
                MobileBotThread(
                    it.getString("id"), it.getString("title"), it.text("project"), it.getString("label"), tone(it.getString("tone")),
                    it.optBoolean("going"), null, ago(minutes = it.optInt("updatedMinutes")),
                )
            },
            tasks = value.optJSONArray("tasks").objects().map {
                MobileBotTask(it.getString("id"), it.getString("text"), it.optBoolean("done"), it.optBoolean("active"), it.text("note"))
            },
            watchers = value.optJSONArray("watchers").objects().map {
                MobileBotWatcher(it.getString("id"), it.getString("title"), ago(minutes = it.optInt("startedMinutes")), null, it.text("lastLine"))
            },
            createdAt = value.text("createdAt"),
        )
    }

    /** The bot's row as its chat stream has it: the usage of the provider it talks on, and whether it waits on you. */
    fun row(row: MobileBotRow): MobileBotRow {
        val value = of(row.id)?.optJSONObject("live") ?: return row
        val usage = value.optJSONObject("usage")?.let { usage ->
            MobileTalkUsage(
                state = usage.getString("state"), provider = usage.text("provider"),
                limits = usage.optJSONArray("bars").objects().map {
                    MobileUsageLimit(it.getString("label"), it.getDouble("left"), System.currentTimeMillis() + it.optInt("resetsHours") * 3_600_000L)
                },
                budgetLeft = null, accounts = null, readAt = null,
            )
        }
        return row.copy(usage = usage ?: row.usage, needsOwner = value.optBoolean("needsYou") || row.needsOwner)
    }

    fun panel(bot: String, chat: MutableStateFlow<MobileBotView>): MobileBotPanel = Panel(of(bot), chat)
    fun browser(bot: String, fps: UInt): MobileBotBrowser = Browser(of(bot)?.optJSONObject("browser"), fps)

    private inner class Panel(private val value: JSONObject?, private val chat: MutableStateFlow<MobileBotView>) : MobileBotPanel(NoHandle) {
        override suspend fun details(): MobileBotDetails {
            delay(250)
            val details = value?.optJSONObject("details") ?: return MobileBotDetails(
                loaded = true, failure = null, reason = null, full = false, permissions = emptyList(), fullTrust = null,
                schedules = emptyList(), reminders = emptyList(), contextUsed = null, contextWindow = null, weekTurns = null,
                weekInputPerTurn = null, weekOutputPerTurn = null, models = emptyList(), imagesToday = null, imagesPerDay = null,
            )
            return MobileBotDetails(
                loaded = true, failure = null, reason = null,
                full = details.optBoolean("full"),
                permissions = details.optJSONArray("permissions").objects().map {
                    MobileBotPermission(it.getString("id"), it.getString("title"), it.text("note"),
                        if (it.has("enabled")) it.getBoolean("enabled") else null, it.text("mark"), it.optBoolean("inset"), it.optBoolean("asksFirst"))
                },
                fullTrust = if (details.has("fullTrust")) details.getBoolean("fullTrust") else null,
                schedules = details.optJSONArray("schedules").objects().map {
                    MobileBotSchedule(it.getString("id"), it.text("name"), it.getString("label"), it.text("does"),
                        it.text("nextClock")?.let(::nextAt) ?: ahead(hours = it.optInt("nextHours")), null, null, it.optBoolean("paused"))
                },
                reminders = details.optJSONArray("reminders").objects().map {
                    MobileBotReminder(it.getString("id"), it.getString("text"), ahead(hours = it.optInt("dueHours")), it.text("wake"), false)
                },
                contextUsed = details.optLong("contextUsed").toULong(),
                contextWindow = details.optLong("contextWindow").toULong(),
                weekTurns = details.optLong("weekTurns").toULong(),
                weekInputPerTurn = details.optLong("weekInputPerTurn").toULong(),
                weekOutputPerTurn = details.optLong("weekOutputPerTurn").toULong(),
                models = details.optJSONArray("models").objects().map { MobileBotModelRow(it.getString("level"), it.text("model"), it.text("detail")) },
                imagesToday = details.optInt("imagesToday").toUInt(),
                imagesPerDay = details.optInt("imagesPerDay").toUInt(),
            )
        }

        override suspend fun children(thread: String): MobileChildThreads {
            delay(300)
            return MobileChildThreads(
                value?.optJSONObject("children")?.optJSONArray(thread).objects().map {
                    MobileChildThread(it.getString("id"), it.getString("title"), it.getString("label"), tone(it.getString("tone")),
                        it.text("model"), it.text("computer"), ago(minutes = it.optInt("updatedMinutes")))
                },
                null,
            )
        }

        override suspend fun setPaused(paused: Boolean): MobileActionFailure? {
            delay(300)
            chat.update { view ->
                view.copy(revision = view.revision + 1u, bots = view.bots.map {
                    it.copy(state = if (paused) "paused" else "working", status = if (paused) "Paused" else "Working on the release notes")
                })
            }
            return null
        }

        override suspend fun stopWork(work: String): MobileActionFailure? {
            delay(300)
            chat.update { view ->
                view.copy(revision = view.revision + 1u, live = view.live?.let { live -> live.copy(work = live.work.filter { it.id != work }) })
            }
            return null
        }
    }

    /** Plays the fixture's frames, one every 1.2 s at the full view's rate, slower in the small window. */
    private inner class Browser(private val value: JSONObject?, fps: UInt) : MobileBotBrowser(NoHandle) {
        private val frames = value?.optJSONArray("frames").strings().map { name -> context.assets.open("demo/$name").use { it.readBytes() } }
        private val step = if (fps >= 5u) 1200L else 2400L
        private val state = MutableStateFlow(view(1u, 0))

        private fun view(revision: ULong, index: Int) = MobileBrowserView(
            revision = revision,
            state = if (frames.isEmpty()) MobileBrowserState.CLOSED else MobileBrowserState.LIVE,
            title = value?.text("title"), url = value?.text("url"), loading = false,
            tabs = (value?.optInt("tabs") ?: 0).toUInt(), needsYou = null, problem = null, stalled = null, personHolds = false,
            frame = frames.getOrNull(index % frames.size.coerceAtLeast(1))?.let {
                MobileBrowserFrame(it, (value?.optInt("width") ?: 960).toUInt(), (value?.optInt("height") ?: 600).toUInt(), true)
            },
            failure = null, reason = null,
        )

        override fun current() = state.value
        override suspend fun next(after: ULong): MobileBrowserView {
            if (state.value.revision <= after) {
                delay(step)
                val next = state.value.revision + 1u
                state.value = view(next, next.toInt() - 1)
            }
            return state.first { it.revision > after }
        }
        override fun stop() = Unit
    }

    private companion object {
        fun tone(value: String) = when (value) {
            "working" -> MobileWorkTone.WORKING
            "waiting" -> MobileWorkTone.WAITING
            "done" -> MobileWorkTone.DONE
            "failed" -> MobileWorkTone.FAILED
            else -> MobileWorkTone.IDLE
        }

        private fun iso(at: Long): String =
            SimpleDateFormat("yyyy-MM-dd'T'HH:mm:ss.SSS'Z'", Locale.US).apply { timeZone = TimeZone.getTimeZone("UTC") }.format(Date(at))

        /** The next time the clock shows `HH:mm` here. */
        fun nextAt(clock: String): String {
            val (hour, minute) = clock.split(':').map { it.toInt() }
            val at = java.util.Calendar.getInstance().apply {
                set(java.util.Calendar.HOUR_OF_DAY, hour); set(java.util.Calendar.MINUTE, minute); set(java.util.Calendar.SECOND, 0)
                if (timeInMillis <= System.currentTimeMillis()) add(java.util.Calendar.DAY_OF_YEAR, 1)
            }
            return iso(at.timeInMillis)
        }

        fun ago(minutes: Int): String = iso(System.currentTimeMillis() - minutes * 60_000L)
        fun ahead(hours: Int): String? = if (hours == 0) null else iso(System.currentTimeMillis() + hours * 3_600_000L)

        fun JSONArray?.objects(): List<JSONObject> = this?.let { array -> (0 until array.length()).map { array.getJSONObject(it) } }.orEmpty()
        fun JSONArray?.strings(): List<String> = this?.let { array -> (0 until array.length()).map { array.getString(it) } }.orEmpty()
        fun JSONObject.text(key: String): String? = if (isNull(key)) null else optString(key).takeIf { it.isNotEmpty() }
    }
}
