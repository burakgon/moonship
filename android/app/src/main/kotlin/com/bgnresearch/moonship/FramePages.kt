package com.bgnresearch.moonship

import androidx.compose.runtime.Composable
import androidx.compose.runtime.key

/* Every page of the app: the screen that draws it, and how it stands in the frame. A new page is told here, and only here. */

@Composable
internal fun PageScreen(fleet: Fleet, page: Panel) {
    when (page) {
        Panel.Computers -> Computers(fleet)
        Panel.Tailscale -> TailnetScreen(fleet)
        Panel.Add -> Add(fleet)
        Panel.Settings -> SettingsScreen(fleet)
        Panel.KeyBar -> KeyBarSettings(fleet)
        Panel.Alerts -> AlertSettings(fleet)
        Panel.Terms -> Terms(fleet)
        is Panel.Manage -> Manage(fleet, page.host)
        is Panel.Details -> Details(fleet, page.host)
        is Panel.Why -> Why(fleet, page.host)
        is Panel.Diagnostics -> Diagnostics(fleet, page.host)
        is ShareDraft -> ShareDraftScreen(fleet, page)
        is Address -> AddressForm(fleet, page)
        is AlternateAddress -> AlternateAddressScreen(fleet, page)
        is DiscoveryPage -> DiscoveryScreen(page)
        is DirectPreferences -> DirectSettings(fleet, page)
        is SignIn -> LoginForm(fleet, page)
        is Pairing -> PairForm(fleet, page)
        is FileBrowser -> FilesScreen(fleet, page)
        is ProjectFilesPage -> ProjectFilesScreen(fleet, page)
        is AboutPage -> AboutScreen(fleet, page)
        is HelperPage -> HelperScreen(fleet, page)
        is ChangesPage -> ChangesScreen(fleet, page)
        is BranchesPage -> BranchesScreen(fleet, page)
        is HookPage -> HookScreen(fleet, page)
        is ReviewPage -> ReviewScreen(fleet, page)
        is TurnPage -> TurnScreen(fleet, page)
        is CommitPage -> CommitScreen(fleet, page)
        is BrowserPage -> BrowserScreen(fleet, page)
        is PageProfilesPage -> PageProfilesScreen(fleet, page)
        is PageProfilePage -> PageProfileScreen(fleet, page)
        is LivePage -> LiveScreens(fleet, page)
        is DevicesPage -> DevicesScreen(fleet, page)
        is MarkupPage -> MarkupScreen(fleet, page)
        is PullPage -> PullScreen(fleet, page)
        is TasksPage -> TasksScreen(fleet, page)
        is TaskPage -> TaskScreen(fleet, page)
        is PullsPage -> PullsScreen(fleet, page)
        is ProjectsPage -> ProjectsScreen(fleet, page)
        is UpdatesPage -> UpdatesScreen(fleet, page)
        is McpPage -> McpScreen(fleet)
        // Another draft is another page: beside the list one opens in the place of the other, and the keyboard waits until its field is pressed.
        is NewWork -> key(page.draft) { NewWorkScreen(fleet, page) }
        is IntoProject -> IntoProjectScreen(fleet, page)
        is PageLarge -> PageLargeScreen(fleet, page)
        is AbreastPage -> AbreastScreen(fleet, page)
        is Overlay -> Unit
    }
}

/** A sheet over whatever is open. One that is a form stands beside the list instead, where the window has room for that. */
@Composable
internal fun SheetScreen(fleet: Fleet, sheet: Panel) {
    when (sheet) {
        is TaskForm -> TaskSheet(fleet, sheet)
        is DeleteWorkspace -> DeleteSheet(fleet, sheet)
        is RemoveProject -> RemoveSheet(fleet, sheet)
        is ResumeSheet -> ResumeSheetScreen(fleet, sheet)
        is NewTab -> NewTabSheet(fleet, sheet)
        is BranchSheet -> BranchSheetScreen(fleet, sheet)
        is StartSheet -> StartSheetScreen(fleet, sheet)
        is ShareInSheet -> ShareInScreen(fleet, sheet)
        else -> Unit
    }
}

/** A form that is a sheet where one thing is seen at a time, and else stands in the work's place or in the third column. */
internal val Panel.form get() = this is TaskForm

/** A form as a column of its own. */
@Composable
internal fun FormBeside(fleet: Fleet, form: Panel) {
    if (form is TaskForm) TaskColumn(fleet, form)
}

/** It has the whole window, also where a list would stand beside it: what needs all the room there is, and the private pages that a
 * computer is added with. */
internal val Panel.covers: Boolean get() = when (this) {
    is BrowserPage, is DevicesPage, is MarkupPage, is PageLarge, Panel.Add, is Pairing, is Address, is SignIn, is DiscoveryPage -> true
    is LivePage -> playback != null
    else -> false
}

/** It is as high with the keyboard as without, and sees to itself what that covers: a picture that is made smaller under a finger would be another one there. */
internal val Panel.steady: Boolean get() = this is DevicesPage

/** What it shows is a picture on black, whatever the app looks like else. */
internal val Panel.cinema: Boolean get() = this is LivePage && playback != null || this is DevicesPage && dark

/** What it shows is for nobody else: while it is in front no picture of the window can be taken. */
internal val Panel.secret: Boolean get() = when (this) {
    is SignIn, is Pairing, is Address, is AlternateAddress, is DiscoveryPage, is DirectPreferences, is ShareDraft, is LivePage -> true
    else -> false
}

/** The computer it is about. Once that is removed the page goes with it. */
internal val Panel.computer: Computer? get() = when (this) {
    Panel.Computers, Panel.Tailscale, Panel.Add, Panel.Settings, Panel.KeyBar, Panel.Alerts, Panel.Terms, is ShareInSheet -> null
    is Panel.Manage -> host
    is Panel.Details -> host
    is Panel.Why -> host
    is Panel.Diagnostics -> host
    is ShareDraft -> target.host
    is Address -> existing
    is AlternateAddress -> host
    is DiscoveryPage, is Pairing -> null
    is DirectPreferences -> host
    is SignIn -> existing
    is FileBrowser -> host
    is ProjectFilesPage -> host
    is AboutPage -> host
    is HelperPage -> host
    is ChangesPage -> host
    is BranchesPage -> host
    is HookPage -> host
    is ReviewPage -> host
    is TurnPage -> host
    is CommitPage -> host
    is BrowserPage -> host
    is PageProfilesPage -> host
    is PageProfilePage -> host
    is LivePage -> host
    is DevicesPage -> host
    is MarkupPage -> destination.host
    is PullPage -> host
    is TaskPage -> host
    // What is written for new work outlives its computer.
    is TasksPage, is PullsPage, is ProjectsPage, is UpdatesPage, is McpPage, is NewWork -> null
    is NewTab -> host
    is IntoProject -> host
    is PageLarge -> room.host
    is AbreastPage -> host
    is TaskForm -> host
    is ResumeSheet -> host
    is DeleteWorkspace -> host
    is RemoveProject -> host
    is Overlay -> null
}
