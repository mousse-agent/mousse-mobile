package work.mousse.mobile

import android.content.Context
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import uniffi.mousse_mobile_core.CallFailureKind
import uniffi.mousse_mobile_core.ComputerStatus
import uniffi.mousse_mobile_core.ComputerStatusKind
import uniffi.mousse_mobile_core.MobileConnectionInfo
import uniffi.mousse_mobile_core.InvitationArrival
import uniffi.mousse_mobile_core.MobileFile
import uniffi.mousse_mobile_core.MobileFilePolicy
import uniffi.mousse_mobile_core.InvitationDetails
import uniffi.mousse_mobile_core.MobileActionFailure
import uniffi.mousse_mobile_core.MobileBotCard
import uniffi.mousse_mobile_core.MobileBotCardKind
import uniffi.mousse_mobile_core.MobileBotChoice
import uniffi.mousse_mobile_core.MobileBotMessage
import uniffi.mousse_mobile_core.MobileBotQuote
import uniffi.mousse_mobile_core.MobileBotMedia
import uniffi.mousse_mobile_core.MobileAppletAppearance
import uniffi.mousse_mobile_core.MobileAppletPage
import uniffi.mousse_mobile_core.MobileAppletRef
import uniffi.mousse_mobile_core.MobileApplets
import uniffi.mousse_mobile_core.MobileBotRow
import uniffi.mousse_mobile_core.MobileBotView
import uniffi.mousse_mobile_core.MobileBots
import uniffi.mousse_mobile_core.MobileComposer
import uniffi.mousse_mobile_core.MobileConversation
import uniffi.mousse_mobile_core.MobileImage
import uniffi.mousse_mobile_core.MobileHome
import uniffi.mousse_mobile_core.MobileLists
import uniffi.mousse_mobile_core.MobileFileInfo
import uniffi.mousse_mobile_core.MobileReach
import uniffi.mousse_mobile_core.MobileMedia
import uniffi.mousse_mobile_core.MobileMediaKind
import uniffi.mousse_mobile_core.MobileMessage
import uniffi.mousse_mobile_core.MobileModel
import uniffi.mousse_mobile_core.MobileModelSelection
import uniffi.mousse_mobile_core.MobileModels
import uniffi.mousse_mobile_core.MobileOption
import uniffi.mousse_mobile_core.MobileOutbox
import uniffi.mousse_mobile_core.MobileOutgoing
import uniffi.mousse_mobile_core.MobileOutgoingStatus
import uniffi.mousse_mobile_core.MobilePairing
import uniffi.mousse_mobile_core.MobilePhoto
import uniffi.mousse_mobile_core.MobileProjectChoice
import uniffi.mousse_mobile_core.MobileProjectChoices
import uniffi.mousse_mobile_core.MobileQuestion
import uniffi.mousse_mobile_core.MobileRequest
import uniffi.mousse_mobile_core.MobileSendResult
import uniffi.mousse_mobile_core.MobileSessions
import uniffi.mousse_mobile_core.MobileSuggestions
import uniffi.mousse_mobile_core.MobileFileMatch
import uniffi.mousse_mobile_core.MobileFileMatches
import uniffi.mousse_mobile_core.mobileAppletDocument
import uniffi.mousse_mobile_core.mobileBotApplets
import uniffi.mousse_mobile_core.mobileShowCards
import uniffi.mousse_mobile_core.readThreadRow
import uniffi.mousse_mobile_core.suggestionsFromOptions
import uniffi.mousse_mobile_core.MobileThread
import uniffi.mousse_mobile_core.MobileThreadActions
import uniffi.mousse_mobile_core.MobileThreadList
import uniffi.mousse_mobile_core.MobileThreadLinks
import uniffi.mousse_mobile_core.MobileThreadPeek
import uniffi.mousse_mobile_core.MobileThreadReach
import uniffi.mousse_mobile_core.MobileThreadMedia
import uniffi.mousse_mobile_core.MobileThreadRow
import uniffi.mousse_mobile_core.MobileThreadStart
import uniffi.mousse_mobile_core.MobileThreadStartResult
import uniffi.mousse_mobile_core.MobileTurnEnd
import uniffi.mousse_mobile_core.MobileWorkspace
import uniffi.mousse_mobile_core.NoHandle
import uniffi.mousse_mobile_core.PairingAttempt
import uniffi.mousse_mobile_core.PairingException
import uniffi.mousse_mobile_core.PairingStatus
import uniffi.mousse_mobile_core.PairingStep
import uniffi.mousse_mobile_core.SessionStatuses
import uniffi.mousse_mobile_core.WorkspaceEntry
import uniffi.mousse_mobile_core.WorkspaceException
import uniffi.mousse_mobile_core.WorkspacePreview

