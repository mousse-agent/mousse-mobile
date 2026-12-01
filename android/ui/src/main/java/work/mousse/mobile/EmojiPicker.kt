package work.mousse.mobile

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** One emoji of a picker: what goes into the text and the name a screen reader says for it. */
@Immutable
data class EmojiItem(val emoji: String, val name: String)

/** A tab of the picker and its run of emoji: the recent ones, or a group such as smileys or flags. */
@Immutable
data class EmojiGroup(val id: String, val title: String, val icon: MousseIcon, val items: List<EmojiItem>)

/** The tab icon for a group id: `recent`, or one of Unicode's groups as the core names them; a smile otherwise. */
fun emojiGroupIcon(id: String): MousseIcon = when (id) {
    "recent" -> MousseIcons.recent
    "people" -> MousseIcons.emojiPeople
    "animals" -> MousseIcons.emojiAnimals
    "food" -> MousseIcons.emojiFood
    "travel" -> MousseIcons.emojiTravel
    "activities" -> MousseIcons.emojiActivities
    "objects" -> MousseIcons.emojiObjects
    "symbols" -> MousseIcons.emojiSymbols
    "flags" -> MousseIcons.emojiFlags
    else -> MousseIcons.smile
}

object EmojiPickerDefaults {
    /** The searching layout's height: the search field and one row of results, above the keyboard. */
    val SearchingHeight = 104.dp
}

private val Cell = 48.dp
private val FieldRow = 56.dp

/**
 * An emoji panel that sits where the keyboard was, [height] tall, in two layouts the caller switches between with
 * [searching]:
 *
 * - full: a search field with backspace beside it, a tab per group (in the order given, so Recent first when the
 *   caller puts it first), and one grid of every group that scrolls across them with the tab following;
 * - searching: the search field, with the keyboard under the panel, and one row of results.
 *
 * Tapping the field focuses it and calls [onSearchFocus] with true: the caller then switches to the searching layout
 * ([EmojiPickerDefaults.SearchingHeight]) and the keyboard comes up for the field. The back arrow, the keyboard's
 * action key or the field losing focus calls it with false. When the caller switches back (also when the keyboard was
 * closed some other way), the field lets go of focus and clears. [search] answers a query at once; a blank query shows
 * the first group. Backspace repeats while held. Each emoji is labelled with its name; all are drawn with the system
 * font. [initialQuery] fills the field the first time, for example to show results without a keyboard.
 */
@Composable
fun EmojiPicker(
    groups: List<EmojiGroup>,
    searching: Boolean,
    height: Dp,
    onPick: (EmojiItem) -> Unit,
    onBackspace: () -> Unit,
    onSearchFocus: (Boolean) -> Unit,
    search: (String) -> List<EmojiItem>,
    modifier: Modifier = Modifier,
    initialQuery: String = "",
) {
    val c = Mousse.colors
    val shown = remember(groups) { groups.filter { it.items.isNotEmpty() } }
    var query by rememberSaveable { mutableStateOf(initialQuery) }
    var focused by remember { mutableStateOf(false) }
    val focusManager = LocalFocusManager.current
    val reportFocus by rememberUpdatedState(onSearchFocus)
    var wasSearching by remember { mutableStateOf(searching) }
    LaunchedEffect(searching) {
        if (wasSearching && !searching) {
            if (focused) focusManager.clearFocus()
            query = ""
        }
        wasSearching = searching
    }
    Column(
        modifier.fillMaxWidth().height(height).background(c.chrome).drawBehind {
            drawLine(c.line, Offset.Zero, Offset(size.width, 0f), 1.dp.toPx())
        },
    ) {
        Row(
            Modifier.fillMaxWidth().height(FieldRow).padding(start = MousseTokens.space2, end = MousseTokens.space1),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (searching) IconButton(MousseIcons.back, "Close emoji search", { focusManager.clearFocus() }, iconSize = 20.dp)
            EmojiSearchField(
                query, { query = it },
                Modifier.weight(1f).padding(start = if (searching) 0.dp else MousseTokens.space1).onFocusChanged {
                    if (it.isFocused != focused) {
                        focused = it.isFocused
                        reportFocus(it.isFocused)
                    }
                },
                onDone = { focusManager.clearFocus() },
            )
            if (!searching) RepeatingIconButton(MousseIcons.backspace, "Backspace", onBackspace)
        }
        if (searching) {
            val results = remember(query, shown) {
                if (query.isBlank()) shown.firstOrNull()?.items.orEmpty() else search(query)
            }
            EmojiResults(results, onPick)
        } else {
            EmojiGrid(shown, onPick, Modifier.weight(1f))
        }
    }
}

@Composable
private fun EmojiSearchField(value: String, onValueChange: (String) -> Unit, modifier: Modifier, onDone: () -> Unit) {
    val c = Mousse.colors
    val label = "Search emoji"
    BasicTextField(
        value = value,
        onValueChange = onValueChange,
        singleLine = true,
        textStyle = Mousse.type.body.copy(color = c.text),
        cursorBrush = SolidColor(c.accent),
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
        keyboardActions = KeyboardActions(onDone = { onDone() }),
        modifier = modifier.semantics { contentDescription = label },
        decorationBox = { inner ->
            Row(
                Modifier.fillMaxWidth().heightIn(min = 40.dp).clip(MousseShapes.pill).background(c.pressed)
                    .padding(start = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(MousseIcons.search, c.textMuted, size = 17.dp)
                Spacer(Modifier.width(MousseTokens.space2))
                Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                    if (value.isEmpty()) Text(label, style = Mousse.type.body, color = c.placeholder, maxLines = 1)
                    inner()
                }
                if (value.isNotEmpty()) IconButton(MousseIcons.close, "Clear search", { onValueChange("") }, iconSize = 15.dp)
                else Spacer(Modifier.width(12.dp))
            }
        },
    )
}

