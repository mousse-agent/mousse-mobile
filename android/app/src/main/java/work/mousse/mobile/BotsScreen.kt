package work.mousse.mobile

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.Image
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.mousse_mobile_core.MobileComposer
import uniffi.mousse_mobile_core.MobileBotRow
import uniffi.mousse_mobile_core.MobileBotView
import uniffi.mousse_mobile_core.MobileBots
import uniffi.mousse_mobile_core.MobileSessions

@Composable
internal fun BotsScreen(
    sessions: MobileSessions,
    computer: String,
    botId: String?,
    botName: String,
    open: (MobileBotRow) -> Unit,
) {
    var state by remember(computer, botId) { mutableStateOf<MobileBotView?>(null) }
    var reader by remember(computer, botId) { mutableStateOf<MobileBots?>(null) }
    var fault by remember(computer, botId) { mutableStateOf(false) }
    LaunchedEffect(sessions, computer, botId) {
        try {
            val watcher = MobileBots(sessions, computer, botId)
            reader = watcher
            try {
                var next = watcher.current()
                while (true) {
                    state = next
                    next = watcher.next(next.revision)
                }
            } finally {
                reader = null
                watcher.stop()
                watcher.destroy()
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            fault = true
        }
    }
    val view = state
    val failure = view?.failure
    val profile = view?.bots?.firstOrNull { it.id == botId }
    val chatFace = profile?.let { loadBotFace(computer, it, reader) }
    val composer = remember(sessions, computer, botId) {
        botId?.let { MobileComposer.forBot(sessions, computer, it) }
    }
    val confirmed = remember(view?.messages) { view?.messages.orEmpty().flatMap { it.sendKeys } }
    val outgoing = rememberOutgoing(composer, confirmed)
    val transcript = rememberLazyListState()
    LaunchedEffect(botId, view?.messages?.lastOrNull()?.id, view?.reply != null, outgoing.lastOrNull()?.id) {
        if (botId != null && view?.loaded == true) transcript.scrollToItem(0)
    }
    Column(Modifier.fillMaxWidth()) {
        if (profile != null) BotIdentity(profile, chatFace)
        LazyColumn(Modifier.weight(1f), state = transcript, reverseLayout = botId != null && view?.loaded == true) {
            if (botId != null) {
                items(outgoing.asReversed(), key = { it.id }) { OutgoingMessage(it) }
            }
            when {
                fault -> item { BotText("Couldn’t load bots.") }
                failure != null -> item { BotText(view.reason ?: failure.label) }
                view?.loaded != true -> item { BotText(if (botId == null) "Loading bots…" else "Loading chat…") }
                botId != null -> {
                    view.activity?.let { status -> item { BotActivity(status) } }
                    view.reply?.let { item { BotText(it) } }
                    items(view.messages.asReversed(), key = { it.id }) { message ->
                        LaunchedEffect(message.id) {
                            if (message.sendKeys.isNotEmpty()) sendTrace("host row composed")
                        }
                        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                if (!message.owner && profile != null) BotFace(profile, chatFace)
                                Text(if (message.owner) "You" else profile?.name ?: botName,
                                    Modifier.padding(start = if (message.owner) 0.dp else MousseSpacing.small),
                                    style = MaterialTheme.typography.labelMedium)
                            }
                            if (message.text.isNotEmpty()) Text(message.text,
                                Modifier.background(
                                    if (message.owner) MaterialTheme.colorScheme.primaryContainer else MaterialTheme.colorScheme.surface,
                                    MousseSpacing.bubble,
                                ).padding(MousseSpacing.small))
                            if (message.text.isNotEmpty()) CopyButton { message.text }
                            message.card?.let { card ->
                                reader?.let { answers -> BotCard(card) { choice -> answers.answer(card.id, choice) } }
                            }
                            message.placeholder?.let {
                                Text(it, Modifier.background(MaterialTheme.colorScheme.surfaceContainer, MousseSpacing.card)
                                    .padding(MousseSpacing.small), color = MaterialTheme.colorScheme.onSurfaceVariant)
                            }
                        }
                    }
                }
                view.bots.isEmpty() -> item { BotText(view.reason ?: "No bots") }
                else -> items(view.bots, key = { it.id }) { bot ->
                    BotIdentity(bot, loadBotFace(computer, bot, reader), Modifier.clickable { open(bot) })
                }
            }
        }
        if (composer != null) {
            if (view?.loaded == true && !view.canSend) BotText("Update needed")
            ThreadComposer(composer, working = false, enabled = view?.canSend == true && !fault,
                photoLimit = if (view?.canAttach == true) 10 else 0)
        }
    }

}