/**
 * Debug-only demo data: serves fixtures/demo/demo.json through fake core objects, so every screen
 * renders and reacts without a paired computer. Never part of release builds.
 */
internal class DemoWorld(private val context: Context, private val data: JSONObject, empty: Boolean) {
    private val computers = if (empty) emptyList() else data.getJSONArray("computers").objects().map {
        ComputerStatus(it.getString("id"), it.getString("name"), computerKind(it.getString("status")))
    }
    private val conversations = mutableMapOf<String, MutableStateFlow<MobileConversation>>()
    private val chats = mutableMapOf<String, MutableStateFlow<MobileBotView>>()
    private val created = mutableListOf<MobileThreadRow>()
    private val panels = DemoPanels(context, data.optJSONObject("botPanels"))

    val sessions: MobileSessions = DemoSessions()
    val core: CoreObjects = DemoCore()

    fun computerName(id: String) = computers.firstOrNull { it.identity == id }?.name.orEmpty()
    fun threadTitle(id: String) = demoHome.current().let { view -> (view.threads + view.archived).firstOrNull { it.id == id }?.title }
        ?: data.getJSONObject("threadLists").keys().asSequence()
            .flatMap { threadList(it).threads }.firstOrNull { it.id == id }?.title.orEmpty()
    fun botName(computer: String, id: String) = botView(computer, null).bots.firstOrNull { it.id == id }?.name
        ?: demoHome.current().bots.firstOrNull { it.computer == computer && it.bot.id == id }?.bot?.name.orEmpty()

    private fun threadList(computer: String?): MobileThreadList {
        val lists = data.getJSONObject("threadLists")
        val list = computer?.let { lists.optJSONObject(it) }
            ?: return MobileThreadList(1u, true, "m1", emptyList(), null, null)
        val rows = list.getJSONArray("threads").objects().map {
            MobileThreadRow(it.getString("id"), it.getString("title"), it.text("project"), it.text("activity"), it.text("updatedAt"))
        }
        return MobileThreadList(
            1u, list.optBoolean("loaded", true), "m1",
            (if (computer == "studio") created else emptyList<MobileThreadRow>()) + rows,
            list.text("failure")?.let(::failureKind), list.text("reason"),
        )
    }

    private fun conversation(thread: String) = conversations.getOrPut(thread) {
        val value = data.getJSONObject("conversations").optJSONObject(thread) ?: JSONObject("""{"loaded":true}""")
        MutableStateFlow(MobileConversation(
            revision = 1u,
            loaded = value.optBoolean("loaded", true),
            messages = value.optJSONArray("messages").objects().map(::message),
            working = value.optBoolean("working"),
            runId = value.text("runId"),
            requests = value.optJSONArray("requests").objects().map(::request),
            settingsRevision = 1u,
            model = value.optJSONObject("model")?.let { MobileModelSelection(it.getString("id"), it.text("provider"), null, it.text("effort")) },
            access = null,
            hasEarlier = value.optBoolean("hasEarlier"),
            viewingHistory = false,
            failure = value.text("failure")?.let(::failureKind),
            reason = value.text("reason"),
        ))
    }

    // A `raw` row is stored as the computer stores it and read by the core, as a real thread reads it.
    private fun message(value: JSONObject) = value.optJSONObject("raw")?.let { readThreadRow(it.toString()) } ?: MobileMessage(
        id = value.getString("id"),
        role = value.getString("role"),
        step = value.text("step"),
        text = value.getString("text"),
        attachments = false,
        shortened = value.optBoolean("shortened"),
        media = media(value.optJSONArray("media")),
        hidden = false,
        sendKeys = emptyList(),
        outcome = value.text("outcome")?.let { MobileTurnEnd.valueOf(it.uppercase()) },
        applets = emptyList(),
    )

