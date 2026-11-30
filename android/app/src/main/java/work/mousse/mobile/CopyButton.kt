package work.mousse.mobile

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * Copies text and shows Copied with a check for two seconds, as the desktop does. At rest it is desktop's quiet copy
 * icon in a 48dp target.
 */
@Composable
internal fun CopyButton(label: String = "Copy", modifier: Modifier = Modifier, text: suspend () -> String?) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    // Each copy restarts the two seconds.
    var copies by remember { mutableIntStateOf(0) }
    var copied by remember { mutableStateOf(false) }
    LaunchedEffect(copies) {
        if (copies == 0) return@LaunchedEffect
        copied = true
        delay(2000)
        copied = false
    }
    val c = Mousse.colors
    Row(
        // 36dp tall in the layout so it sits close under a message; Compose still takes touches across 48dp.
        modifier.heightIn(min = 36.dp).widthIn(min = MousseTokens.touch)
            .clip(CircleShape)
            .clickable(
                role = Role.Button,
                interactionSource = remember { MutableInteractionSource() },
                indication = ripple(bounded = true),
            ) {
                scope.launch {
                    val value = text() ?: return@launch
                    val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                    clipboard.setPrimaryClip(ClipData.newPlainText(label, value))
                    copies += 1
                }
            }
            .semantics { contentDescription = if (copied) "Copied" else label }
            .padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(if (copied) MousseIcons.check else MousseIcons.copy, if (copied) c.success else c.textMuted, size = 17.dp)
        if (copied) {
            Spacer(Modifier.width(5.dp))
            Text("Copied", style = Mousse.type.caption, color = c.success, maxLines = 1)
        }
    }
}
