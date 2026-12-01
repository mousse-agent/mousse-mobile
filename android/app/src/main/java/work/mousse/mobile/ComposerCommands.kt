package work.mousse.mobile

import android.content.Context
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.foundation.layout.padding
import androidx.compose.ui.unit.dp
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.TextFieldValue
import kotlinx.coroutines.delay
import uniffi.mousse_mobile_core.MobileFileMatches
import uniffi.mousse_mobile_core.MobileSlashCommand
import uniffi.mousse_mobile_core.MobileSuggestion
import uniffi.mousse_mobile_core.MobileSuggestionGroup
import uniffi.mousse_mobile_core.MobileSuggestionKind
import uniffi.mousse_mobile_core.MobileThreadActions
import uniffi.mousse_mobile_core.MobileTaggableBot
import uniffi.mousse_mobile_core.botMention
import uniffi.mousse_mobile_core.expandBotMentions
import uniffi.mousse_mobile_core.mentionQuery
import uniffi.mousse_mobile_core.taggableBots
import uniffi.mousse_mobile_core.mentionSkills
import uniffi.mousse_mobile_core.replaceTokenAtCaret
import uniffi.mousse_mobile_core.skillSlashQuery
import uniffi.mousse_mobile_core.slashCommand
import uniffi.mousse_mobile_core.slashQuery
import uniffi.mousse_mobile_core.slashSections
import uniffi.mousse_mobile_core.suggestionRecentKey
import uniffi.mousse_mobile_core.takeSkillToken

/** What the composer does with a picked row or a typed command. */
internal sealed interface ComposerCommandAction {
    /** Run a command now: `stop`, `new`, or `steer` with its text. */
    data class Run(val name: String, val argument: String) : ComposerCommandAction
    /** Put this in the field and keep typing. */
    data class Edit(val value: TextFieldValue) : ComposerCommandAction
}

/**
 * A thread composer's `/` and `@` lists, as desktop's: the commands and skills the thread's computer offers
 * (`composer.options`), kept per thread so they open at once and read again in the background, recent picks first,
 * and the thread's files for `@`. The phone runs the commands itself through its own calls, as desktop's window does;
 * a picked skill is written `@name` and goes with the message as its skill.
 */