    private fun media(list: JSONArray?) = list.objects().map {
        MobileMedia(
            kind = MobileMediaKind.valueOf(it.optString("kind", "picture").uppercase()),
            name = it.getString("name"),
            index = if (it.has("index")) it.getInt("index").toUInt() else null,
            source = it.text("source"),
            path = it.text("path"),
            url = it.text("url"),
            mime = it.text("mime"),
            size = if (it.has("size")) it.getLong("size").toULong() else null,
            note = it.text("note"),
        )
    }

    /** A fixture picture by where the message names it; anything else reads as missing, as a gone file does. */
    private fun picture(item: MobileMedia): MobileImage {
        val images = data.getJSONObject("images")
        val file = listOfNotNull(item.path, item.source, item.name).firstNotNullOfOrNull { images.text(it) }
            ?: return MobileImage(ByteArray(0), "File not found")
        return MobileImage(asset(file), null)
    }

    private fun card(value: JSONObject?) = value?.let {
        MobileBotCard(
            kind = MobileBotCardKind.valueOf(it.getString("kind").uppercase()),
            id = it.getString("id"),
            seq = 1u,
            title = it.getString("title"),
            lines = it.optJSONArray("lines").strings(),
            content = it.text("content"),
            choices = it.optJSONArray("choices").objects().map { choice ->
                MobileBotChoice(choice.getString("id"), choice.getString("label"), choice.text("detail"), choice.text("unavailable"))
            },
            settled = it.text("settled"),
            blocked = it.text("blocked"),
            other = it.optBoolean("other"),
            digest = null,
        )
    }

    private fun request(value: JSONObject) = MobileRequest(
        id = value.getString("id"),
        approval = value.optBoolean("approval"),
        notes = value.optJSONArray("notes").strings(),
        questions = value.getJSONArray("questions").objects().map { question ->
            MobileQuestion(
                question.getString("id"), question.getString("prompt"), question.optBoolean("multiple"),
                question.getJSONArray("options").objects().map { MobileOption(it.getString("id"), it.getString("label")) },
            )
        },
    )

    private fun botView(computer: String, bot: String?): MobileBotView {
        val value = data.getJSONObject("bots").optJSONObject(computer) ?: JSONObject("""{"loaded":true,"bots":[]}""")
        val bots = value.getJSONArray("bots").objects().map {
            MobileBotRow(
                id = it.getString("id"),
                name = it.getString("name"),
                colour = it.getString("colour").removePrefix("#").toUInt(16),
                appearance = it.getString("appearance"),
                faceLayers = it.getJSONArray("faceLayers").strings(),
                description = it.text("description"),
                status = it.text("status"),
                state = it.text("state"),
                lastOutcome = it.text("lastOutcome"),
                faceDrawn = it.optBoolean("faceDrawn"),
            ).let(panels::row)
        }
        val chat = bot?.let { data.getJSONObject("botChats").optJSONObject(it) } ?: JSONObject()
        return MobileBotView(
            revision = 1u,
            loaded = value.optBoolean("loaded", true),
            canSend = value.optBoolean("canSend"),
            canAttach = value.optBoolean("canAttach"),
            bots = if (bot == null) bots else bots.filter { it.id == bot },
            messages = chat.optJSONArray("messages").objects().map {
                // Cards and applets in desktop's shapes, read by the core's own parsers.
                MobileBotMessage(it.getString("id"), it.getBoolean("owner"), it.getString("text"), it.text("placeholder"),
                    media(it.optJSONArray("media")), emptyList(), card(it.optJSONObject("card")),
                    it.optJSONObject("replyTo")?.let { quote ->
                        MobileBotQuote(quote.getString("id"), quote.optString("author") == "owner", quote.optString("text"), quote.optBoolean("gone"))
                    },
                    reaction = it.text("reaction").takeIf { _ -> !it.getBoolean("owner") },
                    cards = mobileShowCards(it.toString()), applets = mobileBotApplets(it.toString()))
            } + panels.messages(bot),
            reply = null,
            activity = chat.text("activity"),
            live = if (bot == null) null else panels.live(bot),
            failure = null,
            reason = null,
            canReact = bot != null && value.optBoolean("canReact"),
        )
    }

