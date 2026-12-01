package work.mousse.mobile

import android.content.Context
import android.content.SharedPreferences
import android.graphics.Paint
import uniffi.mousse_mobile_core.emojiGroups
import uniffi.mousse_mobile_core.emojiRecentAfter
import uniffi.mousse_mobile_core.emojiSearch

/**
 * The emoji [EmojiPicker] offers on this phone: the core's list (Unicode's, by group) with only the emoji the system
 * font has a glyph for, so none shows as a box. The check runs once, over about 1,900 emoji: read [groups] off the main
 * thread the first time.
 */
object EmojiCatalog {
    private class Loaded(val groups: List<EmojiGroup>, val names: Map<String, String>)

    @Volatile private var loaded: Loaded? = null

    private fun load(): Loaded = loaded ?: synchronized(this) {
        loaded ?: run {
            val paint = Paint()
            val groups = emojiGroups(null).mapNotNull { group ->
                val items = group.items.filter { paint.hasGlyph(it.emoji) }.map { EmojiItem(it.emoji, it.name) }
                items.takeIf { it.isNotEmpty() }?.let { EmojiGroup(group.id, group.title, emojiGroupIcon(group.id), it) }
            }
            Loaded(groups, groups.flatMap { it.items }.associate { it.emoji to it.name }).also { loaded = it }
        }
    }

    /** Unicode's groups in order, holding what this phone draws. */
    fun groups(): List<EmojiGroup> = load().groups

    /** The emoji this phone draws whose names match [query], best first, at most [limit]. */
    fun search(query: String, limit: Int = 60): List<EmojiItem> {
        val names = load().names
        // Ask for extra, as a few answers may be ones this phone can't draw.
        return emojiSearch(query, (limit * 2).toUInt(), null)
            .filter { it.emoji in names }
            .take(limit)
            .map { EmojiItem(it.emoji, it.name) }
    }

    /** The Recent tab for the stored picks this phone still draws, or null when there are none. */
    fun recent(picks: List<String>): EmojiGroup? {
        val names = load().names
        val items = picks.mapNotNull { emoji -> names[emoji]?.let { EmojiItem(emoji, it) } }
        return items.takeIf { it.isNotEmpty() }?.let { EmojiGroup("recent", "Recent", emojiGroupIcon("recent"), it) }
    }
}

/** The emoji picked last on this phone, newest first, at most 32 (the core's [emojiRecentAfter] keeps the rule). */
class EmojiRecents(private val store: SharedPreferences) {
    constructor(context: Context) : this(context.getSharedPreferences("emoji", Context.MODE_PRIVATE))

    fun load(): List<String> = store.getString(KEY, null).orEmpty().split('\n').filter { it.isNotEmpty() }

    /** Puts [emoji] first and returns the new list. */
    fun add(emoji: String): List<String> {
        val next = emojiRecentAfter(load(), emoji)
        store.edit().putString(KEY, next.joinToString("\n")).apply()
        return next
    }

    private companion object {
        const val KEY = "recent"
    }
}
