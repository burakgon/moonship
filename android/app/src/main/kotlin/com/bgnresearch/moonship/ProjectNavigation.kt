package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.window.layout.FoldingFeature
import com.bgnresearch.moonship.bridge.WorkspaceInfo
import com.bgnresearch.moonship.bridge.LinkException
import kotlinx.coroutines.launch

/** One shared preview per live conversation. The selected thread loads its own
 * history separately. Interactive programs never need a transcript request. */
@Composable
internal fun WatchSessionTitles(host: Computer) {
    val conversations by remember(host) { derivedStateOf { host.facts.values.any { it.conversation } } }
    if (!host.interactive || !conversations) return
    LaunchedEffect(host, host.connectionId, host.sidebar.inboxRevision) {
        try {
            host.agents.refresh()
        } catch (_: LinkException) {
            // Keep the terminal title and status during a failed refresh.
        }
    }
}