@Composable
private fun BotIdentity(bot: MobileBotRow, picture: Bitmap?, modifier: Modifier = Modifier) {
    Row(modifier.fillMaxWidth().padding(horizontal = MousseSpacing.inset, vertical = MousseSpacing.small),
        verticalAlignment = Alignment.CenterVertically) {
        BotFace(bot, picture)
        Column(Modifier.padding(start = MousseSpacing.inset)) {
            Text(bot.name, style = MaterialTheme.typography.titleMedium)
            bot.description?.let { Text(it, maxLines = 2, style = MaterialTheme.typography.bodySmall) }
            bot.status?.let { Text(it, color = MaterialTheme.colorScheme.onSurfaceVariant,
                style = MaterialTheme.typography.labelMedium) }
        }
    }
}

@Composable
private fun BotActivity(status: String) {
    val motion = rememberInfiniteTransition(label = "Bot activity")
    val opacity by motion.animateFloat(
        initialValue = 0.4f, targetValue = 1f,
        animationSpec = infiniteRepeatable(tween(650), RepeatMode.Reverse),
        label = "Typing dots",
    )
    Row(Modifier.padding(horizontal = MousseSpacing.inset, vertical = MousseSpacing.small),
        verticalAlignment = Alignment.CenterVertically) {
        Text("•••", Modifier.padding(end = MousseSpacing.small),
            color = MaterialTheme.colorScheme.primary.copy(alpha = opacity))
        Text(status, style = MaterialTheme.typography.labelMedium)
    }
}

@Composable
private fun BotText(value: String) {
    Text(value, Modifier.padding(horizontal = 16.dp, vertical = 12.dp))
}

@Composable
private fun loadBotFace(owner: String, row: MobileBotRow, watcher: MobileBots?): Bitmap? {
    val key = listOf("botFace", owner, row.id, row.appearance)
    var bitmap by remember(key) { mutableStateOf<Bitmap?>(pictureCache.get(key)) }
    LaunchedEffect(key, watcher) {
        if (bitmap != null) return@LaunchedEffect
        val bytes = watcher?.face(row.id) ?: return@LaunchedEffect
        val decoded = withContext(Dispatchers.Default) { thumbnail(bytes) } ?: return@LaunchedEffect
        cachePicture(key, decoded)
        bitmap = decoded
    }
    return bitmap
}

@Composable
private fun BotFace(row: MobileBotRow, picture: Bitmap?) {
    if (picture != null) {
        Image(picture.asImageBitmap(), contentDescription = null, modifier = Modifier.size(28.dp))
    } else {
        val assets = LocalContext.current.assets
        val layers = remember(assets, row.faceLayers) {
            row.faceLayers.mapNotNull { layer ->
                botLayers.get(layer) ?: runCatching {
                    assets.open("bot-faces/$layer").use { BitmapFactory.decodeStream(it) }
                }.getOrNull()?.also { botLayers.put(layer, it) }
            }
        }
        if (layers.size == row.faceLayers.size && layers.isNotEmpty()) {
            Box(Modifier.size(28.dp)) {
                layers.forEach { Image(it.asImageBitmap(), contentDescription = null, modifier = Modifier.matchParentSize()) }
            }
        } else {
            DefaultBotFace(row.colour)
        }
    }
}

private val botLayers = object : LruCache<String, Bitmap>(8 * 1024 * 1024) {
    override fun sizeOf(key: String, value: Bitmap): Int = value.allocationByteCount
}

@Composable
private fun DefaultBotFace(colour: UInt) {
    val tint = Color(0xff000000.toInt() or colour.toInt())
    Canvas(Modifier.size(28.dp)) {
        val unit = size.width / 28f
        drawCircle(tint, 4 * unit, Offset(5 * unit, 7 * unit))
        drawCircle(tint, 4 * unit, Offset(23 * unit, 7 * unit))
        drawOval(tint, Offset(2.5f * unit, 6 * unit), Size(23 * unit, 18 * unit))
        drawOval(Color.Black, Offset(9 * unit, 12 * unit), Size(2.5f * unit, 4 * unit))
        drawOval(Color.Black, Offset(16.5f * unit, 12 * unit), Size(2.5f * unit, 4 * unit))
    }
}
