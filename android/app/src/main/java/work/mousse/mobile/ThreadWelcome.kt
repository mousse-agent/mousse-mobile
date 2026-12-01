package work.mousse.mobile

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.IntState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.time.LocalTime
import uniffi.mousse_mobile_core.MobileConversation
import uniffi.mousse_mobile_core.welcomeLine

/**
 * A new thread before its first message, as desktop's: the animated Mousse mark (it fills as the draft grows), desktop's
 * welcome line for the time of day (one per thread), and the thread's model, effort and access right there, so it can be
 * set up before anything is sent. Once the thread has messages these live in the title bar's controls.
 */
@Composable
internal fun ThreadWelcome(
    thread: String,
    draft: IntState,
    settings: ThreadSettings?,
    state: MobileConversation,
    enabled: Boolean,
    modifier: Modifier = Modifier,
) {
    val c = Mousse.colors
    val line = remember(thread) { welcomeLine(LocalTime.now().hour.toUByte(), thread) }
    Column(
        modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = MousseTokens.space4, vertical = MousseTokens.space5),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        AnimatedMousseMark({ (draft.intValue / FULL_GLASS_CHARS.toFloat()).coerceAtMost(1f) }, size = 76.dp)
        Spacer(Modifier.height(20.dp))
        Text(
            line,
            style = Mousse.type.title.copy(fontSize = 24.sp, lineHeight = 30.sp),
            color = c.text,
            textAlign = TextAlign.Center,
            modifier = Modifier.semantics { heading() },
        )
        if (settings != null) {
            Spacer(Modifier.height(MousseTokens.space5))
            ThreadSettingsSections(
                settings, state, enabled,
                Modifier.widthIn(max = 460.dp).fillMaxWidth().litCard().padding(vertical = MousseTokens.space1),
                listHeight = 280.dp,
            )
        }
    }
}
