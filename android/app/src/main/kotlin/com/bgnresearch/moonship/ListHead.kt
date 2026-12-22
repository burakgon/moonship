package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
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
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** The computers the list shows: one chosen in the head, else all of them. */
internal fun Fleet.listed(): List<Computer> = listOnly?.let { id -> saved.filter { it.id == id }.ifEmpty { null } } ?: saved

/** The list's head: the computer's name with its dot (a press chooses another, or all of them), and Filter. */
@Composable
internal fun ListHead(fleet: Fleet) {
    var menu by remember { mutableStateOf(false) }
    val only = fleet.listOnly?.let { id -> fleet.saved.firstOrNull { it.id == id } } ?: fleet.saved.singleOrNull()
    val name = only?.profile?.name?.let(::visibleText) ?: t(R.string.list_all_computers)
    Row(Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(start = 8.dp, end = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.weight(1f)) {
            Row(Modifier.heightIn(min = 44.dp).clip(RoundedCornerShape(12.dp)).clickable(role = Role.DropdownList) { menu = true }
                .semantics(mergeDescendants = true) { heading() }.testTag("list-computer").padding(horizontal = 12.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(name, color = ink.text, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false))
                only?.let { Box(Modifier.size(8.dp).background(it.indicator(), CircleShape)) }
                Glyph(G.ChevronDown, tint = ink.muted, size = 16.dp)
            }
            Menu(menu, { menu = false }) {
                if (fleet.saved.size > 1) Choice(if (fleet.listOnly == null) G.Check else G.Circle, R.string.list_all_computers, "list-computer-all") {
                    menu = false
                    fleet.listOnly = null
                }
                for (host in fleet.saved) androidx.compose.material3.DropdownMenuItem(
                    text = { Text(visibleText(host.profile.name), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                    leadingIcon = { Box(Modifier.size(8.dp).background(host.indicator(), CircleShape)) },
                    trailingIcon = { if (only === host && (fleet.listOnly != null || fleet.saved.size == 1)) Glyph(G.Check, tint = ink.tint, size = 18.dp) },
                    modifier = Modifier.testTag("list-computer-${host.id}"),
                    onClick = { menu = false; fleet.listOnly = host.id })
                HorizontalDivider(color = ink.hairline)
                Choice(G.Plus, R.string.add_computer_menu, "list-add-computer") { menu = false; fleet.open(Panel.Add) }
            }
        }
        ListFilter(fleet, words = true)
    }
}
