package com.bgnresearch.moonship.kit

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentHeight
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.input.rememberTextFieldState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.G
import com.bgnresearch.moonship.Glyph
import com.bgnresearch.moonship.bridge.AgentProgram
import com.bgnresearch.moonship.ink

/** Every piece of the kit in its states, a page for each kind of piece. Its words are samples, in the two languages of the app. */
internal object KitGallery {
    /** What may be cut, for it is longer than its place on purpose: a tab's name, a step, a folded question, a page named by the person. */
    val long = setOf(LONG_TAB, TAB, LONG_STEP, LONG_ASK, LONG_NAME, LONG_PLACE, LONG_HINT, LONG_HINT_TR)

    /** The pages that are drawn in the window itself, by name. */
    val pages: Map<String, @Composable ColumnScope.() -> Unit> = mapOf(
        "signs" to { Signs() },
        "heads" to { Heads() },
        "tabs" to { Tabs() },
        "asks" to { Asks() },
        "lines" to { Lines() },
        "answers" to { Answers() },
        "feet" to { Feet() },
        "find" to { Find() },
        "places" to { Places() },
    )

    /** What stands in a window of its own, one at a time. */
    val overlays: Map<String, @Composable () -> Unit> = mapOf(
        "menu" to { Overlay { MenuPopup(true, {}, rows = { workspace(this) }) } },
        "menu-more" to { Overlay { MenuPopup(true, {}, rows = { chat(this) }) } },
        "menu-choice" to { Overlay { MenuPopup(true, {}, rows = { snooze(this) }) } },
        "name" to { NameAlert(say("Rename Tab", "Sekmeyi Adlandır"), "Release notes", "Claude Code", {}, {}) },
        "name-empty" to { NameAlert(say("Rename Tab", "Sekmeyi Adlandır"), "", "Claude Code", {}, {},
            message = say("Left empty, it has its program’s name.", "Boş bırakırsanız programının adını alır.")) },
        "name-wrong" to { NameAlert(say("Rename Tab", "Sekmeyi Adlandır"), "Release notes", "Claude Code", {}, {},
            problem = { if (it.length > 256) say("A name has at most 256 characters.", "Bir ad en çok 256 karakter olabilir.") else null }) },
        "ask-one" to { AskBeside(say("Delete “Skip idle frames”?", "“Skip idle frames” silinsin mi?"),
            listOf(Answer(say("Delete Workspace", "Çalışma Alanını Sil"), "delete") {}), {},
            lines = listOf(say("Its folder and its branch go. 1 agent is still working. Its 3 tabs close.", "Klasörü ve dalı gider. 1 ajan hâlâ çalışıyor. 3 sekmesi kapanır."))) },
        "ask-more" to { AskBeside(say("Close “Waiting”?", "“Waiting” kapatılsın mı?"),
            listOf(Answer(say("Close Tab", "Sekmeyi Kapat"), "close") {}, Answer(say("Close with Its Helpers", "Yardımcılarıyla Birlikte Kapat"), "close-all") {}), {},
            lines = listOf(say("Claude Code is working. It has 2 helpers.", "Claude Code çalışıyor. 2 yardımcısı var."))) },
        "make" to { MakeSheet(say("New Task", "Yeni Görev"), say("Save", "Kaydet"), {}, {}, foot = { FormFoot() }) { Form() } },
        "make-off" to { MakeSheet(say("New Issue", "Yeni Issue"), say("Create", "Oluştur"), {}, {}, ready = false) { Form(rows = 2) } },
        "make-busy" to { MakeSheet(say("New Pull Request", "Yeni Pull Request"), say("Create", "Oluştur"), {}, {}, busy = true) { Form(rows = 4) } },
    )

