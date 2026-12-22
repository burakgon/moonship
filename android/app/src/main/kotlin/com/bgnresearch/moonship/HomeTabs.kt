package com.bgnresearch.moonship

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.NavigationRailItemDefaults
import androidx.compose.material3.ShortNavigationBar
import androidx.compose.material3.ShortNavigationBarItem
import androidx.compose.material3.ShortNavigationBarItemDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.Plane

/** The five places of the window, each a word under its sign, in one order on every size of screen. */
internal enum class HomeTab(val words: Int, val glyph: G, val tag: String) {
    Agents(R.string.tab_agents, G.Sparkle, "tab-agents"),
    Inbox(R.string.tab_inbox, G.Inbox, "tab-inbox"),
    Tasks(R.string.tab_tasks, G.Clock3, "tab-tasks"),
    Issues(R.string.tab_issues, G.CircleDot, "tab-issues"),
    More(R.string.frame_more, G.LayoutGrid, "tab-more");

    /** The places whose rows open the work: it stands beside their list, or in its stead where the window has room for one. */
    val holdsWork get() = this == Agents || this == Inbox
    /** The place whose stack of pages this one shows: the two that hold the work have one between them. */
    val stack get() = if (holdsWork) Agents else this
}

/** A page shown as a tab: no arrow back, since nothing lies under it. */
internal val LocalAsTab = compositionLocalOf { false }

/** The five places under a place's list, where the window is too narrow for a rail. */
@Composable
internal fun PlacesBar(fleet: Fleet, modifier: Modifier = Modifier) {
    Column(modifier.fillMaxWidth().background(ink.base).testTag("tab-bar")) {
        HorizontalDivider(color = ink.hairline)
        Held {
            ShortNavigationBar(containerColor = Color.Transparent, windowInsets = WindowInsets(0)) {
                for (place in HomeTab.entries) {
                    val unread = fleet.unread(place)
                    ShortNavigationBarItem(fleet.tab == place, { fleet.choose(place) }, { PlaceSign(place, unread) }, { PlaceWord(place, fleet.tab == place) },
                        Modifier.placeName(place, unread), colors = ShortNavigationBarItemDefaults.colors(
                            selectedIconColor = Brand.word, selectedTextColorTopIconPosition = Brand.word, selectedIndicatorColor = Plane.field,
                            unselectedIconColor = ink.text, unselectedTextColor = ink.muted))
                }
            }
        }
    }
}

/** The five places at the start of a wide window. One that is too low for them lets them scroll. */
@Composable
internal fun PlacesRail(fleet: Fleet, modifier: Modifier = Modifier) {
    Box(modifier.fillMaxHeight().testTag("tab-bar")) {
        Held {
            NavigationRail(Modifier.verticalScroll(rememberScrollState()), containerColor = Color.Transparent, windowInsets = WindowInsets(0)) {
                for (place in HomeTab.entries) {
                    val unread = fleet.unread(place)
                    NavigationRailItem(fleet.tab == place, { fleet.choose(place) }, { PlaceSign(place, unread) }, Modifier.placeName(place, unread),
                        label = { PlaceWord(place, fleet.tab == place) }, colors = NavigationRailItemDefaults.colors(
                            selectedIconColor = Brand.word, selectedTextColor = Brand.word, indicatorColor = Plane.field,
                            unselectedIconColor = ink.text, unselectedTextColor = ink.muted))
                }
            }
        }
    }
}

/** How many of the bell's notifications nobody has read yet, on all computers. One that is away is counted with what is known of it. */
private fun Fleet.unread(place: HomeTab) = if (place != HomeTab.Inbox) 0 else saved.sumOf { it.board.noticeBook.unread }

/** Reads each computer's notifications again whenever they moved there, for the number on Inbox. */
@Composable
internal fun UnreadWatch(fleet: Fleet) {
    val able = fleet.saved.filter { it.board.able }
    LaunchedEffect(able.map { it.board.marks?.notices }) { for (host in able) host.board.noticeBook.readNotices() }
}

@Composable
private fun PlaceSign(place: HomeTab, unread: Int) = BadgedBox({
    if (unread > 0) Badge(Modifier.clearAndSetSemantics {}, containerColor = ink.danger, contentColor = Color.White) {
        Text(if (unread > 99) "99+" else unread.toString(), fontSize = 11.sp, lineHeight = 16.sp, fontWeight = FontWeight.SemiBold)
    }
}) { Glyph(place.glyph, size = 24.dp, tint = androidx.compose.material3.LocalContentColor.current) }

@Composable
private fun PlaceWord(place: HomeTab, chosen: Boolean) = Text(t(place.words), fontSize = 12.sp, lineHeight = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
    fontWeight = if (chosen) FontWeight.SemiBold else FontWeight.Medium)

@Composable
private fun Modifier.placeName(place: HomeTab, unread: Int): Modifier {
    val name = if (unread > 0) t(R.string.frame_unread, t(place.words), unread) else t(place.words)
    return testTag(place.tag).semantics { contentDescription = name }
}

/** The words under the signs grow with the text size, but no more than their fifth of the narrowest screen has room for. */
@Composable
private fun Held(content: @Composable () -> Unit) {
    val density = LocalDensity.current
    CompositionLocalProvider(LocalDensity provides Density(density.density, density.fontScale.coerceAtMost(1.3f)), content)
}

/** Lies under the keyboard: as that comes up over it, it gives up its place and stays where it is. */
@Composable
internal fun Modifier.underKeyboard(): Modifier {
    val keys = WindowInsets.ime
    return layout { measurable, constraints ->
        val placed = measurable.measure(constraints)
        val under = keys.getBottom(this).coerceAtMost(placed.height)
        layout(placed.width, placed.height - under) { placed.place(0, -under) }
    }
}
