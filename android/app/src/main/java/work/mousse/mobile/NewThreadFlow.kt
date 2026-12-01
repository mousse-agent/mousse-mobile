package work.mousse.mobile

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.launch
import uniffi.mousse_mobile_core.MobileHome
import uniffi.mousse_mobile_core.MobileHomeProject
import uniffi.mousse_mobile_core.MobileHomeView
import uniffi.mousse_mobile_core.MobileProjectPlace
import uniffi.mousse_mobile_core.MobileThreadRow

/** No project: a thread that runs on a computer outside any project. */
private const val NO_PROJECT = ""

/**
 * Starting a thread from home: the project first (recent first, searchable), then where it runs only when two or more
 * connected computers have it. The core picks the default: the computer last used for that project, else the one with
 * its newest thread. The thread then opens, with the model, effort and access controls in its composer.
 */
@Composable
internal fun NewThreadFlow(
    view: MobileHomeView,
    home: MobileHome,
    startProject: String? = null,
    dismiss: () -> Unit,
    opened: (computer: String, thread: MobileThreadRow) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var query by remember { mutableStateOf("") }
    // Opened for a project (a thread's own, or a route): ask where only when two or more connected computers have it.
    var chosen by remember {
        mutableStateOf(startProject?.takeIf { key ->
            val places = if (key == NO_PROJECT) view.anywhere else view.projects.firstOrNull { it.key == key }?.places.orEmpty()
            places.count { it.available } > 1
        })
    }
    var creating by remember { mutableStateOf<MobileProjectPlace?>(null) }
    var failure by remember { mutableStateOf<String?>(null) }
    val several = view.computers.size > 1

    fun start(place: MobileProjectPlace) {
        if (creating != null) return
        creating = place
        failure = null
        scope.launch {
            val result = home.startThread(place.computer, place.projectId)
            creating = null
            result.thread?.let { opened(place.computer, it) } ?: run { failure = result.failure?.reason ?: "Couldn’t start the thread." }
        }
    }

    fun placesOf(key: String?): List<MobileProjectPlace> =
        if (key == NO_PROJECT) view.anywhere else view.projects.firstOrNull { it.key == key }?.places.orEmpty()

    fun pick(key: String) {
        val reachable = placesOf(key).filter { it.available }
        when (reachable.size) {
            0 -> failure = if (key == NO_PROJECT) "No computer is connected." else "No computer with this project is connected."
            1 -> start(reachable.first())
            else -> {
                failure = null
                chosen = key
            }
        }
    }

    // With one such computer it starts there at once, as picking the project does; with none it says so. Only once:
    // the flow rebuilt (a rotation, a theme change) must not start a second thread while the first may be on its way.
    var begun by rememberSaveable { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        if (!begun && startProject != null && chosen == null) {
            begun = true
            pick(startProject)
        }
    }

    val step = chosen
    if (step == null) {
        MousseSheet("New thread", { if (creating == null) dismiss() }) {
            SearchField(query, { query = it }, "Search projects", Modifier.padding(horizontal = MousseTokens.space4, vertical = MousseTokens.space1))
            failure?.let { SheetNote(it, tone = Tone.Danger) }
            creating?.let { Starting(it) }
            val needle = query.trim().lowercase()
            val projects = view.projects.filter { needle.isEmpty() || it.name.lowercase().contains(needle) }
            LazyColumn(Modifier.fillMaxWidth().heightIn(max = 460.dp)) {
                if (needle.isEmpty()) item(key = "none") {
                    PickRow("No project", detail = if (several) "Runs on a computer, outside any project" else null,
                        enabled = creating == null, onClick = { pick(NO_PROJECT) }) {
                        ProjectAvatar("", null, 40.dp)
                    }
                }
                items(projects, key = { it.key }) { project ->
                    PickRow(project.name, detail = placesLine(project, several), enabled = creating == null &&
                        project.places.any { it.available }, onClick = { pick(project.key) }) {
                        ProjectAvatar(project.monogram, project.hue.toInt(), 40.dp)
                    }
                }
                if (projects.isEmpty() && needle.isNotEmpty()) item(key = "nothing") { SheetNote("No project matches.") }
            }
        }
    } else {
        val project = view.projects.firstOrNull { it.key == step }
        MousseSheet(
            "Where should it run?", { if (creating == null) dismiss() },
            subtitle = project?.name ?: "No project",
        ) {
            failure?.let { SheetNote(it, tone = Tone.Danger) }
            creating?.let { Starting(it) }
            Column(Modifier.padding(bottom = MousseTokens.space2)) {
                for (place in placesOf(step)) {
                    ChoiceRow(
                        place.computerName,
                        onClick = { start(place) },
                        detail = when {
                            !place.available -> "Offline"
                            place.lastUsed -> "Last used"
                            else -> null
                        },
                        selected = place.preferred,
                        enabled = place.available && creating == null,
                        icon = MousseIcons.computer,
                    )
                }
            }
        }
    }
}

/** Which computers have a project, said quietly; nothing when there is only one computer. */
private fun placesLine(project: MobileHomeProject, several: Boolean): String? {
    if (!several) return null
    val names = project.places.map { it.computerName + if (it.available) "" else " (offline)" }
    return names.joinToString(" · ")
}

@Composable
private fun Starting(place: MobileProjectPlace) {
    Row(Modifier.padding(horizontal = MousseTokens.space5, vertical = MousseTokens.space2), verticalAlignment = Alignment.CenterVertically) {
        Spinner(16.dp, Mousse.colors.accent)
        Spacer(Modifier.width(MousseTokens.space2))
        Text("Starting on ${place.computerName}…", style = Mousse.type.callout, color = Mousse.colors.textSecondary)
    }
}

/** A choice in a picker with art on the left: a project's avatar, its name and a quiet line. */
@Composable
internal fun PickRow(
    title: String,
    detail: String? = null,
    enabled: Boolean = true,
    onClick: () -> Unit,
    leading: @Composable () -> Unit,
) {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = MousseTokens.space2).heightIn(min = 56.dp)
            .clip(MousseShapes.control)
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .alpha(if (enabled) 1f else 0.45f)
            .padding(horizontal = MousseTokens.space3, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        leading()
        Spacer(Modifier.width(MousseTokens.space3))
        Column(Modifier.weight(1f)) {
            Text(title, style = Mousse.type.body, color = Mousse.colors.text, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (detail != null) Text(detail, style = Mousse.type.footnote, color = Mousse.colors.textSecondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}