    private fun chat(computer: String, bot: String?) = chats.getOrPut("$computer/$bot") { MutableStateFlow(botView(computer, bot)) }

    private fun models(): MobileModels {
        val value = data.getJSONObject("models")
        val default = value.getJSONObject("defaultModel")
        return MobileModels(
            revision = "m1",
            choices = value.getJSONArray("choices").objects().map {
                MobileModel(it.getString("id"), it.getString("label"), it.getString("provider"), it.getString("providerLabel"), null,
                    it.getJSONArray("efforts").strings(), it.text("defaultEffort"))
            },
            canSetModel = value.optBoolean("canSetModel"),
            defaultModel = MobileModelSelection(default.getString("id"), default.text("provider"), null, default.text("effort")),
            defaultAccess = value.text("defaultAccess"),
            accessChoices = value.getJSONArray("accessChoices").strings(),
            failure = null,
        )
    }

    private fun asset(name: String) = context.assets.open("demo/$name").use { it.readBytes() }

    /**
     * A message a demo thread shows on its way (`sending` in demo.json), with its pictures copied to this phone as the
     * core keeps them, so the bubble shows them from the phone.
     */
    private fun sending(thread: String): List<MobileOutgoing> {
        val entry = data.getJSONObject("conversations").optJSONObject(thread)?.optJSONObject("sending") ?: return emptyList()
        val folder = File(context.cacheDir, "demo-shown/$thread").apply { mkdirs() }
        val pictures = entry.getJSONArray("pictures").strings().mapIndexed { index, name ->
            File(folder, index.toString()).apply { writeBytes(asset(name)) }.path
        }
        val key = "demo-sending-$thread"
        return listOf(MobileOutgoing(key, entry.text("text").orEmpty(), pictures.size.toUInt(), 0u, pictures,
            MobileOutgoingStatus.SENDING, listOf(key), null))
    }

    private inner class DemoCore : CoreObjects() {
        override fun lists(sessions: MobileSessions, computer: String): MobileLists = StaticList(threadList(computer))
        override fun thread(sessions: MobileSessions, computer: String, thread: String): MobileThread = DemoThread(conversation(thread))
        override fun composer(sessions: MobileSessions, computer: String, thread: String): MobileComposer =
            DemoComposer(filePolicy(computer, bot = false), sending(thread)) { text, key -> sendToThread(thread, text, key) }
        override fun botComposer(sessions: MobileSessions, computer: String, bot: String): MobileComposer =
            DemoComposer(filePolicy(computer, bot = true)) { text, key -> sendToBot(chat(computer, bot), text, key) }
        override fun media(sessions: MobileSessions, computer: String, thread: String): MobileThreadMedia = DemoMedia(thread)
        override fun workspace(sessions: MobileSessions, computer: String, thread: String): MobileWorkspace = DemoWorkspace()
        override fun bots(sessions: MobileSessions, computer: String, bot: String?): MobileBots = DemoBots(chat(computer, bot))
        override fun botMedia(sessions: MobileSessions, computer: String, bot: String): MobileBotMedia = DemoBotMedia()
        override fun botApplets(sessions: MobileSessions, computer: String, bot: String): MobileApplets = DemoApplets()
        override fun threadApplets(sessions: MobileSessions, computer: String, thread: String): MobileApplets = DemoApplets()
        override fun threadStart(sessions: MobileSessions, computer: String): MobileThreadStart = DemoStart()
        override fun botPanel(sessions: MobileSessions, computer: String, bot: String) = panels.panel(bot, chat(computer, bot))
        override fun botBrowser(sessions: MobileSessions, computer: String, bot: String, width: UInt, fps: UInt) = panels.browser(bot, fps)
        override fun home(sessions: MobileSessions): MobileHome = demoHome
        override fun reach(sessions: MobileSessions, computer: String): List<MobileReach> = DemoHome.reach(data.optJSONObject("reach"), computer)
        override fun links(sessions: MobileSessions): MobileThreadLinks = DemoLinks()
    }

