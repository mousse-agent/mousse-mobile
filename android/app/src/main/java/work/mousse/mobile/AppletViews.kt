package work.mousse.mobile

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Color as AndroidColor
import android.view.ViewGroup
import android.webkit.GeolocationPermissions
import android.webkit.JavascriptInterface
import android.webkit.PermissionRequest
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.annotation.RequiresApi
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import java.io.ByteArrayInputStream
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.mousse_mobile_core.MobileAppletAppearance
import uniffi.mousse_mobile_core.MobileAppletColors
import uniffi.mousse_mobile_core.MobileAppletEvent
import uniffi.mousse_mobile_core.MobileAppletPage
import uniffi.mousse_mobile_core.MobileAppletRef
import uniffi.mousse_mobile_core.MobileApplets
import uniffi.mousse_mobile_core.mobileAppletAppearanceScript
import uniffi.mousse_mobile_core.mobileAppletEvent

/** The tallest an applet shows in a message; a taller one scrolls inside, or opens full screen. */
private val INLINE_MAX = 480.dp
/** Its height before its page first says how tall it is. */
private val FIRST_HEIGHT = 96.dp

/** The phone's look, as an applet gets it: light or dark, Reduce Motion, text size and colours. */
@Composable
internal fun appletAppearance(): MobileAppletAppearance {
    val c = Mousse.colors
    val scale = LocalDensity.current.fontScale
    fun argb(color: Color) = color.toArgb().toUInt()
    return MobileAppletAppearance(
        dark = c.dark,
        reducedMotion = Mousse.reduceMotion,
        fontSize = Mousse.type.callout.fontSize.value * scale,
        colors = MobileAppletColors(
            canvas = argb(c.canvas), raised = argb(c.raised), elevated = argb(c.elevated), sunken = argb(c.sunken),
            text = argb(c.text), textSecondary = argb(c.textSecondary), textMuted = argb(c.textMuted),
            line = argb(c.line), lineStrong = argb(c.lineStrong), accent = argb(c.accent), accentPale = argb(c.accentPale),
            accentDeep = argb(c.accentDeep), onAccent = argb(c.onAccent), success = argb(c.success),
            warning = argb(c.warning), danger = argb(c.danger), running = argb(c.running),
        ),
    )
}

/** A message's applets, each in its own locked-down page. */
@Composable
internal fun MessageApplets(applets: List<MobileAppletRef>, host: MobileApplets?, message: String, modifier: Modifier = Modifier) {
    if (applets.isEmpty()) return
    Column(modifier, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (applet in applets) key(applet.appletId, applet.revisionId) { AppletCard(applet, host, message) }
    }
}

/** What a running page said, for the card around it. */
@Stable
private class AppletReports {
    var height by mutableStateOf<Int?>(null)
    var problem by mutableStateOf<String?>(null)
    var offered by mutableStateOf<String?>(null)
    var state by mutableStateOf<String?>(null)
    var stateCount by mutableStateOf(0)

    fun take(event: MobileAppletEvent) {
        when (event) {
            is MobileAppletEvent.Resize -> height = event.height.toInt()
            is MobileAppletEvent.Error -> problem = event.message
            is MobileAppletEvent.Input -> offered = event.text
            is MobileAppletEvent.State -> {
                state = event.json
                stateCount++
            }
            else -> Unit
        }
    }
}

@Composable
private fun AppletCard(applet: MobileAppletRef, host: MobileApplets?, message: String) {
    val c = Mousse.colors
    val appearance = appletAppearance()
    val latest by rememberUpdatedState(appearance)
    var page by remember { mutableStateOf<MobileAppletPage?>(null) }
    LaunchedEffect(host) {
        page = host?.open(message, applet, latest) ?: MobileAppletPage(null, null, false)
    }
    ShowCardPanel(null, description = null) {
        val shown = page
        when {
            shown == null -> {
                AppletTitle(applet.title, null)
                Box(Modifier.fillMaxWidth().height(FIRST_HEIGHT), contentAlignment = Alignment.Center) { Spinner() }
            }
            shown.html == null -> {
                AppletTitle(applet.title, null)
                Text("Open it on your computer", style = Mousse.type.callout, color = c.text)
                Text(shown.reason ?: "This phone can’t show it.", style = Mousse.type.footnote, color = c.textSecondary)
            }
            else -> AppletPage(applet, host, message, shown.html!!, shown.fromCopy, appearance)
        }
    }
}

@Composable
private fun AppletTitle(title: String, onFull: (() -> Unit)?) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(
            title.ifBlank { "Applet" }, style = Mousse.type.subhead.copy(fontWeight = FontWeight.SemiBold),
            color = Mousse.colors.text, modifier = Modifier.weight(1f),
        )
        onFull?.let { MousseButton("Full screen", it, kind = ButtonKind.Quiet) }
    }
}

