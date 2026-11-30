package work.mousse.mobile

import android.content.Context
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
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

private enum class Method { SCAN, LINK, IP }

@Composable
internal fun PairingScreen(state: PairingScreenState, scan: () -> Unit, onDone: () -> Unit) {
    var method by remember { mutableStateOf(Method.SCAN) }
    val attempt = state.attempt
    val current = state.status
    val step = current?.step
    val preview = state.invitation
    LaunchedEffect(attempt) { if (attempt != null) state.observe(attempt) }
    LaunchedEffect(step) { if (step == PairingStep.Cancelled) state.back() }
    BackHandler(attempt != null || preview != null || step != null) { state.back() }

    Column(
        modifier = Modifier.safeDrawingPadding().imePadding()
            .verticalScroll(rememberScrollState()).padding(24.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        if (attempt == null && preview == null && step == null) {
            TextButton(onClick = onDone) { Text("Done") }
        }
        Text("Use another computer", style = MaterialTheme.typography.headlineMedium)
        when {
            attempt != null -> {
                val where = state.address ?: "the other computer"
                if (state.cancelling) {
                    Text("Cancelling…")
                } else when (step) {
                    is PairingStep.NeedsCode -> key(current.revision) {
                        CodePrompt(step, state::submitCode)
                    }
                    is PairingStep.WaitingForAllow -> {
                        Text("Waiting for Allow on $where")
                        Text("This computer: ${step.shortId.chunked(4).joinToString(" ")}")
                    }
                    PairingStep.CheckingCode -> Text("Checking the code…")
                    PairingStep.Reconnecting -> Text("Reconnecting to $where…")
                    PairingStep.Cancelling -> Text("Cancelling…")
                    else -> Text("Connecting to $where…")
                }
                TextButton(onClick = state::back, enabled = !state.cancelling) { Text("Cancel") }
            }
            step is PairingStep.Paired -> {
                Text("Paired with ${step.name}")
                step.sessionError?.let { Text(it.screenMessage()) }
                Button(onClick = { state.back(); onDone() }) { Text("Done") }
            }
            step is PairingStep.Failed -> {
                Text(state.failure(step), color = MaterialTheme.colorScheme.error)
                state.address?.let { DirectEntry(state::connectDirect, initialAddress = it) }
                TextButton(onClick = state::back) { Text("Back") }
            }
            preview != null -> {
                Text("Connect to the other computer")
                if (preview.details.needsCode) Text("Have the code shown on the other computer ready.")
                Button(onClick = state::connect) { Text("Connect") }
                TextButton(onClick = state::back) { Text("Back") }
            }
            else -> {
                for ((option, label) in listOf(
                    Method.SCAN to "Scan",
                    Method.LINK to "Link",
                    Method.IP to "Pair with IP",
                )) {
                    if (option != Method.IP || state.directAvailable) {
                        TextButton(onClick = { state.back(); method = option }) { Text(label) }
                    }
                }
                when (method) {
                    Method.SCAN -> Button(onClick = scan) { Text("Scan QR code") }
                    Method.LINK -> LinkEntry { state.preview(it, InvitationArrival.LINK_OR_PASTE) }
                    Method.IP -> DirectEntry(state::connectDirect)
                }
            }
        }
        state.error?.let { Text(it, color = MaterialTheme.colorScheme.error) }
    }
}

@Composable
private fun LinkEntry(read: (String) -> Unit) {
    var link by remember { mutableStateOf("") }
    OutlinedTextField(
        value = link, onValueChange = { link = it }, label = { Text("Paste the link") },
        singleLine = true, modifier = Modifier.fillMaxWidth(),
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
    )
    Button(enabled = link.isNotBlank(), onClick = {
        val input = link.trim()
        link = ""
        read(input)
    }) { Text("Continue") }
}

@Composable
private fun DirectEntry(connect: (String, String) -> Unit, initialAddress: String = "") {
    var address by remember { mutableStateOf(initialAddress) }
    var code by remember { mutableStateOf("") }
    OutlinedTextField(
        value = address, onValueChange = { address = it }, label = { Text("Address") },
        singleLine = true, modifier = Modifier.fillMaxWidth(),
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
    )
    val canonical = code.filter { it != '-' && !it.isWhitespace() }
    OutlinedTextField(
        value = code, onValueChange = { code = it.take(24) }, label = { Text("Code") },
        placeholder = { Text("XXXX-XXXX-XXXX") },
        singleLine = true, modifier = Modifier.fillMaxWidth(),
        keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Characters),
    )
    Text("On the other computer, choose Let a device in.")
    Button(enabled = address.isNotBlank() && canonical.length == 12, onClick = {
        val submitted = canonical
        code = ""
        connect(address, submitted)
    }) { Text("Connect") }
}

@Composable
private fun CodePrompt(step: PairingStep.NeedsCode, submit: (String) -> Unit) {
    var code by remember { mutableStateOf("") }
    Text("Type the code shown on the other computer.")
    CodeField(code) { code = it }
    if (step.retry) {
        Text(
            "That code didn't work. If you typed it exactly, the link may have been swapped; get a new one another way.",
            color = MaterialTheme.colorScheme.error,
        )
    }
    if (step.attemptsLeft > 0u) Text(triesLeft(step.attemptsLeft))
    Button(enabled = code.length == 6, onClick = {
        val submitted = code
        code = ""
        submit(submitted)
    }) { Text("Confirm") }
}

@Composable
private fun CodeField(code: String, change: (String) -> Unit) {
    OutlinedTextField(
        value = code, onValueChange = { change(it.filter { digit -> digit in '0'..'9' }.take(6)) },
        label = { Text("Code") }, singleLine = true,
        modifier = Modifier.fillMaxWidth(),
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword),
    )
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