@Stable
internal class ComposerCommands(
    private val controls: MobileThreadActions,
    private val recentStore: android.content.SharedPreferences,
    private val computer: String,
    private val canStartThread: Boolean,
) {
    var items by mutableStateOf(controls.keptSuggestions().items)
        private set
    private var loading by mutableStateOf(false)
    private var failure by mutableStateOf<String?>(null)
    private var files by mutableStateOf<MobileFileMatches?>(null)

    /** Opened by picking `/skills`: only the skills, before anything is typed. */
    var browsing by mutableStateOf<MobileSuggestionGroup?>(null)
        private set

    /** Closed with Back or Escape; the next keystroke opens it again, as on desktop. */
    private var dismissed by mutableStateOf(false)

    /** The rows the phone can act on: `/new` only where a new thread can be started, `/skills` only with skills. */
    private val offered: List<MobileSuggestion>
        get() {
            val anySkill = items.any { it.kind == MobileSuggestionKind.SKILL }
            return items.filter {
                it.kind == MobileSuggestionKind.SKILL ||
                    (it.name != "new" || canStartThread) && (it.name != "skills" || anySkill)
            }
        }

    private fun recent(): List<String> = recentStore.getString(computer, null).orEmpty().split('\n').filter { it.isNotEmpty() }

    private fun remember(item: MobileSuggestion) {
        val key = suggestionRecentKey(item)
        recentStore.edit().putString(computer, (listOf(key) + recent().filter { it != key }).take(8).joinToString("\n")).apply()
    }

    suspend fun refresh() {
        loading = true
        try {
            val read = controls.suggestions()
            if (read.failure == null || read.items.isNotEmpty()) items = read.items
            failure = read.failure
        } finally {
            loading = false
        }
    }

    suspend fun searchFiles(query: String) {
        delay(150)
        files = controls.searchFiles(query)
    }

    /** Typing closes the skills list `/skills` opened, and opens a list Back or Escape closed. */
    fun typed() {
        browsing = null
        dismissed = false
    }

    fun dismiss() {
        browsing = null
        dismissed = true
    }

    /** The command a message is, for the composer to run instead of sending; unknown `/words` send as written. */
    fun command(text: String): MobileSlashCommand? = slashCommand(text, offered)

    /** A message's `@skill` token: the skill to send it with, and the text without it. */
    fun skillIn(text: String): Pair<String, String>? =
        takeSkillToken(text, items)?.let { it.skillId to it.text }

    /**
     * What the list shows for the field, as desktop's composer: the commands and skills for a message that is `/` and
     * one word, the skills for `/skills …` or for a `/` after a space or a line break, the skills and files for an `@`
     * word, each read up to the caret; nothing while a range is selected or after Back or Escape.
     */
    fun view(field: TextFieldValue): CommandView? {
        if (dismissed) return null
        val text = field.text
        val skills = offered.filter { it.kind == MobileSuggestionKind.SKILL }
        val caret = caretSplit(field)
        val skillsFilter = Regex("^/skills(?:\\s+(.*))?$", RegexOption.IGNORE_CASE).find(text)?.groupValues?.get(1)
        return when {
            browsing == MobileSuggestionGroup.SKILLS -> CommandView.Slash(slashSections(skills, "", recent()), "")
            skillsFilter != null && skills.isNotEmpty() -> CommandView.Slash(slashSections(skills, skillsFilter, recent()), skillsFilter)
            else -> slashQuery(text)?.let { CommandView.Slash(slashSections(offered, it, recent()), it) }
                ?: caret?.let { (before, after) -> skillSlashQuery(before, after) }?.takeIf { skills.isNotEmpty() }
                    ?.let { CommandView.Slash(slashSections(skills, it, recent()), it, midMessage = true) }
                ?: caret?.let { mentionQuery(it.first) }?.let { CommandView.Mention(mentionSkills(skills, it), it) }
                ?: command(text)?.takeIf { it.item.hint != null && it.argument.isEmpty() && it.item.name != "skills" }
                    ?.let { CommandView.Hint(it.item) }
        }
    }

    fun note(view: CommandView.Slash): Pair<String?, Tone> = when {
        view.sections.isNotEmpty() -> null to Tone.Neutral
        items.isEmpty() && failure != null -> "Couldn’t load commands. $failure" to Tone.Danger
        items.isEmpty() && loading -> null to Tone.Neutral
        items.isEmpty() -> "This computer offers no commands for phones." to Tone.Neutral
        else -> "Nothing matches. Send it as a message." to Tone.Neutral
    }

    fun loadingRows() = loading && items.isEmpty()

    @Composable
    fun fileRows(query: String): Pair<List<Suggestion>, String?> {
        val found = files?.takeIf { it.query == query } ?: return emptyList<Suggestion>() to null
        val tint = Mousse.colors.textSecondary
        return found.items.map {
            Suggestion("file:${it.path}", it.path, icon = if (it.folder) MousseIcons.folder else MousseIcons.file, tint = tint)
        } to found.failure
    }

    fun filesLoading(query: String) = files?.query != query

    /** What picking [row] from [view] does to [field]. */
    fun pick(row: Suggestion, field: TextFieldValue, view: CommandView?): ComposerCommandAction? {
        browsing = null
        val inPlace = view is CommandView.Mention || (view is CommandView.Slash && view.midMessage)
        if (row.key.startsWith("file:")) return atCaret(field, "@" + row.key.removePrefix("file:"))
        val item = items.firstOrNull { it.key() == row.key } ?: return null
        remember(item)
        val text = field.text
        val typedSlash = slashQuery(text) != null || text.startsWith("/skills", ignoreCase = true)
        return when (item.kind) {
            // A skill typed mid-message goes where it was typed; one picked for the whole message leads it.
            MobileSuggestionKind.SKILL -> if (inPlace) atCaret(field, "@" + item.name) else edit(
                if (typedSlash) "@${item.name} " else "@${item.name} " + text.trimStart(),
            )
            MobileSuggestionKind.COMMAND -> when {
                item.name == "skills" -> {
                    browsing = MobileSuggestionGroup.SKILLS.takeIf { !typedSlash }
                    if (typedSlash) edit("/skills ") else null
                }
                item.hint == null -> ComposerCommandAction.Run(item.name, "")
                else -> edit("/${item.name} " + if (typedSlash) "" else text.trimStart())
            }
        }
    }

    /** Drops a picked command that waits for its text, keeping what was typed after it. */
    fun dismissHint(field: TextFieldValue): TextFieldValue =
        command(field.text)?.let { TextFieldValue(it.argument, TextRange(it.argument.length)) } ?: field

    private fun edit(text: String) = ComposerCommandAction.Edit(TextFieldValue(text, TextRange(text.length)))

    private fun atCaret(field: TextFieldValue, replacement: String): ComposerCommandAction? {
        val (before, after) = caretSplit(field) ?: return null
        return ComposerCommandAction.Edit(tokenEdit(before, after, replacement))
    }

    fun row(item: MobileSuggestion): Suggestion = when (item.kind) {
        MobileSuggestionKind.COMMAND -> Suggestion(
            item.key(), "/" + item.name, item.description.ifBlank { null },
            when (item.name) {
                "new" -> MousseIcons.plus
                "stop" -> MousseIcons.stop
                "steer" -> MousseIcons.steer
                "skills" -> MousseIcons.skill
                else -> MousseIcons.slash
            },
            hint = item.hint,
        )
        MobileSuggestionKind.SKILL -> Suggestion(
            item.key(), item.name, item.description.ifBlank { null }, MousseIcons.skill,
            badge = when (item.scope?.lowercase()) {
                "project" -> "Project"
                "user", "personal", "global" -> "Personal"
                else -> null
            },
        )
    }
}