/** An icon button that acts once on a tap and keeps acting while held, as a keyboard's backspace does. */
@Composable
private fun RepeatingIconButton(icon: MousseIcon, label: String, onClick: () -> Unit) {
    val c = Mousse.colors
    val act by rememberUpdatedState(onClick)
    var pressed by remember { mutableStateOf(false) }
    Box(
        Modifier.size(MousseTokens.touch)
            .semantics {
                contentDescription = label
                role = Role.Button
                onClick(label) { act(); true }
            }
            .pointerInput(Unit) {
                coroutineScope {
                    awaitEachGesture {
                        awaitFirstDown()
                        pressed = true
                        act()
                        val repeat = launch {
                            delay(400)
                            while (true) {
                                act()
                                delay(60)
                            }
                        }
                        waitForUpOrCancellation()
                        repeat.cancel()
                        pressed = false
                    }
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        Box(
            Modifier.size(MousseTokens.iconButton).clip(CircleShape).background(if (pressed) c.pressed else Color.Transparent),
            contentAlignment = Alignment.Center,
        ) { Icon(icon, c.textSecondary, size = 22.dp) }
    }
}

/** Emoji keep one size whatever the font scale, so a row of them always fits the cells. */
@Composable
private fun emojiStyle(size: Dp): TextStyle {
    val sp = with(LocalDensity.current) { size.toSp() }
    return TextStyle(fontSize = sp, lineHeight = sp * 1.2f, textAlign = TextAlign.Center)
}

@Composable
private fun EmojiCell(item: EmojiItem, style: TextStyle, onPick: (EmojiItem) -> Unit, modifier: Modifier = Modifier) {
    Box(
        modifier.size(Cell).clip(MousseShapes.control)
            .clickable(role = Role.Button, onClickLabel = "Insert") { onPick(item) }
            .semantics { contentDescription = item.name },
        contentAlignment = Alignment.Center,
    ) { Text(item.emoji, style = style, maxLines = 1) }
}

@Composable
private fun EmojiGrid(groups: List<EmojiGroup>, onPick: (EmojiItem) -> Unit, modifier: Modifier) {
    val c = Mousse.colors
    val grid = rememberLazyGridState()
    val scope = rememberCoroutineScope()
    // Where each group's heading sits in the grid: one heading, then its emoji.
    val starts = remember(groups) {
        var at = 0
        groups.map { group -> at.also { at += 1 + group.items.size } }
    }
    val current by remember(starts) {
        derivedStateOf { starts.indexOfLast { it <= grid.firstVisibleItemIndex }.coerceAtLeast(0) }
    }
    val style = emojiStyle(28.dp)
    Column(modifier.fillMaxWidth()) {
        Row(Modifier.fillMaxWidth().height(Cell).padding(horizontal = MousseTokens.space1)) {
            groups.forEachIndexed { index, group ->
                val selected = index == current
                Box(
                    Modifier.weight(1f).fillMaxWidth().height(Cell)
                        .clickable(role = Role.Tab, onClickLabel = group.title) {
                            scope.launch { grid.scrollToItem(starts[index]) }
                        }
                        .semantics { contentDescription = group.title; this.selected = selected },
                    contentAlignment = Alignment.Center,
                ) {
                    Box(
                        Modifier.size(width = 36.dp, height = 30.dp).clip(MousseShapes.pill)
                            .background(if (selected) c.accentTint else Color.Transparent),
                        contentAlignment = Alignment.Center,
                    ) { Icon(group.icon, if (selected) c.accentText else c.textSecondary, size = 19.dp) }
                }
            }
        }
        LazyVerticalGrid(
            GridCells.Adaptive(Cell),
            Modifier.fillMaxWidth().weight(1f),
            state = grid,
            contentPadding = PaddingValues(start = MousseTokens.space1, end = MousseTokens.space1, bottom = MousseTokens.space2),
        ) {
            for (group in groups) {
                item(key = "heading:${group.id}", span = { GridItemSpan(maxLineSpan) }, contentType = "heading") {
                    Text(
                        group.title, style = Mousse.type.caption, color = c.textSecondary,
                        modifier = Modifier.padding(start = 10.dp, top = 10.dp, bottom = 2.dp).semantics { heading() },
                    )
                }
                items(group.items, key = { "${group.id}:${it.emoji}" }, contentType = { "emoji" }) { item ->
                    Box(contentAlignment = Alignment.Center) { EmojiCell(item, style, onPick) }
                }
            }
        }
    }
}

@Composable
private fun EmojiResults(results: List<EmojiItem>, onPick: (EmojiItem) -> Unit) {
    val c = Mousse.colors
    if (results.isEmpty()) {
        Box(Modifier.fillMaxWidth().height(Cell).padding(horizontal = MousseTokens.space4), contentAlignment = Alignment.CenterStart) {
            Text("No emoji found", style = Mousse.type.callout, color = c.textSecondary)
        }
        return
    }
    val style = emojiStyle(28.dp)
    // A new answer starts at its best match.
    val row = remember(results) { LazyListState() }
    LazyRow(
        Modifier.fillMaxWidth().height(Cell),
        state = row,
        contentPadding = PaddingValues(horizontal = MousseTokens.space2),
    ) {
        items(results, key = { it.emoji }) { item -> EmojiCell(item, style, onPick) }
    }
}