    private const val LONG_TAB = "Fix the list of projects on the cover screen"
    /** Fits by itself, but not between three controls at the largest text. */
    private const val TAB = "Review of render.rs"
    private const val LONG_STEP = "Fold the field’s row when the keyboard comes up on the cover"
    private const val LONG_ASK = "Which screen should I measure next, the cover or the inner one with the keyboard up?"
    private const val LONG_NAME = "moonship-navigation-and-list-rework-2026"
    /** Typed over a name, it cannot be taken. */
    val TOO_LONG = "Release notes for everything since the last time ".repeat(6)
    private const val LONG_PLACE = "orbit · ms/navigation-and-list-rework-for-phones"
    /** What a field is for stays one line, at any length. */
    private const val LONG_HINT = "What should change before “Draw only the rows that changed” can be merged?"
    private const val LONG_HINT_TR = "“Yalnızca değişen satırları çiz” birleştirilmeden önce ne değişmeli?"

    @Composable fun say(english: String, turkish: String) = if (LocalConfiguration.current.locales[0].language == "tr") turkish else english

    @Composable private fun Part(title: String, content: @Composable ColumnScope.() -> Unit) {
        Text(title, Modifier.padding(start = 16.dp, top = 18.dp, bottom = 6.dp), color = ink.quiet, style = Type.small)
        Column(verticalArrangement = Arrangement.spacedBy(10.dp), content = content)
    }

    @Composable private fun Edged(content: @Composable ColumnScope.() -> Unit) =
        Column(Modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(10.dp), content = content)