    private val demoHome by lazy {
        DemoHome(if (computers.isEmpty()) JSONObject().put("computers", JSONArray()) else data.getJSONObject("home"), data.optJSONObject("usage"))
    }

    private suspend fun sendToThread(thread: String, text: String, key: String) {
        val flow = conversation(thread)
        flow.update {
            it.copy(revision = it.revision + 1u, working = true, runId = "run-demo",
                messages = it.messages + MobileMessage("u-$key", "user", null, text, false, false, emptyList(), false, listOf(key), null))
        }
        delay(2500)
        flow.update {
            it.copy(revision = it.revision + 1u, working = false, runId = null,
                messages = it.messages + MobileMessage("a-$key", "assistant", null,
                    "This is demo mode, so nothing ran. In the real app the computer would answer here.",
                    false, false, emptyList(), false, emptyList(), null))
        }
    }

    private suspend fun sendToBot(flow: MutableStateFlow<MobileBotView>, text: String, key: String) {
        val name = flow.value.bots.firstOrNull()?.name ?: "The bot"
        flow.update {
            it.copy(revision = it.revision + 1u, activity = "$name is thinking…",
                messages = it.messages + MobileBotMessage("u-$key", true, text, null, emptyList(), listOf(key), null))
        }
        delay(2500)
        flow.update {
            it.copy(revision = it.revision + 1u, activity = null,
                messages = it.messages + MobileBotMessage("b-$key", false,
                    "Demo mode: I can't run anything, but this is where my answer would appear.", null, emptyList(), emptyList(), null))
        }
    }

    private inner class DemoSessions : MobileSessions(NoHandle) {
        override fun statuses() = SessionStatuses(1u, computers)
        override suspend fun nextStatuses(afterRevision: ULong): SessionStatuses = awaitCancellation()
        override fun networkChanged() = Unit
        override fun peersChanged() = Unit
        override fun setForeground(foreground: Boolean) = Unit
        // The home drops a forgotten computer, as the core does when it deletes the pairing.
        override fun forget(computer: String) = demoHome.forget(computer)
        override fun connections() = emptyList<MobileConnectionInfo>()
    }

    private class StaticList(private val value: MobileThreadList) : MobileLists(NoHandle) {
        override fun current() = value
        override suspend fun next(after: ULong): MobileThreadList = awaitCancellation()
        override fun stop() = Unit
    }

    private inner class DemoThread(private val state: MutableStateFlow<MobileConversation>) : MobileThread(NoHandle) {
        private val actions = DemoActions(state)
        override fun current() = state.value
        override suspend fun next(after: ULong) = state.first { it.revision > after }
        override fun controls(): MobileThreadActions = actions
        override fun earlier() = Unit
        override fun latest() = Unit
        override fun stop() = Unit
    }

    private inner class DemoActions(private val state: MutableStateFlow<MobileConversation>) : MobileThreadActions(NoHandle) {
        override suspend fun answer(request: String, selections: Map<String, List<String>>): MobileActionFailure? {
            state.update { it.copy(revision = it.revision + 1u, requests = it.requests.filterNot { r -> r.id == request }) }
            return null
        }
        override suspend fun models(revision: String?) = models()
        override suspend fun setAccess(mode: String, revision: ULong): MobileActionFailure? {
            state.update { it.copy(revision = it.revision + 1u, settingsRevision = revision + 1u, access = mode) }
            return null
        }
        override suspend fun setModel(model: MobileModel, effort: String?, revision: ULong?): MobileActionFailure? {
            state.update {
                it.copy(revision = it.revision + 1u, settingsRevision = (revision ?: 1u) + 1u,
                    model = MobileModelSelection(model.id, model.provider, model.instance, effort))
            }
            return null
        }
        override suspend fun steer(run: String, text: String): MobileActionFailure? = null
        override suspend fun stopTurn(run: String): MobileActionFailure? {
            state.update { it.copy(revision = it.revision + 1u, working = false, runId = null) }
            return null
        }
        override fun watchCatalog(): MobileLists = StaticList(MobileThreadList(1u, true, "m1", emptyList(), null, null))
        override fun keptSuggestions() = MobileSuggestions(suggestionsFromOptions(data.getJSONObject("composerOptions").toString()), false, null)
        override suspend fun suggestions(): MobileSuggestions {
            delay(300)
            return keptSuggestions().copy(fresh = true)
        }
        override suspend fun searchFiles(query: String): MobileFileMatches {
            delay(200)
            val files = data.getJSONObject("files")
            val all = files.keys().asSequence().flatMap { files.getJSONArray(it).objects().asSequence() }
                .map { MobileFileMatch(it.getString("path"), it.getBoolean("directory")) }
            return MobileFileMatches(query, all.filter { it.path.contains(query, ignoreCase = true) }.take(20).toList(), null)
        }
    }

