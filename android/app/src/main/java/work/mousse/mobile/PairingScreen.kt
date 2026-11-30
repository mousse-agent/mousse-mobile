package work.mousse.mobile

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.graphics.ClipOp
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import com.google.zxing.BarcodeFormat
import com.journeyapps.barcodescanner.BarcodeView
import com.journeyapps.barcodescanner.DefaultDecoderFactory
import uniffi.mousse_mobile_core.InvitationArrival
import uniffi.mousse_mobile_core.InvitationDetails
import uniffi.mousse_mobile_core.MobilePairing
import uniffi.mousse_mobile_core.PairingAttempt
import uniffi.mousse_mobile_core.PairingException
import uniffi.mousse_mobile_core.PairingStatus
import uniffi.mousse_mobile_core.PairingStep

internal class PairingScreenState(
    private val context: Context,
    private val engine: MobilePairing,
    private val deviceName: String,
) : AutoCloseable {
    class Preview(val input: String, val arrival: InvitationArrival, val details: InvitationDetails)

    val directAvailable = engine.directAvailable()
    var invitation by mutableStateOf<Preview?>(null)
        private set
    var attempt by mutableStateOf<PairingAttempt?>(null)
        private set
    var status by mutableStateOf<PairingStatus?>(null)
        private set
    var address by mutableStateOf<String?>(null)
        private set
    var error by mutableStateOf<String?>(null)
        private set
    private var tailnetRoute = false
    var cancelling by mutableStateOf(false)
        private set

    /** Something is under way or still on screen: an invitation, an attempt, or its outcome until it is closed. */
    val busy: Boolean get() = invitation != null || attempt != null || status != null
    private var discovery: PairingDiscovery? = null

    fun preview(input: String, arrival: InvitationArrival) {
        if (attempt != null) return
        invitation = null
        status = null
        pairingAction {
            invitation = Preview(input, arrival, engine.inspectInvitation(input, arrival))
        }
    }

    fun connect() {
        val preview = invitation ?: return
        pairingAction {
            val started = engine.startInvitation(preview.input, preview.arrival, deviceName)
            invitation = null
            tailnetRoute = preview.details.hasTailnetRoute
            start(started, null)
            discovery = PairingDiscovery(context, preview.details, started)
        }
    }

    fun connectDirect(address: String, code: String) {
        pairingAction {
            val started = engine.startDirect(address, code, deviceName)
            tailnetRoute = false
            start(started, address.trim())
        }
    }

    private fun start(started: PairingAttempt, destination: String?) {
        address = destination
        status = started.status()
        attempt = started
    }

    suspend fun observe(active: PairingAttempt) {
        var current = active.status()
        while (attempt === active) {
            status = current
            when (current.step) {
                is PairingStep.Paired, is PairingStep.Failed, PairingStep.Cancelled -> {
                    releaseAttempt()
                    return
                }
                else -> current = active.nextStatus(current.revision)
            }
        }
    }

    fun failure(step: PairingStep.Failed): String {
        if (address != null) return step.error.directMessage(step.attemptsLeft)
        val hint = if (tailnetRoute && step.error is PairingException.Unreachable) {
            " Turn Tailscale on on this phone, then try again."
        } else ""
        return step.error.screenMessage() + hint
    }

    fun submitCode(code: String) {
        pairingAction { attempt?.submitCode(code) }
    }

    fun back() {
        val active = attempt
        if (active != null) {
            cancelling = true
            error = null
            active.cancel()
        } else {
            invitation = null
            status = null
            error = null
        }
    }

    private inline fun pairingAction(action: () -> Unit) {
        error = null
        try {
            action()
        } catch (failure: PairingException) {
            error = failure.screenMessage()
        }
    }

    private fun releaseAttempt() {
        discovery?.close()
        discovery = null
        attempt?.close()
        attempt = null
        cancelling = false
    }

    override fun close() {
        attempt?.cancel()
        releaseAttempt()
        engine.close()
    }
}

private enum class Method(val label: String) { SCAN("Scan"), LINK("Link"), IP("Pair with IP") }