    @Composable private fun Signs() {
        Part("Plane · Brand") {
            Row(Modifier.padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for ((name, colour) in listOf("ground" to Plane.ground, "raised" to Plane.raised, "field" to Plane.field, "line" to Plane.line, "blue" to Brand.blue))
                    Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
                        Box(Modifier.fillMaxWidth().height(40.dp).background(colour, RoundedCornerShape(10.dp)).border(1.dp, ink.text.copy(alpha = .15f), RoundedCornerShape(10.dp)))
                        Text(name, color = ink.muted, style = Type.small.copy(fontSize = Type.small.fontSize / LocalDensity.current.fontScale))
                    }
            }
        }
        Part("Type") {
            Edged {
                for ((name, style) in listOf("title 19/24" to Type.title, "heading 15/20" to Type.heading, "body 16/24" to Type.body, "row 15/20" to Type.row,
                    "second 13.5/18" to Type.second, "small 12.5/16" to Type.small, "code 13/19" to Type.code)) Text(name, color = ink.text, style = style)
                Text(say("A word that is pressed", "Basılan bir söz"), color = Brand.word, style = Type.heading)
            }
        }
        Part("StatusGlyph") {
            for (size in listOf(14, 18, 20, 28)) Row(Modifier.padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                for (status in Status.entries) StatusGlyph(status, size = size.dp)
            }
            Row(Modifier.fillMaxWidth().background(Plane.raised).padding(16.dp), horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                for (status in Status.entries) StatusGlyph(status, size = 20.dp)
            }
        }
        Part("ProjectBadge") {
            Row(Modifier.padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for ((n, letters) in listOf("Or", "No", "Mo", "Ap", "Ka", "W", "it", "🚀").withIndex()) ProjectBadge(letters, n)
            }
            Row(Modifier.padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                ProjectBadge("Or", 0, size = 20.dp)
                ProjectBadge("Or", 0, size = 40.dp)
                ProjectBadge("Or", 1, closed = true)
                ProjectBadge("Or", -3)
            }
        }
        Part("RoundControl · HeadControl") {
            Row(Modifier.padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                RoundControl(G.SquareTerminal, "Terminal") {}
                RoundControl(G.MessagesSquare, say("Chat", "Sohbet")) {}
                RoundControl(G.Minimize, say("Leave Full Screen", "Tam Ekrandan Çık"), enabled = false) {}
                HeadControl(G.ListFilter, say("Filter", "Süz"), on = false) {}
                HeadControl(G.ListFilter, say("Filter", "Süz"), on = true) {}
                HeadControl(G.Plus, say("New", "Yeni"), enabled = false) {}
            }
        }
    }

    @Composable private fun Heads() {
        Part("PageHead") {
            PageHead("Studio", menu = { group { item("Studio", chosen = true) {}; item("Laptop", chosen = false) {} } }) {
                HeadControl(G.ListFilter, say("Filter", "Süz"), on = false) {}
                HeadControl(G.Plus, say("New", "Yeni")) {}
            }
            PageHead(say("Changes", "Değişiklikler"), subtitle = "orbit · main", back = {}) {
                HeadControl(G.Search, say("Find", "Bul")) {}
                PageMenu("page-more") { workspace(this) }
            }
            PageHead(LONG_NAME, subtitle = LONG_PLACE, back = {}) {
                HeadControl(G.Search, say("Find", "Bul")) {}
                HeadControl(G.Plus, say("New", "Yeni")) {}
                PageMenu("page-more-2") { workspace(this) }
            }
            PageHead(say("Key Bar", "Tuş Çubuğu"), back = {})
            PageHead(say("Notifications", "Bildirimler"))
            PageHead(say("Notifications", "Bildirimler"), subtitle = say("3 waiting for you", "3 tanesi sizi bekliyor"), back = {}, menu = { group { item("Studio") {} } }) {
                PageMenu("page-more-3") { workspace(this) }
            }
        }
        Part("SectionTitle") {
            SectionTitle(say("Waiting for you", "Sizi bekleyenler"))
            SectionTitle(say("What happened", "Olup bitenler"))
        }
    }

    val chips = listOf(
        TabChip(1, LONG_TAB, Status.Working, AgentProgram.Claude, value = "Running cargo test", tag = "tab-1"),
        TabChip(2, "zsh", shell = true, tag = "tab-2"),
        TabChip(3, "Waiting", Status.Question, AgentProgram.Claude, tag = "tab-3"),
        TabChip(4, TAB, Status.Done, AgentProgram.Codex, tag = "tab-4"),
        TabChip(5, "Bench", Status.Limit, tag = "tab-5"),
        TabChip(6, "Release notes", Status.Failed, tag = "tab-6"),
        TabChip(7, "Helper", agent = AgentProgram.Antigravity, value = "on ms/flaky-test", tag = "tab-7", branch = true),
        TabChip(8, "pane.rs", icon = G.FileText, unsaved = true, value = "Not saved", tag = "tab-8"),
        TabChip(9, "localhost:5173", icon = G.Globe, tag = "tab-9"),
    )

    @Composable private fun Tabs() {
        Part("TabChips") {
            for (open in listOf(1, 3, 6, 9)) {
                var now by remember { mutableStateOf(open) }
                TabChips(chips, now, { now = it }, edge = 8.dp) { id -> group { item("Rename $id", G.Pencil) {}; item("Close $id", G.X, danger = true) {} } }
            }
            TabChips(chips.take(2).reversed(), 2, {}, edge = 8.dp)
            TabChips(chips.slice(1..1), 2, {}, edge = 8.dp)
            // As in a session's head: between the way back and what a tab can be added with.
            Row(verticalAlignment = Alignment.CenterVertically) {
                HeadControl(G.ChevronLeft, say("Back", "Geri")) {}
                TabChips(chips, 4, {}, Modifier.weight(1f))
                HeadControl(G.Plus, say("New Tab", "Yeni Sekme")) {}
                PageMenu("tabs-more") { workspace(this) }
            }
        }
    }

    @Composable private fun Asks() {
        Part("AskPlane") {
            Edged {
                AskPlane(Status.Question, say("Edit src/pane.rs?", "src/pane.rs düzenlensin mi?"), trailing = "+3 −1",
                    answers = { AnswerPair(say("Don’t Allow", "İzin Verme"), say("Allow", "İzin Ver"), {}, {}) }) {
                    Text("- let rows = all\n+ let rows = changed", color = ink.muted, style = Type.code)
                }
                AskPlane(Status.Question, LONG_ASK, folded = true, unfold = {})
                AskPlane(Status.Question, say("Ready to code?", "Kodlamaya başlansın mı?"), trailing = say("3 steps", "3 adım"), answers = {
                    MainAnswer(say("Approve and Work on Its Own", "Onayla ve Kendi Çalışsın")) {}
                    PlainAnswer(say("Approve", "Onayla")) {}
                    PlainAnswer(say("Keep Planning", "Planlamayı Sürdür")) {}
                }) {
                    for (n in 1..3) Text("$n. " + say("Measure the rows that are drawn", "Çizilen satırları ölç"), color = ink.text, style = Type.row)
                }
                AskPlane(Status.Limit, say("Its plan is used up", "Planı doldu"), trailing = say("renews at 12:58", "12:58’de yenilenir"),
                    answers = { AnswerPair(say("Go On with…", "Şununla Sürdür…"), say("Go On at 12:58", "12:58’de Sürdür"), {}, {}, mainEnabled = false) })
                AskPlane(Status.Failed, say("It stopped with an error", "Bir hatayla durdu"))
            }
        }
        Part("AskPlane, " + say("more than it has room for", "yerine sığmayan")) {
            Edged {
                AskPlane(Status.Question, say("Run a command?", "Komut çalıştırılsın mı?"), Modifier.heightIn(max = 260.dp), tag = "ask-tall",
                    answers = { AnswerPair(say("Don’t Allow", "İzin Verme"), say("Allow", "İzin Ver"), {}, {}) }) {
                    Text((1..20).joinToString("\n") { "cargo bench --bench draw$it" }, color = ink.muted, style = Type.code)
                }
                // A phone on its side: the answers come at the end of what scrolls.
                AskPlane(Status.Question, say("Run a command?", "Komut çalıştırılsın mı?"), Modifier.heightIn(max = 170.dp), tag = "ask-low", answers = {
                    MainAnswer(say("Allow", "İzin Ver")) {}
                    PlainAnswer(say("Allow for This Session", "Bu Oturumda İzin Ver")) {}
                    PlainAnswer(say("Don’t Allow", "İzin Verme")) {}
                }) { Text("cargo bench --bench draw\ncargo test", color = ink.muted, style = Type.code) }
            }
        }
    }

    @Composable private fun Lines() {
        val time = say("4 min 49 s", "4 dk 49 sn")
        val beside = say("1 agent · 1 shell · 4 min 49 s", "1 ajan · 1 kabuk · 4 dk 49 sn")
        Part("StepLine") {
            Edged {
                StepLine("Fold the field", count = "2/3", detail = beside, short = time) {}
                StepLine(LONG_STEP, count = "2/3", detail = beside, short = time) {}
                StepLine(LONG_STEP, count = "2/3", detail = time)
                StepLine(say("Thinking", "Düşünüyor"), detail = "12 " + say("s", "sn"))
                StepLine(say("Working", "Çalışıyor"))
            }
        }
        Part("NetLine") {
            Edged {
                NetLine(Net.Offline, say("Studio is not connected", "Studio bağlı değil"), action = say("Connect", "Bağlan"))
                NetLine(Net.Dialing, say("Connecting to Studio", "Studio ile bağlantı kuruluyor"))
                NetLine(Net.NeedsYou, say("Sign-in needed", "Giriş gerekli"), action = say("Sign In", "Giriş Yap"))
                NetLine(Net.Failed, say("Input was not sent", "Girdi gönderilmedi"), action = say("Keep Typing", "Yazmayı Sürdür"))
                NetLine(Net.Failed, say("The computer did not answer in time, so nothing was sent to the agent.", "Bilgisayar zamanında yanıt vermedi, bu yüzden ajana hiçbir şey gönderilmedi."),
                    action = say("Try Again", "Tekrar Dene"))
            }
        }
        Part("NoticeLine") {
            Edged {
                NoticeLine(say("Marked done", "Bitti olarak işaretlendi"), action = say("Undo", "Geri Al"))
                NoticeLine(say("Closing “Waiting”", "“Waiting” kapanıyor"), remaining = { .65f }, action = say("Undo", "Geri Al"))
                NoticeLine(say("Link copied", "Bağlantı kopyalandı"))
                NoticeLine(say("The file could not be read", "Dosya okunamadı"), failed = true)
                NoticeLine(say("Release 0.24 notes and the screens for it were archived", "Release 0.24 notes and the screens for it arşivlendi"), action = say("Undo", "Geri Al"))
            }
        }
    }

    @Composable private fun Answers() {
        Part("AnswerPair") {
            Edged {
                AnswerPair(say("Don’t Allow", "İzin Verme"), say("Allow", "İzin Ver"), {}, {})
                AnswerPair(say("Queue", "Sıraya Al"), say("Send Now", "Şimdi Gönder"), {}, {}, mainEnabled = false)
                AnswerPair(say("Stop", "Durdur"), say("Go On", "Sürdür"), {}, {}, danger = true)
                AnswerPair(say("Stop", "Durdur"), say("Go On", "Sürdür"), {}, {}, danger = true, plainEnabled = false, busy = true)
                AnswerPair(say("Don’t Allow, and Say Why", "İzin Verme ve Nedenini Yaz"), say("Allow for This Session", "Bu Oturum Boyunca İzin Ver"), {}, {})
            }
        }
        Part("MainAction") {
            Edged {
                MainAction(say("Commit 3 Files…", "3 Dosyayı Commit Et…")) {}
                MainAction(say("Push 2 Commits", "2 Commit’i Gönder"), busy = true) {}
                MainAction(say("Open Pull Request…", "Pull Request Aç…"), enabled = false) {}
                MainAction(say("Delete Workspace", "Çalışma Alanını Sil"), danger = true) {}
                MainAction(say("Delete Workspace", "Çalışma Alanını Sil"), danger = true, busy = true) {}
            }
        }
        Part("PageFoot") {
            OverAPage {
                PageFoot(line = say("Choose at least one file.", "En az bir dosya seçin.")) { MainAction(say("Commit…", "Commit Et…"), enabled = false) {} }
            }
            PageFoot(line = say("The note was removed.", "Not kaldırıldı."), undo = {}) { MainAction(say("Give 2 Notes to the Agent", "2 Notu Ajana Ver")) {} }
            PageFoot(line = say("Pushed 2 commits to origin/topic. GitHub opens a pull request from it.", "2 commit origin/topic dalına gönderildi. GitHub ondan bir pull request açar."),
                undo = {}) { MainAction(say("Open Pull Request…", "Pull Request Aç…")) {} }
        }
    }

    /** What a page's foot looks like over the page. */
    @Composable private fun OverAPage(high: Dp = 220.dp, foot: @Composable () -> Unit) = Box(Modifier.fillMaxWidth()) {
        val row = say("Each row keeps a revision now.", "Her satır artık bir sürüm tutar.")
        Text(List(40) { row }.joinToString(" "), Modifier.height(high).clipToBounds().wrapContentHeight(Alignment.Top, unbounded = true).padding(horizontal = 16.dp),
            color = ink.text, style = Type.row)
        Box(Modifier.align(Alignment.BottomCenter)) { foot() }
    }

    @Composable private fun Feet() {
        val message = say("Message", "Mesaj")
        val commit = say("Commit 3 Files", "3 Dosyayı Commit Et")
        val reply = say("Reply", "Yanıtla")
        val short = say("Draw only the rows that changed", "Yalnızca değişen satırları çiz")
        val long = say("Draw only the rows that changed\n\nEach row keeps the revision it was drawn at. A row whose revision is older than the list’s is drawn again, " +
            "and every other one is left as it is. A row that is hidden keeps its revision too.", "Yalnızca değişen satırları çiz\n\nHer satır çizildiği sürümü tutar. Sürümü " +
            "listeninkinden eski olan satır yeniden çizilir, öbürleri olduğu gibi kalır. Gizli bir satır da sürümünü tutar.")
        Part("FootField") {
            OverAPage { PageFoot(holds = true) { FootField(rememberTextFieldState(), message, G.Check, commit, {}) } }
            PageFoot(holds = true) { FootField(rememberTextFieldState(short), message, G.Check, commit, {}) }
            PageFoot(holds = true) { FootField(rememberTextFieldState(long), message, G.Check, commit, {}) }
        }
        Part("FootField, " + say("on its way, and refused", "yolda ve geri çevrildi")) {
            PageFoot(holds = true) { FootField(rememberTextFieldState(short), message, G.Check, commit, {}, busy = true) }
            PageFoot(holds = true, line = say("Choose at least one file.", "En az bir dosya seçin.")) {
                FootField(rememberTextFieldState(short), message, G.Check, commit, {}, ready = false)
            }
            PageFoot(holds = true, line = say("GitHub did not take it: the branch moved on meanwhile. Nothing of what you wrote is lost.",
                "GitHub kabul etmedi: dal bu arada ilerledi. Yazdıklarınızdan hiçbir şey kaybolmadı.")) {
                FootField(rememberTextFieldState(short), message, G.Check, commit, {})
            }
        }
        Part("FootField · FootChip") {
            OverAPage {
                PageFoot(holds = true) { FootField(rememberTextFieldState(), reply, G.ArrowUp, reply, {}) {
                    FootChip(say("Hand to the Agent", "Ajana Ver"), G.Sparkles) {}
                    FootChip(say("Resolved", "Çözüldü"), G.Check, name = say("Mark as Resolved", "Çözüldü İşaretle")) {}
                } }
            }
            // Which line is told whole at any size of the words, and the row of chips goes on beyond its end where it has to.
            PageFoot(holds = true) { FootField(rememberTextFieldState(), say("Comment on original line 1284", "1284. özgün satıra yorum"), G.ArrowUp, say("Comment Now", "Şimdi Yorum Yap"), {}) {
                FootChip(say("Add to Review", "İncelemeye Ekle"), G.MessageSquarePlus, enabled = false) {}
                FootChip(say("Cancel", "Vazgeç"), G.X) {}
            } }
            PageFoot(holds = true) { FootField(rememberTextFieldState(short), reply, G.ArrowUp, reply, {}, ready = false) {
                FootChip(say("Hand to the Agent", "Ajana Ver"), G.Sparkles, busy = true) {}
                FootChip(say("Unresolve", "Çözülmedi İşaretle"), G.Undo2, enabled = false) {}
            } }
            PageFoot(holds = true) { FootField(rememberTextFieldState(), say(LONG_HINT, LONG_HINT_TR), G.ArrowUp, say("Request Changes", "Değişiklik İste"), {}) }
        }
    }

    @Composable private fun Find() {
        val hint = say("Find in Diff", "Farkta Bul")
        Part("SearchField") {
            SearchField(rememberTextFieldState(), say("Search", "Ara"))
            SearchField(rememberTextFieldState("render"), say("Search", "Ara"))
        }
        Part("FindField") {
            OverAPage(150.dp) { PageFoot(holds = true) { FindField(rememberTextFieldState(), hint, null, {}, {}) } }
            PageFoot(holds = true) { FindField(rememberTextFieldState("rows"), hint, Found(3, 12), {}, {}) }
            PageFoot(holds = true) { FindField(rememberTextFieldState("rows"), hint, null, {}, {}) }
            PageFoot(holds = true) { FindField(rememberTextFieldState("columns"), hint, Found(0, 0), {}, {}) }
            PageFoot(holds = true) { FindField(rememberTextFieldState("self.rows.iter().filter(|r| self.dirty.has(r.id))"), hint, Found(128, 1204), {}, {}) }
        }
        Part("FindField, " + say("alone in a Terminal’s foot", "Terminal’in ayağında tek başına")) {
            Box(Modifier.fillMaxWidth().height(Measure.foot).padding(start = 8.dp, end = 12.dp), contentAlignment = Alignment.Center) {
                FindField(rememberTextFieldState("cargo"), say("Find in the Terminal", "Terminal’de Bul"), Found(1, 7), {}, {}, Modifier.fillMaxWidth(), upwards = true)
            }
        }
    }

    @Composable private fun Places() {
        val none = PlaceWords(say("No work yet", "Henüz çalışma yok"), say("Open a folder on your computer to begin.", "Başlamak için bilgisayarınızda bir klasör açın."),
            say("Open a Folder…", "Klasör Aç…"), G.Sparkles, say("Resume a Conversation…", "Konuşmayı Sürdür…"))
        for (place in listOf(PlaceState.Empty, PlaceState.Offline, PlaceState.Failed, PlaceState.Old, PlaceState.Reading, PlaceState.Dialing)) Part("PlaceState $place") {
            Box(Modifier.fillMaxWidth().height((if (place == PlaceState.Reading || place == PlaceState.Dialing) 150.dp else if (place == PlaceState.Empty) 310.dp else 230.dp) * LocalDensity.current.fontScale.coerceAtMost(1.6f))
                .border(1.dp, Plane.line)) {
                PlaceState(place, "Studio", tag = "place-$place", connect = {}, retry = {}, failed = say("The tasks could not be read.", "Görevler okunamadı."),
                    old = PlaceWords(say("Moonship on Studio is too old for this", "Studio’daki Moonship bunun için eski"), say("Update it there.", "Orada güncelleyin.")), empty = none)
            }
        }
    }

    private fun workspace(rows: MenuRows) = with(rows) {
        val turkish = t(com.bgnresearch.moonship.R.string.kit_done) == "Bitti"
        fun say(english: String, words: String) = if (turkish) words else english
        trio("ms/flaky-test", G.GitBranch) {
            item(say("Changes", "Değişiklikler"), G.Diff, "menu-changes") {}
            item(say("Files", "Dosyalar"), G.Folder, "menu-files") {}
            item("Pull Request", G.GitPullRequest, "menu-pull") {}
        }
        group { item(say("Issues", "Issue’lar"), G.CircleDot) {} }
        group {
            item(say("Find", "Bul"), G.Search) {}
            more(say("Actions", "Eylemler"), G.Zap, "menu-actions") {
                group { item("Bench", G.Play, note = "cargo bench") {}; item("Deploy", G.Play, enabled = false, note = "make deploy") {} }
            }
            item(say("About", "Hakkında"), G.Info) {}
        }
        group {
            item(say("Rename…", "Yeniden Adlandır…"), G.Pencil) {}
            item(say("Close Tab", "Sekmeyi Kapat"), G.X, danger = true) {}
        }
    }

    private fun chat(rows: MenuRows) = with(rows) {
        val turkish = t(com.bgnresearch.moonship.R.string.kit_done) == "Bitti"
        fun say(english: String, words: String) = if (turkish) words else english
        group {
            more("Model", G.Brain, "menu-model", note = "Opus · " + say("high effort", "yüksek çaba")) {
                group(say("Model of this chat", "Bu sohbetin modeli")) {
                    item("Opus", chosen = true, note = say("The most capable", "En yeteneklisi")) {}
                    item("Sonnet", chosen = false) {}
                    item("Haiku", chosen = false, enabled = false) {}
                }
            }
        }
        group {
            item(say("Ask", "Sor"), chosen = false) {}
            item(say("Plan", "Plan"), chosen = true) {}
            item(say("Accept Edits", "Düzenlemeleri Kabul Et"), chosen = false) {}
        }
        group { item("Claude Code", mark = { Glyph(G.Bot, tint = Color.Unspecified.let { ink.tint }, size = 18.dp) }, note = say("Work · 12 % of the week left", "İş · haftalık %12 kaldı")) {} }
    }

    private fun snooze(rows: MenuRows) = with(rows) {
        val turkish = t(com.bgnresearch.moonship.R.string.kit_done) == "Bitti"
        fun say(english: String, words: String) = if (turkish) words else english
        group(say("Snooze Until", "Şuna Kadar Ertele")) {
            item(say("In an Hour", "1 Saat Sonra"), note = "11:41") {}
            item(say("This Evening", "Bu Akşam"), note = "18:00") {}
            item(say("Tomorrow", "Yarın"), note = "09:00") {}
            item(say("Next Week", "Gelecek Hafta"), note = say("Monday, 09:00", "Pazartesi 09:00")) {}
        }
    }

    @Composable private fun Overlay(content: @Composable () -> Unit) = Box(Modifier.width(48.dp).height(48.dp)) { content() }

    @Composable private fun ColumnScope.Form(rows: Int = 24) {
        SectionTitle(say("What it does", "Ne yapar"))
        for (n in 1..rows) Text("$n. " + say("Run the tests and say what failed.", "Testleri çalıştır ve neyin bozulduğunu söyle."), Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
            color = ink.text, style = Type.body)
    }

    @Composable private fun ColumnScope.FormFoot() =
        Text(say("Runs every day at 09:00.", "Her gün 09:00’da çalışır."), Modifier.align(Alignment.CenterHorizontally), color = ink.muted, style = Type.second)
}