private fun MobileSuggestion.key() = suggestionRecentKey(this)

/** What a thread composer's list shows. */
internal sealed interface CommandView {
    /** [midMessage]: a `/` after a space or a line break, which lists skills and puts the pick where it was typed. */
    data class Slash(
        val sections: List<uniffi.mousse_mobile_core.MobileSuggestionSection>,
        val query: String,
        val midMessage: Boolean = false,
    ) : CommandView
    data class Mention(val skills: List<MobileSuggestion>, val query: String) : CommandView
    data class Hint(val item: MobileSuggestion) : CommandView
}

@Composable
internal fun rememberComposerCommands(controls: MobileThreadActions, computer: String, canStartThread: Boolean): ComposerCommands {
    val context = LocalContext.current
    return remember(controls, computer, canStartThread) {
        ComposerCommands(controls, context.getSharedPreferences("composer-commands", Context.MODE_PRIVATE), computer, canStartThread)
    }
}

/**
 * The list above a thread composer for what is typed in [field], or the hint for a picked command. Reads the
 * computer's list again each time it opens, and the thread's files for each `@` word.
 */
@Composable
internal fun ComposerCommandList(
    commands: ComposerCommands,
    field: TextFieldValue,
    onAction: (ComposerCommandAction) -> Unit,
    onHintDismiss: (TextFieldValue) -> Unit,
    modifier: Modifier = Modifier,
) {
    val view = commands.view(field)
    val open = view is CommandView.Slash || view is CommandView.Mention
    LaunchedEffect(open) { if (open) commands.refresh() }
    val mention = (view as? CommandView.Mention)?.query
    LaunchedEffect(mention) { if (mention != null) commands.searchFiles(mention) }
    val pick = { row: Suggestion -> commands.pick(row, field, view)?.let(onAction); Unit }
    if (view == null) return
    AboveComposer(modifier) { room ->
        val height = minOf(room, 312.dp)
        when (view) {
            is CommandView.Hint -> ComposerHint(commands.row(view.item), { onHintDismiss(commands.dismissHint(field)) },
                Modifier.padding(bottom = 6.dp))
            is CommandView.Slash -> {
                val (note, tone) = commands.note(view)
                ComposerSuggestions(
                    view.sections.map { section ->
                        SuggestionSection(
                            when (section.group) {
                                MobileSuggestionGroup.RECENT -> "Recent"
                                MobileSuggestionGroup.COMMANDS -> "Commands"
                                MobileSuggestionGroup.SKILLS -> "Skills"
                            },
                            section.items.map(commands::row),
                        )
                    },
                    pick, Modifier.padding(bottom = 6.dp), label = "Commands and skills", loading = commands.loadingRows(),
                    note = note, noteTone = tone, maxHeight = height,
                )
            }
            is CommandView.Mention -> {
                val (files, failure) = commands.fileRows(view.query)
                val searching = commands.filesLoading(view.query)
                ComposerSuggestions(
                    listOf(SuggestionSection("Skills", view.skills.map(commands::row)), SuggestionSection("Files", files)),
                    pick, Modifier.padding(bottom = 6.dp), label = "Mentions", loading = searching,
                    note = failure ?: if (!searching && files.isEmpty() && view.skills.isEmpty()) "No skills or files match." else null,
                    noteTone = if (failure != null) Tone.Danger else Tone.Neutral, maxHeight = height,
                )
            }
        }
    }
}