@Composable
internal fun PairingScreen(state: PairingScreenState, onDone: () -> Unit, closable: Boolean = true) {
    var method by remember { mutableStateOf(Method.SCAN) }
    var scanning by remember { mutableStateOf(false) }
    val attempt = state.attempt
    val current = state.status
    val step = current?.step
    val preview = state.invitation
    val c = Mousse.colors
    LaunchedEffect(attempt) { if (attempt != null) state.observe(attempt) }
    LaunchedEffect(step) { if (step == PairingStep.Cancelled) state.back() }
    BackHandler(attempt != null || preview != null || step != null) { state.back() }
    if (scanning) {
        BackHandler { scanning = false }
        QrScanner(close = { scanning = false }) { contents ->
            scanning = false
            state.preview(contents, InvitationArrival.IN_APP_SCAN)
        }
        return
    }
    val idle = attempt == null && preview == null && step == null

    Screen(Modifier.imePadding()) {
        Row(
            Modifier.fillMaxWidth().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top))
                .padding(horizontal = 4.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            // The first pairing has nothing behind it to go back to.
            if (idle && closable) IconButton(MousseIcons.close, "Done", onDone, tint = c.text) else Spacer(Modifier.size(MousseTokens.touch))
        }
        Column(
            Modifier.verticalScroll(rememberScrollState())
                .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Bottom))
                .padding(horizontal = 24.dp).padding(bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Text("Use another computer", style = Mousse.type.largeTitle, color = c.text, modifier = Modifier.semantics { heading() })
            when {
                attempt != null -> {
                    val where = state.address ?: "the other computer"
                    if (state.cancelling) {
                        Progress("Cancelling…")
                    } else when (step) {
                        is PairingStep.NeedsCode -> key(current.revision) { CodePrompt(step, state::submitCode) }
                        is PairingStep.WaitingForAllow -> PairingCard {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Spinner(18.dp, c.accent)
                                Spacer(Modifier.width(12.dp))
                                Text("Waiting for Allow on $where", style = Mousse.type.bodyStrong, color = c.text)
                            }
                            Text("This computer: ${step.shortId.chunked(4).joinToString(" ")}", style = Mousse.type.code, color = c.textSecondary,
                                modifier = Modifier.clip(MousseShapes.control).background(c.sunken).padding(horizontal = 12.dp, vertical = 8.dp))
                        }
                        PairingStep.CheckingCode -> Progress("Checking the code…")
                        PairingStep.Reconnecting -> Progress("Reconnecting to $where…")
                        PairingStep.Cancelling -> Progress("Cancelling…")
                        else -> Progress("Connecting to $where…")
                    }
                    MousseButton("Cancel", state::back, Modifier.fillMaxWidth(), kind = ButtonKind.Quiet, enabled = !state.cancelling)
                }
                step is PairingStep.Paired -> {
                    PairingCard {
                        IconTile(MousseIcons.check, c.success, size = 44.dp)
                        Text("Paired with ${step.name}", style = Mousse.type.headline, color = c.text)
                        step.sessionError?.let { Text(it.screenMessage(), style = Mousse.type.callout, color = c.textSecondary) }
                    }
                    MousseButton("Done", { state.back(); onDone() }, Modifier.fillMaxWidth(), kind = ButtonKind.Primary)
                }
                step is PairingStep.Failed -> {
                    PairingCard {
                        IconTile(MousseIcons.alert, c.danger, size = 44.dp)
                        Text(state.failure(step), style = Mousse.type.bodyStrong, color = c.text)
                    }
                    state.address?.let { DirectEntry(state::connectDirect, initialAddress = it) }
                    MousseButton("Back", state::back, Modifier.fillMaxWidth(), kind = ButtonKind.Quiet)
                }
                preview != null -> {
                    PairingCard {
                        IconTile(MousseIcons.computer, size = 44.dp)
                        Text("Connect to the other computer", style = Mousse.type.headline, color = c.text)
                        if (preview.details.needsCode) {
                            Text("Have the code shown on the other computer ready.", style = Mousse.type.callout, color = c.textSecondary)
                        }
                    }
                    MousseButton("Connect", state::connect, Modifier.fillMaxWidth(), kind = ButtonKind.Primary)
                    MousseButton("Back", state::back, Modifier.fillMaxWidth(), kind = ButtonKind.Quiet)
                }
                else -> {
                    Segmented(Method.entries.filter { it != Method.IP || state.directAvailable }, method) {
                        state.back()
                        method = it
                    }
                    when (method) {
                        Method.SCAN -> {
                            PairingCard {
                                IconTile(MousseIcons.scan, size = 44.dp)
                                Text("Scan the QR code shown on the other computer.", style = Mousse.type.callout, color = c.textSecondary)
                            }
                            MousseButton("Scan QR code", { scanning = true }, Modifier.fillMaxWidth(), kind = ButtonKind.Primary, icon = MousseIcons.scan)
                        }
                        Method.LINK -> LinkEntry { state.preview(it, InvitationArrival.LINK_OR_PASTE) }
                        Method.IP -> DirectEntry(state::connectDirect)
                    }
                }
            }
            state.error?.let { Text(it, style = Mousse.type.callout, color = c.danger) }
        }
    }
}