    /**
     * What a demo chat takes besides pictures: a bot's chat takes any file, as desktop's does; a thread takes what its
     * computer lists under `filePolicies` in demo.json, and nothing on a computer not listed there.
     */
    private fun filePolicy(computer: String, bot: Boolean): MobileFilePolicy {
        if (bot) return MobileFilePolicy(true, 10u, 25uL * 1024uL * 1024uL, emptyList(), true, null, null)
        val entry = data.optJSONObject("filePolicies")?.optJSONObject(computer)
            ?: return MobileFilePolicy(false, 0u, 0uL, emptyList(), false, "Your computer doesn’t accept files from phones yet.", null)
        val extensions = entry.getJSONArray("extensions").let { list -> (0 until list.length()).map(list::getString) }
        return MobileFilePolicy(true, entry.getInt("maxFiles").toUInt(), entry.getLong("maxBytes").toULong(), extensions, false, null, null)
    }

    private class DemoComposer(
        private val demoFilePolicy: MobileFilePolicy,
        sending: List<MobileOutgoing> = emptyList(),
        private val deliver: suspend (String, String) -> Unit,
    ) : MobileComposer(NoHandle) {
        private val outbox = MutableStateFlow(MobileOutbox(1u, sending))
        private var sent = 0
        override fun currentOutbox() = outbox.value
        override suspend fun nextOutbox(after: ULong) = outbox.first { it.revision > after }
        override fun hasPending() = false
        override fun discardPending() = false
        override fun confirmOutgoing(confirmed: List<String>) {
            outbox.update { box ->
                val rows = box.rows.filterNot { row -> row.keys.all { it in confirmed } }
                if (rows.size == box.rows.size) box else MobileOutbox(box.revision + 1u, rows)
            }
        }
        override suspend fun retry() = MobileSendResult(null, null)
        override suspend fun filePolicy() = demoFilePolicy
        override suspend fun sendMessage(text: String, photos: List<MobilePhoto>, files: List<MobileFile>, skill: String?, replyTo: String?) =
            post(if (skill == null) text else "[$skill] $text", photos.size, files.size)
        override suspend fun send(text: String, photos: List<MobilePhoto>) = post(text, photos.size, 0)
        private suspend fun post(text: String, photos: Int, files: Int): MobileSendResult {
            // What would go to the computer, for checking a walk (a bot tag's wire form, say) with logcat.
            android.util.Log.i("MousseDemo", "sent: $text")
            val key = "demo-${++sent}"
            val row = MobileOutgoing(key, text, photos.toUInt(), files.toUInt(), emptyList(), MobileOutgoingStatus.SENDING, listOf(key), null)
            outbox.update { MobileOutbox(it.revision + 1u, it.rows + row) }
            delay(400)
            outbox.update { box -> MobileOutbox(box.revision + 1u, box.rows.map { if (it.id == key) it.copy(status = MobileOutgoingStatus.SENT) else it }) }
            deliver(text, key)
            return MobileSendResult(null, null)
        }
    }

    /** Linked threads the home doesn't list, answered from `linkPeeks` in the fixture after a short wait. */
    private inner class DemoLinks : MobileThreadLinks(NoHandle) {
        override fun kept(computer: String?, thread: String): MobileThreadPeek? = null
        override suspend fun peek(computer: String?, thread: String): MobileThreadPeek {
            delay(400)
            val value = data.optJSONObject("linkPeeks")?.optJSONObject(thread)
            val reach = when (value?.text("reach")) {
                "readable" -> MobileThreadReach.READABLE
                "unreachable" -> MobileThreadReach.UNREACHABLE
                else -> MobileThreadReach.NOT_HERE
            }
            return MobileThreadPeek(thread, value?.text("computer") ?: computer, reach, value?.text("title"),
                value?.text("activity"), false, if (reach == MobileThreadReach.UNREACHABLE) CallFailureKind.OFFLINE else null)
        }
    }