/** The text before and after the caret, or null while a range is selected (no list opens then, as on desktop). */
internal fun caretSplit(field: TextFieldValue): Pair<String, String>? {
    if (!field.selection.collapsed) return null
    val at = field.selection.start.coerceIn(0, field.text.length)
    return field.text.substring(0, at) to field.text.substring(at)
}

/** The field after a pick replaced the word before the caret, with the caret after what was put in. */
internal fun tokenEdit(before: String, after: String, replacement: String): TextFieldValue {
    val edit = replaceTokenAtCaret(before, after, replacement)
    return TextFieldValue(edit.before + edit.after, TextRange(edit.before.length))
}

/**
 * The owner's other bots on a bot chat's computer, for its `@` list. A chat's own view carries only its bot, so the chat
 * opens the computer's bot list when [wanted] (the first `@` typed) and keeps [rows] (null while it loads).
 */
@Stable
internal class BotMentionFeed {
    var wanted by mutableStateOf(false)
    var rows by mutableStateOf<List<uniffi.mousse_mobile_core.MobileBotRow>?>(null)
}

/**
 * A bot chat's `@` list, as desktop's: the owner's other bots on the chat's computer, names that start with what is
 * typed first. A pick writes `@Name` in the field and remembers the bot; when the message goes, each `@Name` still
 * standing becomes desktop's tag, `[@Name](mousse://bot/<id>)`.
 */
@Stable
internal class BotMentions {
    /** The bots to offer, refreshed by the composer from the chat's list. */
    var offered: List<MobileTaggableBot> = emptyList()
    private val picked = mutableListOf<MobileTaggableBot>()
    private var dismissed by mutableStateOf(false)

    fun typed() {
        dismissed = false
    }

    fun dismiss() {
        dismissed = true
    }

    /** The `@word` being typed at the caret, or null. */
    fun query(field: TextFieldValue): String? = if (dismissed) null else caretSplit(field)?.let { mentionQuery(it.first) }

    fun matches(query: String): List<MobileTaggableBot> = taggableBots(offered, query)

    fun pick(bot: MobileTaggableBot, field: TextFieldValue): TextFieldValue? {
        val (before, after) = caretSplit(field) ?: return null
        picked.removeAll { it.id == bot.id }
        picked += bot
        return tokenEdit(before, after, botMention(bot.name))
    }

    /** The message as it goes: picked bots as desktop's tags. */
    fun expand(text: String): String = if (picked.isEmpty()) text else expandBotMentions(text, picked)

    fun sent() {
        picked.clear()
    }
}

/** The `@` list above a bot chat's composer: each bot's face and name. */
@Composable
internal fun BotMentionList(
    mentions: BotMentions,
    field: TextFieldValue,
    feed: BotMentionFeed,
    onEdit: (TextFieldValue) -> Unit,
) {
    val query = mentions.query(field)
    LaunchedEffect(query != null) { if (query != null) feed.wanted = true }
    if (query == null) return
    val rows = feed.rows
    mentions.offered = rows.orEmpty().map { MobileTaggableBot(it.id, it.name) }
    val found = mentions.matches(query)
    val byId = rows.orEmpty().associateBy { it.id }
    AboveComposer { room ->
        ComposerSuggestions(
            listOf(
                SuggestionSection("Bots", found.map { bot ->
                    val row = byId[bot.id]
                    Suggestion(
                        "bot:${bot.id}", bot.name, row?.description, MousseIcons.mouse,
                        art = row?.let { { BotFace(it, null, 36.dp, motion = FaceMotion.Still) } },
                    )
                }),
            ),
            onPick = { suggestion ->
                found.firstOrNull { "bot:${it.id}" == suggestion.key }?.let { bot -> mentions.pick(bot, field)?.let(onEdit) }
            },
            modifier = Modifier.padding(bottom = 6.dp),
            label = "Bots to tag",
            loading = rows == null,
            note = if (rows != null && found.isEmpty()) (if (rows.isEmpty()) "No other bots on this computer." else "No bot matches.") else null,
            maxHeight = minOf(room, 312.dp),
        )
    }
}