@Composable
private fun PairingCard(content: @Composable ColumnScope.() -> Unit) {
    Column(
        Modifier.fillMaxWidth().clip(MousseShapes.card).background(Mousse.colors.raised)
            .border(1.dp, Mousse.colors.line, MousseShapes.card).padding(20.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
        content = content,
    )
}

@Composable
private fun Progress(text: String) {
    Row(Modifier.fillMaxWidth().padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Spinner(18.dp, Mousse.colors.accent)
        Spacer(Modifier.width(12.dp))
        Text(text, style = Mousse.type.body, color = Mousse.colors.text)
    }
}

/** Desktop's segmented control: a soft track with the chosen option lifted. */
@Composable
private fun Segmented(options: List<Method>, selected: Method, choose: (Method) -> Unit) {
    val c = Mousse.colors
    Row(Modifier.fillMaxWidth().clip(MousseShapes.control).background(c.pressed).padding(3.dp)) {
        for (option in options) {
            val on = option == selected
            Box(
                Modifier.weight(1f).heightIn(min = 42.dp).clip(RoundedCornerShape(8.dp))
                    .background(if (on) c.raised else Color.Transparent)
                    .clickable(role = Role.Tab) { choose(option) }
                    .semantics { this.selected = on },
                contentAlignment = Alignment.Center,
            ) {
                Text(option.label, style = Mousse.type.subhead, color = if (on) c.text else c.textSecondary, maxLines = 1)
            }
        }
    }
}

@Composable
private fun LinkEntry(read: (String) -> Unit) {
    var link by remember { mutableStateOf("") }
    MousseTextField(
        link, { link = it }, label = "Paste the link", placeholder = "mousse://pair…",
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
    )
    MousseButton("Continue", {
        val input = link.trim()
        link = ""
        read(input)
    }, Modifier.fillMaxWidth(), kind = ButtonKind.Primary, enabled = link.isNotBlank())
}

@Composable
private fun DirectEntry(connect: (String, String) -> Unit, initialAddress: String = "") {
    var address by remember { mutableStateOf(initialAddress) }
    var code by remember { mutableStateOf("") }
    MousseTextField(address, { address = it }, label = "Address", keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri))
    val canonical = code.filter { it != '-' && !it.isWhitespace() }
    MousseTextField(
        code, { code = it.take(24) }, label = "Code", placeholder = "XXXX-XXXX-XXXX", style = Mousse.type.code,
        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Characters),
    )
    Text("On the other computer, choose Let a device in.", style = Mousse.type.footnote, color = Mousse.colors.textSecondary)
    MousseButton("Connect", {
        val submitted = canonical
        code = ""
        connect(address, submitted)
    }, Modifier.fillMaxWidth(), kind = ButtonKind.Primary, enabled = address.isNotBlank() && canonical.length == 12)
}

@Composable
private fun CodePrompt(step: PairingStep.NeedsCode, submit: (String) -> Unit) {
    var code by remember { mutableStateOf("") }
    val c = Mousse.colors
    Text("Type the code shown on the other computer.", style = Mousse.type.body, color = c.text)
    CodeField(code) { code = it }
    if (step.retry) {
        Text(
            "That code didn't work. If you typed it exactly, the link may have been swapped; get a new one another way.",
            style = Mousse.type.callout, color = c.danger,
        )
    }
    if (step.attemptsLeft > 0u) Text(triesLeft(step.attemptsLeft), style = Mousse.type.footnote, color = c.textSecondary)
    MousseButton("Confirm", {
        val submitted = code
        code = ""
        submit(submitted)
    }, Modifier.fillMaxWidth(), kind = ButtonKind.Primary, enabled = code.length == 6)
}