    private inner class DemoMedia(private val thread: String) : MobileThreadMedia(NoHandle) {
        override suspend fun fullText(message: String, previous: String?, next: String?): String? =
            data.getJSONObject("conversations").optJSONObject(thread)?.optJSONObject("fullTexts")?.text(message)
        override suspend fun image(message: String, item: MobileMedia): MobileImage {
            delay(400)
            return picture(item)
        }
    }

    private inner class DemoBotMedia : MobileBotMedia(NoHandle) {
        override suspend fun image(item: MobileMedia): MobileImage {
            delay(400)
            return picture(item)
        }
        override suspend fun info(item: MobileMedia): MobileFileInfo {
            val file = data.optJSONObject("botFiles")?.optJSONObject(item.path.orEmpty())
                ?: return MobileFileInfo(0u, "", "File not found")
            return MobileFileInfo(file.getLong("size").toULong(), file.getString("mime"), null)
        }
        override suspend fun save(item: MobileMedia, to: String): MobileFileInfo {
            val info = info(item)
            if (info.reason == null) java.io.File(to).writeText("Demo file: ${item.name}")
            return info
        }
    }

    /** Applets from `applets` in demo.json, built into a page by the core's own page builder; saves stay here. */
    private inner class DemoApplets : MobileApplets(NoHandle) {
        private val saved = mutableMapOf<String, String>()

        override suspend fun open(message: String, applet: MobileAppletRef, appearance: MobileAppletAppearance): MobileAppletPage {
            delay(300)
            val kept = data.optJSONObject("applets")?.optJSONObject(applet.appletId)
                ?: return MobileAppletPage(null, "Can’t be read", false)
            val html = mobileAppletDocument(kept.getJSONObject("source").toString(), saved[applet.appletId], appearance)
            return MobileAppletPage(html, if (html == null) "Can’t be read" else null, false)
        }

        override suspend fun saveState(message: String, applet: MobileAppletRef, stateJson: String): String? {
            saved[applet.appletId] = stateJson
            return null
        }
    }

    private inner class DemoWorkspace : MobileWorkspace(NoHandle) {
        override suspend fun files(path: String): List<WorkspaceEntry> {
            delay(150)
            val entries = data.getJSONObject("files").optJSONArray(path)
                ?: throw WorkspaceException.Call(CallFailureKind.DID_NOT_ANSWER, "The computer didn’t answer.")
            return entries.objects().map { WorkspaceEntry(it.getString("name"), it.getString("path"), it.getBoolean("directory")) }
        }
        override suspend fun preview(path: String): WorkspacePreview {
            data.getJSONObject("previews").text(path)?.let { return WorkspacePreview.Text(it) }
            data.getJSONObject("images").text(path)?.let { return WorkspacePreview.Image(asset(it)) }
            throw WorkspaceException.Call(CallFailureKind.DID_NOT_ANSWER, "This file can’t be shown.")
        }
    }

    private inner class DemoBots(private val state: MutableStateFlow<MobileBotView>) : MobileBots(NoHandle) {
        override fun current() = state.value
        override suspend fun next(after: ULong) = state.first { it.revision > after }
        override suspend fun face(bot: String): ByteArray? = null
        override suspend fun answer(card: String, choice: String): MobileActionFailure? {
            delay(300)
            state.update { view ->
                view.copy(revision = view.revision + 1u, messages = view.messages.map { message ->
                    val shown = message.card?.takeIf { it.id == card } ?: return@map message
                    val label = shown.choices.firstOrNull { it.id == choice }?.label
                    message.copy(card = shown.copy(choices = emptyList(), other = false, settled = label?.let { "Answered: $it" } ?: "Answered"))
                })
            }
            return null
        }
        // A reaction is set at once, as the computer answers it.
        override suspend fun react(message: String, emoji: String?): MobileActionFailure? {
            state.update { view ->
                view.copy(revision = view.revision + 1u, messages = view.messages.map {
                    if (it.id == message && !it.owner) it.copy(reaction = emoji, reactionPending = false) else it
                })
            }
            return null
        }
        override fun stop() = Unit
    }

