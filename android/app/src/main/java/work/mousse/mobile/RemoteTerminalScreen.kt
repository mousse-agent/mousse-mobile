package work.mousse.mobile

import android.content.Context
import android.graphics.Typeface
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.inputmethod.InputMethodManager
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import com.termux.terminal.TerminalEmulator
import com.termux.terminal.TerminalSession
import com.termux.terminal.TerminalSessionClient
import com.termux.view.TerminalView
import com.termux.view.TerminalViewClient
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.launch
import uniffi.mousse_mobile_core.MobileTerminal
import uniffi.mousse_mobile_core.MobileWorkspace
import uniffi.mousse_mobile_core.TerminalEvent
import uniffi.mousse_mobile_core.TerminalRow

@Composable
internal fun WorkspaceTerminalsScreen(workspace: MobileWorkspace, back: () -> Unit) {
    var terminal by rememberSaveable { mutableStateOf<String?>(null) }
    var rows by remember { mutableStateOf<List<TerminalRow>?>(null) }
    var error by remember { mutableStateOf<String?>(null) }
    var creating by remember { mutableStateOf(false) }
    var refresh by remember { mutableStateOf(0) }
    val scope = rememberCoroutineScope()

    val selected = terminal
    if (selected != null) {
        RemoteTerminalScreen(workspace, selected) { terminal = null; refresh++ }
        return
    }

    BackHandler(onBack = back)
    LaunchedEffect(workspace, refresh) {
        error = null
        try {
            rows = workspace.terminals()
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (failure: Exception) {
            error = workspaceMessage(failure, "Couldn’t list terminals.")
        }
    }

    Column {
        WorkspaceHeader("Terminals", back)
        if (error != null) {
            Text(error.orEmpty(), Modifier.padding(16.dp))
            TextButton(onClick = { refresh++ }) { Text("Try again") }
        } else if (rows == null) {
            Text("Loading terminals…", Modifier.padding(16.dp))
        } else {
            LazyColumn {
                items(rows.orEmpty(), key = { it.id }) { row ->
                    TextButton(onClick = { terminal = row.id }, enabled = !creating) { Text(row.label) }
                }
                item {
                    TextButton(enabled = !creating, onClick = {
                        creating = true
                        scope.launch {
                            try {
                                terminal = workspace.createTerminal()
                            } catch (cancelled: CancellationException) {
                                throw cancelled
                            } catch (failure: Exception) {
                                error = workspaceMessage(failure, "Couldn’t open a terminal.")
                            } finally {
                                creating = false
                            }
                        }
                    }) { Text(if (creating) "Opening terminal…" else "New terminal") }
                }
            }
        }
    }
}

@Composable
private fun RemoteTerminalScreen(workspace: MobileWorkspace, id: String, back: () -> Unit) {
    val controller = remember(id) { TerminalController() }
    val scope = rememberCoroutineScope()
    var confirm by remember { mutableStateOf(false) }
    var ending by remember { mutableStateOf(false) }

    BackHandler(onBack = back)
    LaunchedEffect(workspace, id) { controller.read(workspace, id) }
    Column {
        WorkspaceHeader("Terminal", back) {
            TextButton(enabled = controller.ready && !ending, onClick = { confirm = true }) { Text("End") }
        }
        controller.message?.let { Text(it, Modifier.padding(8.dp)) }
        AndroidView(controller::makeView, Modifier.weight(1f).fillMaxWidth())
        Row(Modifier.horizontalScroll(rememberScrollState())) {
            TextButton(onClick = { controller.control = !controller.control }, enabled = controller.ready) {
                Text(if (controller.control) "Ctrl on" else "Ctrl")
            }
            for ((label, key) in terminalKeys) {
                TextButton(onClick = { controller.key(key) }, enabled = controller.ready) { Text(label) }
            }
        }
    }
    if (confirm) {
        AlertDialog(
            onDismissRequest = { confirm = false },
            title = { Text("End this terminal?") },
            confirmButton = {
                TextButton(onClick = {
                    confirm = false
                    ending = true
                    scope.launch {
                        try {
                            workspace.killTerminal(id)
                            back()
                        } catch (cancelled: CancellationException) {
                            throw cancelled
                        } catch (failure: Exception) {
                            controller.message = workspaceMessage(failure, "Couldn’t end this terminal.")
                        } finally {
                            ending = false
                        }
                    }
                }) { Text("End terminal") }
            },
            dismissButton = { TextButton(onClick = { confirm = false }) { Text("Cancel") } },
        )
    }
}

private val terminalKeys = listOf(
    "Esc" to KeyEvent.KEYCODE_ESCAPE,
    "Tab" to KeyEvent.KEYCODE_TAB,
    "←" to KeyEvent.KEYCODE_DPAD_LEFT,
    "↓" to KeyEvent.KEYCODE_DPAD_DOWN,
    "↑" to KeyEvent.KEYCODE_DPAD_UP,
    "→" to KeyEvent.KEYCODE_DPAD_RIGHT,
)

private class TerminalController : TerminalViewClient, TerminalSessionClient {
    var message by mutableStateOf<String?>("Connecting…")
    var ready by mutableStateOf(false)
        private set
    var control by mutableStateOf(false)
    private var session: MobileTerminal? = null
    private var generation = 0uL
    private var view: TerminalView? = null
    private var remote: RemoteSession? = null
    private val laidOut = CompletableDeferred<Unit>()

    fun makeView(context: Context): TerminalView {
        val emulator = RemoteSession(this)
        remote = emulator
        return TerminalView(context, null).also {
            it.setTerminalViewClient(this)
            it.setIsTerminalViewKeyLoggingEnabled(false)
            it.setTypeface(Typeface.MONOSPACE)
            it.setTextSize((14 * context.resources.displayMetrics.scaledDensity).toInt())
            it.isFocusableInTouchMode = true
            it.contentDescription = "Terminal output"
            it.attachSession(emulator)
            view = it
        }
    }

    suspend fun read(workspace: MobileWorkspace, id: String) {
        try {
            laidOut.await()
            val attached = workspace.attach(id)
            session = attached
            try {
                while (true) {
                    when (val event = attached.next() ?: break) {
                        is TerminalEvent.Output -> {
                            if (event.reset) {
                                generation = 0uL
                                ready = false
                                control = false
                            }
                            remote?.output(event.bytes, event.reset)
                            view?.onScreenUpdated()
                        }
                        is TerminalEvent.Ready -> {
                            generation = event.generation
                            ready = true
                            message = null
                            remote?.getEmulator()?.let { size(it.mColumns, it.mRows) }
                        }
                        is TerminalEvent.Paused -> {
                            generation = 0uL
                            ready = false
                            message = event.message
                        }
                        TerminalEvent.Exited -> {
                            message = "Terminal ended."
                            break
                        }
                    }
                }
            } finally {
                generation = 0uL
                ready = false
                session = null
                attached.stop()
                attached.destroy()
            }
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            message = "Couldn’t attach to this terminal."
        }
    }

    fun input(data: ByteArray) {
        if (generation == 0uL) return
        if (session?.write(generation, data) != true) message = "This input couldn’t be sent."
    }

    fun size(columns: Int, rows: Int) {
        laidOut.complete(Unit)
        session?.resize(generation, columns.toUInt(), rows.toUInt())
    }

    fun key(keyCode: Int) {
        view?.handleKeyCode(keyCode, 0)
        onSingleTapUp(null)
    }

    override fun onSingleTapUp(e: MotionEvent?) {
        val terminalView = view ?: return
        terminalView.requestFocus()
        terminalView.context.getSystemService(InputMethodManager::class.java)
            .showSoftInput(terminalView, InputMethodManager.SHOW_IMPLICIT)
    }

    override fun readControlKey() = control
    override fun readAltKey() = false
    override fun readShiftKey() = false
    override fun readFnKey() = false
    override fun onCodePoint(codePoint: Int, ctrlDown: Boolean, session: TerminalSession?): Boolean {
        if (control) control = false
        return false
    }
    override fun onScale(scale: Float) = 1f
    override fun shouldBackButtonBeMappedToEscape() = false
    override fun shouldEnforceCharBasedInput() = true
    override fun shouldUseCtrlSpaceWorkaround() = false
    override fun isTerminalViewSelected() = true
    override fun copyModeChanged(copyMode: Boolean) = Unit
    override fun onKeyDown(keyCode: Int, e: KeyEvent?, session: TerminalSession?) = false
    override fun onKeyUp(keyCode: Int, e: KeyEvent?) = false
    override fun onLongPress(event: MotionEvent?) = false
    override fun onEmulatorSet() = Unit
    override fun onTextChanged(changedSession: TerminalSession?) = Unit
    override fun onTitleChanged(changedSession: TerminalSession?) = Unit
    override fun onSessionFinished(finishedSession: TerminalSession?) = Unit
    override fun onCopyTextToClipboard(session: TerminalSession?, text: String?) = Unit
    override fun onPasteTextFromClipboard(session: TerminalSession?) = Unit
    override fun onBell(session: TerminalSession?) = Unit
    override fun onColorsChanged(session: TerminalSession?) { view?.invalidate() }
    override fun onTerminalCursorStateChange(state: Boolean) = Unit
    override fun getTerminalCursorStyle(): Int? = null
    override fun logError(tag: String?, message: String?) = Unit
    override fun logWarn(tag: String?, message: String?) = Unit
    override fun logInfo(tag: String?, message: String?) = Unit
    override fun logDebug(tag: String?, message: String?) = Unit
    override fun logVerbose(tag: String?, message: String?) = Unit
    override fun logStackTraceWithMessage(tag: String?, message: String?, e: Exception?) = Unit
    override fun logStackTrace(tag: String?, e: Exception?) = Unit
}

private class RemoteSession(private val controller: TerminalController) :
    TerminalSession("", "", emptyArray(), emptyArray(), 2000, controller) {
    private var screen: TerminalEmulator? = null

    override fun getEmulator(): TerminalEmulator? = screen

    override fun updateSize(columns: Int, rows: Int, cellWidth: Int, cellHeight: Int) {
        val emulator = screen
        if (emulator == null) {
            screen = TerminalEmulator(this, columns, rows, cellWidth, cellHeight, 2000, controller)
        } else {
            emulator.resize(columns, rows, cellWidth, cellHeight)
        }
        controller.size(columns, rows)
    }

    override fun write(data: ByteArray, offset: Int, count: Int) {
        controller.input(data.copyOfRange(offset, offset + count))
    }

    fun output(bytes: ByteArray, reset: Boolean) {
        val emulator = screen ?: return
        if (reset) emulator.reset()
        emulator.append(bytes, bytes.size)
    }
}