/** Six digit boxes over one hidden field, so paste and autofill still work. */
@Composable
private fun CodeField(code: String, change: (String) -> Unit) {
    val c = Mousse.colors
    BasicTextField(
        value = code,
        onValueChange = { change(it.filter { digit -> digit in '0'..'9' }.take(6)) },
        singleLine = true,
        cursorBrush = SolidColor(Color.Transparent),
        textStyle = Mousse.type.title.copy(color = Color.Transparent),
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword),
        modifier = Modifier.fillMaxWidth().semantics { contentDescription = "Code" },
        decorationBox = { inner ->
            Box {
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (index in 0 until 6) {
                        val active = index == code.length
                        Box(
                            Modifier.weight(1f).heightIn(min = 56.dp).clip(MousseShapes.control).background(c.raised)
                                .border(if (active) 1.5.dp else 1.dp, if (active) c.accent else c.lineStrong, MousseShapes.control),
                            contentAlignment = Alignment.Center,
                        ) {
                            Text(code.getOrNull(index)?.toString().orEmpty(), style = Mousse.type.title, color = c.text)
                        }
                    }
                }
                Box(Modifier.matchParentSize().alpha(0f)) { inner() }
            }
        },
    )
}

/** The in-app QR scanner: the camera behind a lit square frame, with the desktop wording under it. */
@Composable
private fun QrScanner(close: () -> Unit, found: (String) -> Unit) {
    val context = LocalContext.current
    var allowed by remember {
        mutableStateOf(ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED)
    }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { allowed = it }
    LaunchedEffect(Unit) { if (!allowed) ask.launch(Manifest.permission.CAMERA) }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    Box(Modifier.fillMaxSize().background(Color.Black)) {
        if (allowed) {
            var view by remember { mutableStateOf<BarcodeView?>(null) }
            AndroidView(
                factory = { ctx ->
                    BarcodeView(ctx).apply {
                        decoderFactory = DefaultDecoderFactory(listOf(BarcodeFormat.QR_CODE))
                        decodeSingle { result -> result.text?.let(found) }
                        view = this
                    }
                },
                modifier = Modifier.fillMaxSize(),
            )
            DisposableEffect(lifecycle, view) {
                val scanner = view
                val observer = LifecycleEventObserver { _, event ->
                    when (event) {
                        Lifecycle.Event.ON_RESUME -> scanner?.resume()
                        Lifecycle.Event.ON_PAUSE -> scanner?.pause()
                        else -> Unit
                    }
                }
                if (lifecycle.currentState.isAtLeast(Lifecycle.State.RESUMED)) scanner?.resume()
                lifecycle.addObserver(observer)
                onDispose {
                    lifecycle.removeObserver(observer)
                    scanner?.pause()
                }
            }
            Canvas(Modifier.fillMaxSize()) {
                val side = size.minDimension * 0.68f
                val left = (size.width - side) / 2
                val top = (size.height - side) / 2.4f
                val hole = Path().apply {
                    addRoundRect(RoundRect(left, top, left + side, top + side, CornerRadius(28.dp.toPx())))
                }
                clipPath(hole, ClipOp.Difference) { drawRect(Color.Black.fade(0.55f)) }
                val arm = side * 0.16f
                val stroke = Stroke(4.dp.toPx(), cap = StrokeCap.Round)
                val r = 28.dp.toPx()
                val corners = listOf(
                    Path().apply { moveTo(left, top + arm); lineTo(left, top + r); quadraticTo(left, top, left + r, top); lineTo(left + arm, top) },
                    Path().apply { moveTo(left + side - arm, top); lineTo(left + side - r, top); quadraticTo(left + side, top, left + side, top + r); lineTo(left + side, top + arm) },
                    Path().apply { moveTo(left + side, top + side - arm); lineTo(left + side, top + side - r); quadraticTo(left + side, top + side, left + side - r, top + side); lineTo(left + side - arm, top + side) },
                    Path().apply { moveTo(left + arm, top + side); lineTo(left + r, top + side); quadraticTo(left, top + side, left, top + side - r); lineTo(left, top + side - arm) },
                )
                corners.forEach { drawPath(it, Color(0xFFC1A6DB), style = stroke) }
            }
        } else {
            Column(Modifier.align(Alignment.Center).padding(32.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                IconTile(MousseIcons.scan, Color(0xFFC1A6DB), size = 52.dp)
                Spacer(Modifier.height(16.dp))
                Text("Mousse needs the camera to scan the code.", style = Mousse.type.body, color = Color.White, textAlign = TextAlign.Center)
                Spacer(Modifier.height(16.dp))
                MousseButton("Allow camera", { ask.launch(Manifest.permission.CAMERA) }, kind = ButtonKind.Primary)
            }
        }
        Row(Modifier.fillMaxWidth().windowInsetsPadding(WindowInsets.safeDrawing).padding(4.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(MousseIcons.close, "Close", close, tint = Color.White)
        }
        Text(
            "Scan the QR code shown on the other computer.",
            style = Mousse.type.callout, color = Color.White, textAlign = TextAlign.Center,
            modifier = Modifier.align(Alignment.BottomCenter).fillMaxWidth()
                .windowInsetsPadding(WindowInsets.safeDrawing).padding(horizontal = 32.dp, vertical = 40.dp),
        )
    }
}

private fun PairingException.screenMessage(): String = when (this) {
    is PairingException.InvalidInvitation -> "This link is invalid or has expired."
    is PairingException.ScanInApp -> "Scan the QR code in Mousse."
    is PairingException.OwnDevice -> "This is an invitation from this device."
    is PairingException.InvalidAddress -> "Enter the address shown on the other computer."
    is PairingException.InvalidCode -> "Enter the code shown on the other computer."
    is PairingException.InvalidName -> "This device’s name can’t be used for pairing."
    is PairingException.NoRoute -> "There’s no way to reach the other computer."
    is PairingException.Unreachable -> "Couldn’t reach the other computer."
    is PairingException.NotMousse -> "This address didn’t answer as Mousse."
    is PairingException.ForbiddenAddress -> "This address can’t be used to pair."
    is PairingException.NeedsUpdate -> "Update Mousse on both devices and try again."
    is PairingException.AttemptsExhausted -> "No tries left. Get a new code from the other computer."
    is PairingException.WrongCode -> "That code didn’t work."
    is PairingException.Declined -> "The other computer declined pairing."
    is PairingException.NotAuthorized -> "The other computer didn’t allow this device."
    is PairingException.Disconnected -> "The connection to the other computer was lost."
    is PairingException.Storage -> "Couldn’t save the paired computer."
    is PairingException.Busy -> "This device is already using that link to pair."
    is PairingException.AppProtocol -> "Paired, but couldn’t start a session with the other computer."
    is PairingException.WrongState -> "The other computer is no longer waiting for a code."
    is PairingException.CancelUnconfirmed -> "Couldn’t confirm cancellation with the other computer."
    is PairingException.Internal -> "Couldn’t complete pairing."
}

private fun triesLeft(count: UByte) = if (count == 1.toUByte()) "1 try left" else "$count tries left"

private fun PairingException.directMessage(attemptsLeft: UByte?): String {
    val left = attemptsLeft?.let { " ${triesLeft(it)}." }.orEmpty()
    return when (this) {
        is PairingException.Unreachable -> "Can’t reach that address."
        is PairingException.NotMousse -> "Can’t reach Mousse at that address."
        is PairingException.InvalidAddress, is PairingException.ForbiddenAddress ->
            "Mousse doesn’t connect to that address."
        is PairingException.OwnDevice -> "That address is this computer."
        is PairingException.InvalidCode -> "Type the 12-character code."
        is PairingException.InvalidInvitation ->
            "No open invitation at that address. Check the address and code, or ask for a new code."
        is PairingException.WrongCode -> "That code didn’t work.$left"
        is PairingException.Disconnected ->
            "The connection dropped before the code arrived. Connect again.$left"
        is PairingException.AttemptsExhausted -> "No tries left. Ask for a new code."
        is PairingException.NeedsUpdate -> "That computer needs a Mousse update."
        is PairingException.Busy -> "That computer is busy. Try again."
        is PairingException.Declined -> "That computer didn’t allow it."
        is PairingException.Storage -> "Couldn’t save the pairing. Try again."
        else -> screenMessage()
    }
}