    private inner class DemoStart : MobileThreadStart(NoHandle) {
        override suspend fun projects() = MobileProjectChoices(
            data.getJSONArray("projects").objects().map { MobileProjectChoice(it.getString("id"), it.getString("name")) }, null,
        )
        override suspend fun create(project: String?): MobileThreadStartResult {
            delay(300)
            val row = MobileThreadRow("t-new-${created.size + 1}", "New thread", project, null, null)
            created.add(0, row)
            return MobileThreadStartResult(row, null)
        }
    }

    companion object {
        fun load(context: Context, empty: Boolean): DemoWorld {
            val text = context.assets.open("demo/demo.json").bufferedReader().use { it.readText() }
            return DemoWorld(context.applicationContext, JSONObject(text), empty)
        }

        private fun computerKind(value: String) = when (value) {
            "online" -> ComputerStatusKind.ONLINE
            "connecting" -> ComputerStatusKind.CONNECTING
            "access_denied" -> ComputerStatusKind.ACCESS_DENIED
            "update_needed" -> ComputerStatusKind.UPDATE_NEEDED
            else -> ComputerStatusKind.OFFLINE
        }

        private fun failureKind(value: String) = when (value) {
            "connecting" -> CallFailureKind.CONNECTING
            "busy" -> CallFailureKind.BUSY
            "did_not_answer" -> CallFailureKind.DID_NOT_ANSWER
            "access_denied" -> CallFailureKind.ACCESS_DENIED
            "update_needed" -> CallFailureKind.UPDATE_NEEDED
            "may_have_happened" -> CallFailureKind.MAY_HAVE_HAPPENED
            else -> CallFailureKind.OFFLINE
        }
    }
}

/** Pairing that walks through fixed steps: the route picks where it starts. */
internal class DemoPairing(private val first: PairingStep) : MobilePairing(NoHandle) {
    override fun directAvailable() = true
    override fun inspectInvitation(input: String, arrival: InvitationArrival) =
        InvitationDetails(true, emptyList(), "", emptyList(), false, false)
    override fun startDirect(address: String, code: String, deviceName: String): PairingAttempt = DemoAttempt(first)
    override fun startInvitation(input: String, arrival: InvitationArrival, deviceName: String): PairingAttempt = DemoAttempt(first)

    private class DemoAttempt(first: PairingStep) : PairingAttempt(NoHandle) {
        private val state = MutableStateFlow(PairingStatus(1u, first))
        private fun go(step: PairingStep) = state.update { PairingStatus(it.revision + 1u, step) }
        override fun status() = state.value
        override suspend fun nextStatus(afterRevision: ULong) = state.first { it.revision > afterRevision }
        override fun cancel() = go(PairingStep.Cancelled)
        override fun submitCode(code: String) {
            go(if (code == "000000") PairingStep.NeedsCode(2u, true) else PairingStep.WaitingForAllow("7Q2KX9MD"))
        }
        override fun updateDiscovery(instance: String, addresses: List<String>) = Unit
    }

    companion object {
        fun step(name: String): PairingStep? = when (name) {
            "code" -> PairingStep.NeedsCode(3u, false)
            "wrong-code" -> PairingStep.NeedsCode(2u, true)
            "connecting" -> PairingStep.Connecting
            "waiting" -> PairingStep.WaitingForAllow("7Q2KX9MD")
            "paired" -> PairingStep.Paired("studio", "Studio Mac", null)
            "failed" -> PairingStep.Failed(PairingException.Unreachable(), null)
            else -> null
        }
    }
}

private fun JSONArray?.objects(): List<JSONObject> = this?.let { array -> List(array.length()) { array.getJSONObject(it) } }.orEmpty()
private fun JSONArray?.strings(): List<String> = this?.let { array -> List(array.length()) { array.getString(it) } }.orEmpty()
private fun JSONObject.text(name: String): String? = if (isNull(name)) null else optString(name)
