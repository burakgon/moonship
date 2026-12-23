package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.kit.HeadControl
import com.bgnresearch.moonship.kit.MenuPopup

@Composable
private fun Quiet(words: String) = Text(words, Modifier.padding(horizontal = 8.dp, vertical = 16.dp), color = ink.muted, fontSize = 15.sp, lineHeight = 21.sp)

/** Every project of the connected computers with how many workspaces it has: a press opens its page for new work, and "…" what else is done with
 * it. Under them Open a Folder. */
internal class ProjectsPage(val fleet: Fleet) : Panel { override val subject get() = "projects" }

@Composable
internal fun ProjectsScreen(fleet: Fleet, page: ProjectsPage) {
    val hosts = fleet.saved.filter { it.interactive && it.profile.isBridge }
    Column(Modifier.fillMaxSize().testTag("projects-page")) {
        Top(t(R.string.more_projects), null, { Tool(G.ArrowLeft, t(R.string.back)) { fleet.back() } })
        LazyColumn(Modifier.weight(1f).fillMaxWidth(), contentPadding = PaddingValues(start = 12.dp, end = 12.dp, bottom = 24.dp)) {
            if (hosts.isEmpty()) item("none") { Quiet(t(R.string.projects_none)) }
            for (host in hosts) {
                val all = host.projects.listing.workspaces.filter { it.id.isNotEmpty() }
                val roots = all.filter { it.folder == it.root }.distinctBy { it.root }.ifEmpty { all.distinctBy { it.root } }
                if (hosts.size > 1) item("h/" + host.id) { Section(visibleText(host.profile.name), Modifier.padding(start = 6.dp, top = 8.dp)) }
                for (root in roots) item(host.id + "/" + root.root) {
                    val count = all.count { it.root == root.root }
                    var open by remember { mutableStateOf(false) }
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Row(Modifier.weight(1f).heightIn(min = 60.dp).clip(RoundedCornerShape(12.dp)).clickable(role = Role.Button) { fleet.openProject(host, root, asked = false) }
                            .testTag("projects-open-${root.id}").padding(horizontal = 6.dp, vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                            Box(Modifier.size(34.dp).clip(RoundedCornerShape(9.dp)).background(ink.group), contentAlignment = Alignment.Center) {
                                Text(letters(root.project), color = ink.muted, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                            }
                            Column(Modifier.weight(1f)) {
                                Text(visibleText(root.project), color = ink.text, fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                Text(androidx.compose.ui.res.pluralStringResource(R.plurals.projects_workspaces, count, count), color = ink.quiet,
                                    fontSize = 13.5.sp, maxLines = 1)
                            }
                        }
                        Box {
                            HeadControl(G.Ellipsis, t(R.string.more), tag = "projects-more-${root.id}") { open = true }
                            MenuPopup(open, { open = false }) {
                                group { item(t(R.string.new_work), G.Plus, "projects-new") { fleet.openProject(host, root, asked = true) } }
                                // An older computer lets go of its workspaces one by one, in the list.
                                if (host.projects.listing.actions) group {
                                    item(t(R.string.remove_project), G.Trash, "projects-remove", danger = true) { fleet.open(RemoveProject(host, root.root, root.project)) }
                                }
                            }
                        }
                    }
                }
                item("open/" + host.id) {
                    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).clip(RoundedCornerShape(12.dp)).clickable(role = Role.Button) { fleet.open(AddProject(host)) }
                        .padding(horizontal = 10.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        Glyph(G.FolderPlus, tint = ink.tint, size = 18.dp)
                        Text(t(R.string.open_folder_here), color = ink.tint, fontSize = 15.sp)
                    }
                }
            }
        }
    }
}