@Composable
private fun AppletPage(
    applet: MobileAppletRef,
    host: MobileApplets?,
    message: String,
    html: String,
    fromCopy: Boolean,
    appearance: MobileAppletAppearance,
) {
    val c = Mousse.colors
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val reports = remember(html) { AppletReports() }
    val web = remember(html) { appletWebView(context, html, reports::take) }
    DisposableEffect(web) { onDispose { web.destroy() } }
    // A theme change reaches the running page, so what the person did in it stays.
    LaunchedEffect(web, appearance) { web.evaluateJavascript(mobileAppletAppearanceScript(appearance), null) }
    var full by remember { mutableStateOf(false) }
    var saveNote by remember { mutableStateOf<String?>(null) }
    // Saves wait for the page to settle, then go out once; a copy shown while the computer is away isn't saved.
    LaunchedEffect(reports.stateCount) {
        val state = reports.state ?: return@LaunchedEffect
        if (fromCopy || host == null) return@LaunchedEffect
        delay(800)
        scope.launch { saveNote = host.saveState(message, applet, state) }
    }
    val height = (reports.height?.dp ?: FIRST_HEIGHT).coerceAtMost(INLINE_MAX)
    AppletTitle(applet.title) { full = true }
    if (full) {
        Box(Modifier.fillMaxWidth().height(height))
        Dialog(onDismissRequest = { full = false }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
            Column(Modifier.fillMaxSize().background(c.canvas).systemBarsPadding()) {
                Row(Modifier.padding(start = MousseTokens.space4), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        applet.title.ifBlank { "Applet" }, style = Mousse.type.headline, color = c.text,
                        modifier = Modifier.weight(1f),
                    )
                    IconButton(MousseIcons.close, "Close", { full = false })
                }
                AndroidView(
                    factory = {
                        web.apply {
                            (parent as? ViewGroup)?.removeView(this)
                            layoutParams = ViewGroup.LayoutParams(
                                ViewGroup.LayoutParams.MATCH_PARENT,
                                ViewGroup.LayoutParams.MATCH_PARENT,
                            )
                        }
                    },
                    update = { it.requestLayout() },
                    modifier = Modifier.fillMaxSize().padding(horizontal = MousseTokens.space4),
                )
            }
        }
    } else {
        AndroidView(
            factory = {
                web.apply {
                    (parent as? ViewGroup)?.removeView(this)
                    layoutParams = ViewGroup.LayoutParams(
                        ViewGroup.LayoutParams.MATCH_PARENT,
                        ViewGroup.LayoutParams.MATCH_PARENT,
                    )
                }
            },
            update = { it.requestLayout() },
            modifier = Modifier.fillMaxWidth().height(height).semantics { contentDescription = applet.title },
        )
    }
    if (fromCopy) Text("Shown from this phone’s copy. Changes aren’t saved until your computer is back.", style = Mousse.type.footnote, color = c.textSecondary)
    reports.offered?.let { words ->
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("It suggests: “$words”", style = Mousse.type.footnote, color = c.textSecondary, modifier = Modifier.weight(1f))
            CopyButton { words }
        }
    }
    reports.problem?.let { Text("It hit a problem: $it", style = Mousse.type.footnote, color = c.textSecondary) }
    saveNote?.let { Text(it, style = Mousse.type.footnote, color = c.danger) }
}

/**
 * A web view for one applet page: its script runs, nothing else does. No network, files, storage, windows, location,
 * camera or navigation; the only way out is the page's reports through `MousseAppletHost`, each checked by the core.
 */
@SuppressLint("SetJavaScriptEnabled", "JavascriptInterface")
private fun appletWebView(context: Context, html: String, report: (MobileAppletEvent) -> Unit): WebView {
    val web = WebView(context).apply {
        layoutParams = ViewGroup.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT,
            ViewGroup.LayoutParams.MATCH_PARENT,
        )
    }
    web.settings.apply {
        javaScriptEnabled = true
        allowFileAccess = false
        allowContentAccess = false
        blockNetworkLoads = true
        blockNetworkImage = true
        domStorageEnabled = false
        @Suppress("DEPRECATION")
        databaseEnabled = false
        setGeolocationEnabled(false)
        javaScriptCanOpenWindowsAutomatically = false
        setSupportMultipleWindows(false)
        mediaPlaybackRequiresUserGesture = true
        mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
        setSupportZoom(false)
        builtInZoomControls = false
        // The page gets the phone's text size through its appearance, so the web view doesn't scale it again.
        textZoom = 100
        cacheMode = WebSettings.LOAD_NO_CACHE
    }
    web.setBackgroundColor(AndroidColor.TRANSPARENT)
    web.isVerticalScrollBarEnabled = false
    web.webViewClient = object : WebViewClient() {
        // The page itself is the one load let through: it arrives as a data: URL, once, for the main frame.
        private var pageLoaded = false

        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true

        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
            if (!pageLoaded && request.isForMainFrame && request.url.scheme == "data") {
                pageLoaded = true
                return null
            }
            return WebResourceResponse("text/plain", "utf-8", 403, "Blocked", emptyMap(), ByteArrayInputStream(ByteArray(0)))
        }

        // A page that crashes its renderer only loses itself, never the app.
        @RequiresApi(26)
        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            report(MobileAppletEvent.Error("The applet stopped."))
            return true
        }
    }
    web.webChromeClient = object : WebChromeClient() {
        override fun onPermissionRequest(request: PermissionRequest) = request.deny()
        override fun onGeolocationPermissionsShowPrompt(origin: String?, callback: GeolocationPermissions.Callback) =
            callback.invoke(origin, false, false)
    }
    web.addJavascriptInterface(
        object {
            @JavascriptInterface
            fun post(raw: String) {
                val event = mobileAppletEvent(raw) ?: return
                web.post { report(event) }
            }
        },
        "MousseAppletHost",
    )
    web.loadDataWithBaseURL(null, html, "text/html", "utf-8", null)
    return web
}
