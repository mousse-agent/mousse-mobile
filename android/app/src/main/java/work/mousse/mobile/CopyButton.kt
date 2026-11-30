package work.mousse.mobile

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Copies text and shows a check for two seconds, as the desktop does. */
@Composable
internal fun CopyButton(label: String = "Copy", text: suspend () -> String?) {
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
    val shown = if (copied) "✓ Copied" else label
    TextButton(
        onClick = {
            scope.launch {
                val value = text() ?: return@launch
                val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                clipboard.setPrimaryClip(ClipData.newPlainText(label, value))
                copies += 1
            }
        },
        modifier = Modifier.semantics { contentDescription = if (copied) "Copied" else label },
    ) { Text(shown, style = MaterialTheme.typography.labelMedium) }
}
