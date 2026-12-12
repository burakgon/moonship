// Chromium renders off screen into memory. GTK draws those pixels inside
// the Moonship window on Wayland and X11. Only the user can open a
// separate Chrome window for extensions. The Terminal's OpenGL area,
// its PTY and scrollback stay intact.
#include "page.h"

#include <algorithm>
#include <arpa/inet.h>
#include <atomic>
#include <cerrno>
#include <cstring>
#include <dlfcn.h>
#include <sched.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

#ifdef GDK_WINDOWING_X11
#include <gdk/x11/gdkx.h>
#endif

static GtkWidget *overlay;
static void (*notifyPane)(void *, unsigned, unsigned);
static std::map<unsigned, P> current;
static std::map<unsigned, GdkRectangle> frames;
static bool testing, isolatedProfile, started, failed, bridged, bound, switching;
bool browserQuitting;
static std::vector<P> pages;
static P selected, adopting;
static int nextNumber, toolsFor;
static void *library;

bool browserTesting() { return testing; }
bool browserIsolated() { return isolatedProfile; }
bool browserStarted() { return started; }
bool browserBridged() { return bridged; }
const std::vector<P> &allPages() { return pages; }
P selectedPage() { return selected; }
void selectPage(const P &page) { selected = page; }
GtkWidget *browserOverlay() { return overlay; }
double monotonic() { return g_get_monotonic_time() / 1e6; }

#define API(name) static __typeof__(&name) fn_##name
API(cef_api_hash);
API(cef_initialize);
API(cef_shutdown);
API(cef_do_message_loop_work);
API(cef_browser_host_create_browser_sync);
API(cef_string_userfree_utf16_free);
API(cef_string_list_alloc);
API(cef_string_list_append);
API(cef_string_list_free);

// CEF passes one reference for each ref-counted argument to a callback.
// Likewise, give it a reference when passing a structure back across the ABI.
void retainCEF(void *p) {
  auto *base = (cef_base_ref_counted_t *)p;
  if (base)
    base->add_ref(base);
}
void releaseCEF(void *p) {
  auto *base = (cef_base_ref_counted_t *)p;
  if (base)
    base->release(base);
}
namespace {
struct Ref {
  void *p;
  ~Ref() { releaseCEF(p); }
};

// Each handler is shared across pages, anchored for the lifetime of the App.
template <typename T> struct Handler {
  T value;
  std::atomic<int> count;
};
std::atomic<int> *refs(cef_base_ref_counted_t *b) {
  return (std::atomic<int> *)((char *)b + b->size);
}
void CEF_CALLBACK add(cef_base_ref_counted_t *b) { refs(b)->fetch_add(1); }
int CEF_CALLBACK drop(cef_base_ref_counted_t *b) { return refs(b)->fetch_sub(1) == 1; }
int CEF_CALLBACK one(cef_base_ref_counted_t *b) { return refs(b)->load() == 1; }
int CEF_CALLBACK any(cef_base_ref_counted_t *b) { return refs(b)->load() > 0; }
template <typename T> void init(Handler<T> &h) {
  static_assert(offsetof(Handler<T>, count) == sizeof(T), "the count follows the structure");
  h.count = 1;
  auto *base = (cef_base_ref_counted_t *)&h.value;
  base->size = sizeof(T);
  base->add_ref = add;
  base->release = drop;
  base->has_one_ref = one;
  base->has_at_least_one_ref = any;
}
template <typename T> T *lend(Handler<T> &h) {
  retainCEF(&h.value);
  return &h.value;
}
} // namespace

static Handler<cef_app_t> application;
static Handler<cef_browser_process_handler_t> pump;
static Handler<cef_client_t> client;
static Handler<cef_life_span_handler_t> life;
static Handler<cef_display_handler_t> display;
static Handler<cef_load_handler_t> loads;
static Handler<cef_request_handler_t> navigation;
static Handler<cef_render_handler_t> render;
static Handler<cef_context_menu_handler_t> menus;
static Handler<cef_jsdialog_handler_t> scripts;
static Handler<cef_dialog_handler_t> dialogs;
static Handler<cef_download_handler_t> downloads;
static Handler<cef_find_handler_t> finds;
static Handler<cef_dev_tools_message_observer_t> observer;

std::string text(const cef_string_t *s) {
  std::string out;
  if (!s || !s->str)
    return out;
  out.reserve(s->length);
  for (size_t i = 0; i < s->length; i++) {
    gunichar c = s->str[i];
    if (c >= 0xd800 && c < 0xdc00 && i + 1 < s->length && s->str[i + 1] >= 0xdc00 &&
        s->str[i + 1] < 0xe000)
      c = 0x10000 + ((c - 0xd800) << 10) + (s->str[++i] - 0xdc00);
    else if (c >= 0xd800 && c < 0xe000)
      c = 0xfffd;
    char buffer[6];
    out.append(buffer, g_unichar_to_utf8(c, buffer));
  }
  return out;
}
std::u16string wide(const std::string &utf8) {
  std::u16string out;
  out.reserve(utf8.size());
  const char *p = utf8.data(), *end = p + utf8.size();
  while (p < end) {
    gunichar c = g_utf8_get_char_validated(p, end - p);
    if (c == (gunichar)-1 || c == (gunichar)-2) {
      out.push_back(0xfffd);
      p++;
      continue;
    }
    if (c >= 0x10000) {
      out.push_back(0xd800 + ((c - 0x10000) >> 10));
      out.push_back(0xdc00 + ((c - 0x10000) & 0x3ff));
    } else
      out.push_back((char16_t)c);
    p = g_utf8_next_char(p);
  }
  return out;
}
std::string userFree(cef_string_userfree_t s) {
  std::string out = text(s);
  if (s && fn_cef_string_userfree_utf16_free)
    fn_cef_string_userfree_utf16_free(s);
  return out;
}
std::string uuid() {
  char *raw = g_uuid_string_random();
  std::string out = raw;
  g_free(raw);
  return out;
}

void after(unsigned milliseconds, std::function<void()> work) {
  auto *boxed = new std::function<void()>(std::move(work));
  g_timeout_add_full(
      G_PRIORITY_DEFAULT, milliseconds,
      [](gpointer data) -> gboolean {
        (*(std::function<void()> *)data)();
        return G_SOURCE_REMOVE;
      },
      boxed, [](gpointer data) { delete (std::function<void()> *)data; });
}
void soon(std::function<void()> work) {
  auto *boxed = new std::function<void()>(std::move(work));
  g_idle_add_full(
      G_PRIORITY_DEFAULT,
      [](gpointer data) -> gboolean {
        (*(std::function<void()> *)data)();
        return G_SOURCE_REMOVE;
      },
      boxed, [](gpointer data) { delete (std::function<void()> *)data; });
}
// Image and socket work never blocks the App. Both pools are bounded.
void offMain(std::function<std::function<void()>()> work) {
  static GThreadPool *pool = g_thread_pool_new(
        [](gpointer data, gpointer) {
          auto *job = (std::function<std::function<void()>()> *)data;
          auto *done = new std::function<void()>((*job)());
          delete job;
          g_main_context_invoke_full(
              nullptr, G_PRIORITY_DEFAULT,
              [](gpointer data) -> gboolean {
                (*(std::function<void()> *)data)();
                return G_SOURCE_REMOVE;
              },
              done, [](gpointer data) { delete (std::function<void()> *)data; });
        },
        nullptr, 2, FALSE, nullptr);
  g_thread_pool_push(pool, new std::function<std::function<void()>()>(std::move(work)), nullptr);
}

static P pageFor(cef_browser_t *b) {
  if (!b)
    return nullptr;
  int identifier = b->get_identifier(b);
  for (auto &page : pages)
    if (page->identifier == identifier)
      return page;
  // Chromium asks for the view's size while the page is still being made.
  if (adopting && (adopting->identifier < 0 || adopting->identifier == identifier))
    return adopting;
  return nullptr;
}

static void detach(const P &page);
static void present(const P &page);
static void fitBrowser();
static P newPage(unsigned anchor, const std::string &url, std::string &error, bool internal);
static void enroll(const P &page);

// Integrate with GLib's main loop. Coalesce redundant deadlines, keeping
// earlier work. There is no periodic timer on a terminal at rest.
static gint64 deadline;
static guint pumpSource;
static bool working, runAgain;
static gboolean pumpWork(gpointer);
static void arm(gint64 due, bool again) {
  if (!started || (deadline && deadline <= due))
    return;
  deadline = due;
  if (pumpSource)
    g_source_remove(pumpSource);
  gint64 now = g_get_monotonic_time();
  guint wait = due > now ? (guint)((due - now + 999) / 1000) : 0;
  // The hidden test window draws from an idle of this priority. A visible
  // window must still lay out and draw between back-to-back Chromium work.
  int priority = again && !testing ? G_PRIORITY_HIGH_IDLE + 25 : G_PRIORITY_HIGH_IDLE;
  pumpSource = wait ? g_timeout_add_full(priority, wait, pumpWork, nullptr, nullptr)
                    : g_idle_add_full(priority, pumpWork, nullptr, nullptr);
}
static gboolean pumpWork(gpointer) {
  pumpSource = 0;
  deadline = 0;
  if (!started)
    return G_SOURCE_REMOVE;
  if (working) {
    runAgain = true;
    return G_SOURCE_REMOVE;
  }
  working = true;
  fn_cef_do_message_loop_work();
  working = false;
  if (runAgain) {
    runAgain = false;
    arm(g_get_monotonic_time(), true);
  }
  return G_SOURCE_REMOVE;
}
// Chromium calls this from any thread.
static void CEF_CALLBACK schedule(cef_browser_process_handler_t *, int64_t delay) {
  gint64 due = g_get_monotonic_time() + CLAMP(delay, 0, 60000) * 1000;
  if (g_main_context_is_owner(g_main_context_default())) {
    if (working && delay <= 0)
      runAgain = true;
    else
      arm(due, false);
    return;
  }
  g_main_context_invoke_full(
      nullptr, G_PRIORITY_HIGH_IDLE,
      [](gpointer data) -> gboolean {
        arm(*(gint64 *)data, false);
        return G_SOURCE_REMOVE;
      },
      new gint64(due), [](gpointer data) { delete (gint64 *)data; });
}
// A sleeping page can defer its wakeup. Bound the interval while a
// command is pending or a page is starting or closing.
static bool assisting;
static int remaining;
static void pumpStep() {
  assisting = false;
  if (!started)
    return;
  if (remaining > 0)
    remaining--;
  bool needed = remaining > 0 || browserQuitting;
  for (auto &p : pages)
    if (p->response || captureBusy(p))
      needed = true;
  arm(g_get_monotonic_time(), false);
  if (needed) {
    assisting = true;
    after(25, pumpStep);
  }
}
void assistPump() {
  remaining = 40;
  if (!assisting)
    pumpStep();
}
void assistCapture() {
  if (!assisting)
    pumpStep();
}

std::vector<P> group(unsigned anchor) {
  std::vector<P> rows;
  for (auto &page : pages)
    if (page->anchor == anchor && !page->forgotten)
      rows.push_back(page);
  return rows;
}
P currentPage(unsigned anchor) {
  auto found = current.find(anchor);
  return found == current.end() ? nullptr : found->second;
}
void pane(unsigned anchor, PaneAction action) {
  if (!browserQuitting && overlay && notifyPane && anchor)
    notifyPane(overlay, anchor, action);
}
void focusTerminal() {
  if (testing || !overlay)
    return;
  GtkWidget *terminal = gtk_overlay_get_child(GTK_OVERLAY(overlay));
  if (terminal)
    gtk_widget_grab_focus(terminal);
}
static void detach(const P &page) {
  if (!page)
    return;
  captureHide(page);
  bool focused = page->attached && paneHasFocus(page->anchor);
  leavePane(page);
  // GTK leaves the keyboard nowhere when its widget goes away.
  if (focused && !switching)
    focusTerminal();
}
static void present(const P &page) {
  if (!page)
    return;
  auto frame = frames.find(page->anchor);
  if (frame == frames.end() || !overlay || !page->host || page->forgotten) {
    detach(page);
    return;
  }
  // The App supplies points from the top left of its view.
  GdkRectangle r = frame->second;
  if (r.width < 120 || r.height - page->stripHeight - kToolbar < 60) {
    detach(page);
    return;
  }
  bool shown = page->attached;
  showPane(page, r);
  if (!shown)
    assistPump();
  if (page->focusWhenShown && !testing)
    focusPane(page, page->address.empty() || page->address == "about:blank");
  page->focusWhenShown = false;
  if (page->markWhenShown) {
    page->markWhenShown = false;
    soon([page] {
      if (page->attached)
        page->perform("annotate");
    });
  }
}
static void fitBrowser() {
  std::vector<P> shown;
  for (auto &entry : current)
    shown.push_back(entry.second);
  for (auto &page : shown)
    present(page);
}
static void applyLayout(const char *arg) {
  frames.clear();
  gchar **parts = g_strsplit(arg, " ", -1);
  for (gchar **part = parts; *part; part++) {
    unsigned anchor, side, zoom, standalone, stripHeight;
    int x, y, w, h;
    if (sscanf(*part, "%u,%d,%d,%d,%d,%u,%u,%u,%u", &anchor, &x, &y, &w, &h, &side, &zoom,
               &standalone, &stripHeight) != 9)
      continue;
    frames[anchor] = GdkRectangle{x, y, w, h};
    if (P p = currentPage(anchor)) {
      p->zoomed = zoom;
      p->standalone = standalone;
      p->stripHeight = CLAMP((int)stripHeight, 36, 66);
      p->side = side;
    }
  }
  g_strfreev(parts);
  fitBrowser();
}
void hidePane(const P &page) {
  if (!page)
    return;
  page->focusWhenShown = false;
  detach(page);
  pane(page->anchor, PaneHide);
  focusTerminal();
}
void refreshTabs(unsigned anchor) {
  if (stripAttached(anchor))
    drawTabs(anchor);
}
void updateBrowserActivity(unsigned anchor) {
  refreshTabs(anchor);
  pane(anchor, PaneActivity);
}
void switchPage(int delta) {
  if (!selected)
    return;
  auto tabs = group(selected->anchor);
  int count = (int)tabs.size();
  if (!count)
    return;
  int i = 0;
  for (int j = 0; j < count; j++)
    if (tabs[j] == selected)
      i = j;
  tabs[(i + delta + count) % count]->activate(true);
}

// Chromium leaves its work thread before the App shuts it down.
static void checkTermination() {}

std::string hostName(const std::string &url) {
  GUri *uri = g_uri_parse(url.c_str(), G_URI_FLAGS_PARSE_RELAXED, nullptr);
  std::string host = uri && g_uri_get_host(uri) ? g_uri_get_host(uri) : "";
  if (uri)
    g_uri_unref(uri);
  return host;
}
std::string tabName(const P &tab) {
  if (!tab->title.empty() && tab->title != "about:blank")
    return tab->title;
  std::string host = hostName(tab->address);
  return host.empty() ? "New Tab" : host;
}
bool webURL(const std::string &url) {
  if (url.empty() || url.size() > 65536 || !g_utf8_validate(url.data(), url.size(), nullptr) ||
      url.find('\\') != std::string::npos)
    return false;
  for (const char *p = url.c_str(); *p; p = g_utf8_next_char(p)) {
    gunichar c = g_utf8_get_char(p);
    if (g_unichar_iscntrl(c) || g_unichar_type(c) == G_UNICODE_FORMAT || c == ' ')
      return false;
  }
  GUri *uri = g_uri_parse(url.c_str(), G_URI_FLAGS_PARSE_RELAXED, nullptr);
  if (!uri)
    return false;
  const char *scheme = g_uri_get_scheme(uri), *host = g_uri_get_host(uri);
  bool ok = host && *host && !g_uri_get_userinfo(uri) && scheme &&
            (!g_ascii_strcasecmp(scheme, "http") || !g_ascii_strcasecmp(scheme, "https"));
  g_uri_unref(uri);
  return ok;
}
static bool prefixed(const std::string &s, const char *prefix) {
  return s.compare(0, strlen(prefix), prefix) == 0;
}
bool webDocument(const std::string &url) {
  return prefixed(url, "https://") || prefixed(url, "http://") || prefixed(url, "blob:https://") ||
         prefixed(url, "blob:http://") || url == "about:blank";
}

// ---- Chromium callbacks -------------------------------------------------

static cef_browser_process_handler_t *CEF_CALLBACK getPump(cef_app_t *) { return lend(pump); }
static cef_life_span_handler_t *CEF_CALLBACK getLife(cef_client_t *) { return lend(life); }
static cef_display_handler_t *CEF_CALLBACK getDisplay(cef_client_t *) { return lend(display); }
static cef_load_handler_t *CEF_CALLBACK getLoads(cef_client_t *) { return lend(loads); }
static cef_request_handler_t *CEF_CALLBACK getNavigation(cef_client_t *) {
  return lend(navigation);
}
static cef_render_handler_t *CEF_CALLBACK getRender(cef_client_t *) { return lend(render); }
static cef_context_menu_handler_t *CEF_CALLBACK getMenus(cef_client_t *) { return lend(menus); }
static cef_jsdialog_handler_t *CEF_CALLBACK getScripts(cef_client_t *) { return lend(scripts); }
static cef_dialog_handler_t *CEF_CALLBACK getDialogs(cef_client_t *) { return lend(dialogs); }
static cef_download_handler_t *CEF_CALLBACK getDownloads(cef_client_t *) {
  return lend(downloads);
}
static cef_find_handler_t *CEF_CALLBACK getFinds(cef_client_t *) { return lend(finds); }

static void windowless(cef_window_info_t *info, int width, int height) {
  info->windowless_rendering_enabled = 1;
  info->shared_texture_enabled = 0;
  info->external_begin_frame_enabled = 0;
  info->parent_window = 0;
  info->window = 0;
  info->runtime_style = CEF_RUNTIME_STYLE_ALLOY;
  info->bounds = cef_rect_t{0, 0, width, height};
}

// A link may open a tab in its own pane. It never opens a window.
static int CEF_CALLBACK beforePopup(cef_life_span_handler_t *, cef_browser_t *browser,
                                    cef_frame_t *frame, int, const cef_string_t *target,
                                    const cef_string_t *, cef_window_open_disposition_t,
                                    int gesture, const cef_popup_features_t *,
                                    cef_window_info_t *info, cef_client_t **,
                                    cef_browser_settings_t *settings, cef_dictionary_value_t **,
                                    int *) {
  Ref a{browser}, b{frame};
  P opener = pageFor(browser);
  std::string url = text(target);
  if (browserQuitting || !opener || opener->forgotten || opener->tools || !gesture ||
      pages.size() >= kMaxPages ||
      !(url.empty() || webURL(url) || url == "about:blank" || prefixed(url, "blob:")))
    return 1;
  windowless(info, opener->width, opener->height);
  settings->windowless_frame_rate = paneRefresh();
  settings->background_color = 0xffffffff;
  return 0;
}
static void CEF_CALLBACK beforeTools(cef_life_span_handler_t *, cef_browser_t *browser,
                                     cef_window_info_t *info, cef_client_t **out,
                                     cef_browser_settings_t *settings, cef_dictionary_value_t **,
                                     int *useDefault) {
  Ref a{browser};
  P source = pageFor(browser);
  windowless(info, source ? source->width : kDefaultWidth, source ? source->height : 600);
  settings->windowless_frame_rate = paneRefresh();
  settings->background_color = 0xffffffff;
  if (out && *out != &client.value) {
    releaseCEF(*out);
    *out = lend(client);
  }
  if (useDefault)
    *useDefault = 0;
  toolsFor = source ? source->number : 0;
}
static void adopt(const P &page, cef_browser_t *browser) {
  page->browser = browser;
  page->identifier = browser->get_identifier(browser);
  page->host = browser->get_host(browser);
}
static void CEF_CALLBACK afterCreated(cef_life_span_handler_t *, cef_browser_t *browser) {
  if (adopting && adopting->identifier < 0) {
    adopt(adopting, browser);
    return;
  }
  cef_browser_host_t *host = browser->get_host(browser);
  int source = host ? host->get_opener_identifier(host) : 0;
  P opener;
  bool tools = false;
  for (auto &p : pages)
    if (source && p->identifier == source)
      opener = p;
  if (!opener && toolsFor) {
    for (auto &p : pages)
      if (p->number == toolsFor)
        opener = p;
    tools = true;
  }
  toolsFor = 0;
  if (!host || !opener || opener->forgotten || browserQuitting || pages.size() >= kMaxPages) {
    if (host)
      host->close_browser(host, 1);
    releaseCEF(host);
    releaseCEF(browser);
    return;
  }
  P page = std::make_shared<Page>();
  page->browser = browser;
  page->identifier = browser->get_identifier(browser);
  page->host = host;
  page->number = ++nextNumber;
  page->anchor = opener->anchor;
  page->tools = tools;
  page->width = opener->width;
  page->height = opener->height;
  page->scale = opener->scale;
  if (tools)
    page->title = "Developer Tools";
  enroll(page);
  // Leave Chromium's creation of the page before showing it.
  std::weak_ptr<Page> from = opener;
  soon([page, from] {
    P opener = from.lock();
    if (opener && page->host && currentPage(opener->anchor) == opener && opener->attached)
      page->activate(paneHasFocus(opener->anchor));
  });
}
static void CEF_CALLBACK beforeClose(cef_life_span_handler_t *, cef_browser_t *browser) {
  P page = pageFor(browser);
  releaseCEF(browser);
  if (!page || page == adopting)
    return;
  unsigned key = page->anchor;
  bool front = currentPage(key) == page;
  auto tabs = group(key);
  int i = 0;
  for (size_t j = 0; j < tabs.size(); j++)
    if (tabs[j] == page)
      i = (int)j;
  bool focused = front && page->attached && paneHasFocus(key);
  if (!browserQuitting)
    rememberTab(page);
  captureRevoke(page);
  closeScriptDialog(page);
  switching = front && tabs.size() > 1 && !page->forgotten && !browserQuitting;
  detach(page);
  switching = false;
  page->cancel("The page closed");
  pages.erase(std::remove(pages.begin(), pages.end(), page), pages.end());
  if (selected == page)
    selected = nullptr;
  if (front)
    current.erase(key);
  releaseCEF(page->observer);
  page->observer = nullptr;
  releaseCEF(page->host);
  page->host = nullptr;
  releaseCEF(page->browser);
  page->browser = nullptr;
  if (!page->forgotten && !browserQuitting) {
    if (front && tabs.size() > 1) {
      P next = tabs[i + 1 < (int)tabs.size() ? i + 1 : i - 1];
      next->side = page->side;
      next->zoomed = page->zoomed;
      next->standalone = page->standalone;
      next->stripHeight = page->stripHeight;
      next->focusWhenShown = focused;
      current[key] = next;
      if (!selected)
        selected = next;
      present(next);
      pane(next->anchor, PaneTitle);
    }
    if (tabs.size() == 1) {
      removePane(key);
      if (focused)
        focusTerminal();
      pane(key, PaneClosed);
    }
  } else if (group(key).empty())
    removePane(key);
  refreshTabs(key);
  checkTermination();
}

static void CEF_CALLBACK titleChanged(cef_display_handler_t *, cef_browser_t *browser,
                                      const cef_string_t *title) {
  P page = pageFor(browser);
  releaseCEF(browser);
  if (!page)
    return;
  std::string value = text(title);
  if (g_utf8_strlen(value.c_str(), -1) > 100)
    value.resize(g_utf8_offset_to_pointer(value.c_str(), 100) - value.c_str());
  page->title = value;
  refreshTabs(page->anchor);
  if (currentPage(page->anchor) == page)
    pane(page->anchor, PaneTitle);
}
static void CEF_CALLBACK addressChanged(cef_display_handler_t *, cef_browser_t *browser,
                                        cef_frame_t *frame, const cef_string_t *url) {
  Ref a{browser}, b{frame};
  if (!frame->is_main(frame))
    return;
  P page = pageFor(browser);
  if (!page)
    return;
  page->picked = 0;
  page->address = text(url);
  if (!webDocument(page->address)) {
    page->console.clear();
    page->network.clear();
    if (page->response)
      page->cancel("Page changed to a Chromium or extension screen");
  }
  refreshTabs(page->anchor);
  syncToolbar(page);
}
static const char *cursorName(cef_cursor_type_t type) {
  switch (type) {
    case CT_CROSS: return "crosshair";
    case CT_HAND: return "pointer";
    case CT_IBEAM: return "text";
    case CT_WAIT: return "wait";
    case CT_HELP: return "help";
    case CT_EASTRESIZE: return "e-resize";
    case CT_NORTHRESIZE: return "n-resize";
    case CT_NORTHEASTRESIZE: return "ne-resize";
    case CT_NORTHWESTRESIZE: return "nw-resize";
    case CT_SOUTHRESIZE: return "s-resize";
    case CT_SOUTHEASTRESIZE: return "se-resize";
    case CT_SOUTHWESTRESIZE: return "sw-resize";
    case CT_WESTRESIZE: return "w-resize";
    case CT_NORTHSOUTHRESIZE: return "ns-resize";
    case CT_EASTWESTRESIZE: return "ew-resize";
    case CT_NORTHEASTSOUTHWESTRESIZE: return "nesw-resize";
    case CT_NORTHWESTSOUTHEASTRESIZE: return "nwse-resize";
    case CT_COLUMNRESIZE: return "col-resize";
    case CT_ROWRESIZE: return "row-resize";
    case CT_MOVE: return "move";
    case CT_VERTICALTEXT: return "vertical-text";
    case CT_CELL: return "cell";
    case CT_CONTEXTMENU: return "context-menu";
    case CT_ALIAS: return "alias";
    case CT_PROGRESS: return "progress";
    case CT_NODROP: return "no-drop";
    case CT_COPY: return "copy";
    case CT_NONE: return "none";
    case CT_NOTALLOWED: return "not-allowed";
    case CT_ZOOMIN: return "zoom-in";
    case CT_ZOOMOUT: return "zoom-out";
    case CT_GRAB: return "grab";
    case CT_GRABBING: return "grabbing";
    case CT_MIDDLEPANNING:
    case CT_EASTPANNING:
    case CT_NORTHPANNING:
    case CT_NORTHEASTPANNING:
    case CT_NORTHWESTPANNING:
    case CT_SOUTHPANNING:
    case CT_SOUTHEASTPANNING:
    case CT_SOUTHWESTPANNING:
    case CT_WESTPANNING: return "all-scroll";
    default: return "default";
  }
}
static int CEF_CALLBACK cursorChanged(cef_display_handler_t *, cef_browser_t *browser,
                                      cef_cursor_handle_t, cef_cursor_type_t type,
                                      const cef_cursor_info_t *) {
  P page = pageFor(browser);
  releaseCEF(browser);
  if (page) {
    page->cursor = cursorName(type);
    setPageCursor(page);
  }
  return 1;
}
static int CEF_CALLBACK tooltipChanged(cef_display_handler_t *, cef_browser_t *browser,
                                       cef_string_t *tip) {
  P page = pageFor(browser);
  releaseCEF(browser);
  if (page) {
    page->tooltip = text(tip).substr(0, 1024);
    setPageTooltip(page);
  }
  return 1;
}

static void CEF_CALLBACK loadingChanged(cef_load_handler_t *, cef_browser_t *browser, int loading,
                                        int back, int forward) {
  P page = pageFor(browser);
  releaseCEF(browser);
  if (!page)
    return;
  page->loading = loading;
  page->back = back;
  page->forward = forward;
  if (loading && !page->status.empty()) {
    page->status.clear();
    redrawPage(page);
  }
  syncToolbar(page);
}
// Off-screen pages have no built-in error screen. Say why nothing loaded.
static void CEF_CALLBACK loadFailed(cef_load_handler_t *, cef_browser_t *browser,
                                    cef_frame_t *frame, cef_errorcode_t code,
                                    const cef_string_t *reason, const cef_string_t *url) {
  Ref a{browser}, b{frame};
  P page = pageFor(browser);
  if (!page || !frame->is_main(frame) || code == ERR_ABORTED)
    return;
  std::string why = text(reason);
  page->status = "This page could not be loaded\n" + text(url).substr(0, 256) + "\n" +
                 (why.empty() ? "Error " + std::to_string((int)code) : why.substr(0, 256));
  redrawPage(page);
}

static int CEF_CALLBACK beforeBrowse(cef_request_handler_t *, cef_browser_t *browser,
                                     cef_frame_t *frame, cef_request_t *request, int gesture,
                                     int redirect) {
  Ref a{browser}, b{frame}, c{request};
  P page = pageFor(browser);
  if (!frame->is_main(frame))
    return 0;
  std::string url = userFree(request->get_url(request));
  // A page may not turn a web link into a local file or command.
  bool internal = prefixed(url, "chrome://");
  bool inspector = prefixed(url, "devtools://") && (page ? page->tools : toolsFor != 0);
  bool fromChrome = page && prefixed(page->address, "chrome://");
  bool typed = page && page->internal;
  if (page && !redirect)
    page->internal = false;
  return !(webURL(url) || url == "about:blank" || prefixed(url, "blob:") || inspector ||
           (internal && (gesture || fromChrome || typed)));
}
// A modified click asks for another tab. Keep it in this pane.
static int CEF_CALLBACK openFromTab(cef_request_handler_t *, cef_browser_t *browser,
                                    cef_frame_t *frame, const cef_string_t *target,
                                    cef_window_open_disposition_t disposition, int gesture) {
  Ref a{browser}, b{frame};
  P source = pageFor(browser);
  std::string url = text(target);
  if (!source || source->forgotten || !gesture || !webURL(url))
    return 1;
  bool front = disposition != CEF_WOD_NEW_BACKGROUND_TAB;
  std::weak_ptr<Page> from = source;
  soon([from, url, front] {
    P source = from.lock();
    if (!source || !source->host || source->forgotten || browserQuitting)
      return;
    std::string error;
    P tab = newPage(source->anchor, url, error, false);
    if (!tab)
      browserNotice(source, error);
    else if (front && currentPage(source->anchor) == source && source->attached)
      tab->activate(true);
  });
  return 1;
}
static void CEF_CALLBACK processEnded(cef_request_handler_t *, cef_browser_t *browser,
                                      cef_termination_status_t, int, const cef_string_t *) {
  P page = pageFor(browser);
  releaseCEF(browser);
  if (!page)
    return;
  page->status = "This page stopped working\nReload to try again";
  page->cancel("The page's process ended. Reload the page.");
  redrawPage(page);
}

static void CEF_CALLBACK viewRect(cef_render_handler_t *, cef_browser_t *browser,
                                  cef_rect_t *rect) {
  P page = pageFor(browser);
  releaseCEF(browser);
  *rect = cef_rect_t{0, 0, MAX(1, page ? page->width : kDefaultWidth),
                     MAX(1, page ? page->height : 600)};
}
static int CEF_CALLBACK screenInfo(cef_render_handler_t *, cef_browser_t *browser,
                                   cef_screen_info_t *info) {
  P page = pageFor(browser);
  releaseCEF(browser);
  info->device_scale_factor = (float)(page ? page->scale : paneScale());
  info->depth = 24;
  info->depth_per_component = 8;
  info->is_monochrome = 0;
  info->rect = cef_rect_t{0, 0, MAX(1, page ? page->width : kDefaultWidth),
                          MAX(1, page ? page->height : 600)};
  info->available_rect = info->rect;
  return 1;
}
static void CEF_CALLBACK popupShow(cef_render_handler_t *, cef_browser_t *browser, int show) {
  P page = pageFor(browser);
  releaseCEF(browser);
  if (!page)
    return;
  page->popupShown = show;
  if (!show)
    g_clear_object(&page->popup);
  redrawPage(page);
}
static void CEF_CALLBACK popupSize(cef_render_handler_t *, cef_browser_t *browser,
                                   const cef_rect_t *rect) {
  P page = pageFor(browser);
  releaseCEF(browser);
  if (page)
    page->popupRect = *rect;
}
// Chromium owns the buffer during the call only. One copy becomes the
// texture GTK uploads. A page that is not shown keeps no pixels.
static void CEF_CALLBACK paint(cef_render_handler_t *, cef_browser_t *browser,
                               cef_paint_element_type_t type, size_t, cef_rect_t const *,
                               const void *buffer, int width, int height) {
  P page = pageFor(browser);
  releaseCEF(browser);
  if (!page || !page->attached || width < 1 || height < 1 || width > 16384 || height > 16384)
    return;
  gsize length = (gsize)width * height * 4;
  GBytes *bytes = g_bytes_new(buffer, length);
  GdkTexture *texture = gdk_memory_texture_new(width, height, GDK_MEMORY_B8G8R8A8_PREMULTIPLIED,
                                               bytes, (gsize)width * 4);
  if (type == PET_POPUP) {
    g_clear_object(&page->popup);
    page->popup = texture;
    g_bytes_unref(bytes);
  } else {
    g_clear_object(&page->texture);
    g_clear_pointer(&page->pixels, g_bytes_unref);
    page->texture = texture;
    page->pixels = bytes;
    page->pixelWidth = width;
    page->pixelHeight = height;
    page->painted++;
    capturePainted(page);
  }
  redrawPage(page);
}
static void CEF_CALLBACK compositionRange(cef_render_handler_t *, cef_browser_t *browser,
                                          const cef_range_t *, size_t count,
                                          cef_rect_t const *bounds) {
  P page = pageFor(browser);
  releaseCEF(browser);
  if (page && count) {
    page->caret = bounds[count - 1];
    imeRange(page);
  }
}
static void CEF_CALLBACK selectionChanged(cef_render_handler_t *, cef_browser_t *browser,
                                          const cef_string_t *chosen, const cef_range_t *) {
  P page = pageFor(browser);
  releaseCEF(browser);
  if (page)
    page->selection = chosen && chosen->length <= 1024 * 1024 ? text(chosen) : "";
}
static int CEF_CALLBACK noDrag(cef_render_handler_t *, cef_browser_t *browser,
                               cef_drag_data_t *data, cef_drag_operations_mask_t, int, int) {
  releaseCEF(browser);
  releaseCEF(data);
  return 0;
}

enum { MenuInspect = MENU_ID_USER_FIRST + 1, MenuOpenTab, MenuCopyLink };
static void CEF_CALLBACK beforeMenu(cef_context_menu_handler_t *, cef_browser_t *browser,
                                    cef_frame_t *frame, cef_context_menu_params_t *params,
                                    cef_menu_model_t *model) {
  Ref a{browser}, b{frame}, c{params}, d{model};
  P page = pageFor(browser);
  model->remove(model, MENU_ID_PRINT);
  model->remove(model, MENU_ID_VIEW_SOURCE);
  // Drop a separator the removed items left at the end.
  while (model->get_count(model) &&
         model->get_type_at(model, model->get_count(model) - 1) == MENUITEMTYPE_SEPARATOR)
    model->remove_at(model, model->get_count(model) - 1);
  std::string link = userFree(params->get_unfiltered_link_url(params));
  if (page && !page->tools && webURL(link)) {
    model->add_separator(model);
    model->add_item(model, MenuOpenTab, Wide("Open Link in New Tab"));
    model->add_item(model, MenuCopyLink, Wide("Copy Link Address"));
  }
  if (page && !page->tools) {
    model->add_separator(model);
    model->add_item(model, MenuInspect, Wide("Inspect"));
  }
}
static int CEF_CALLBACK runMenu(cef_context_menu_handler_t *, cef_browser_t *browser,
                                cef_frame_t *frame, cef_context_menu_params_t *params,
                                cef_menu_model_t *model,
                                cef_run_context_menu_callback_t *callback) {
  Ref a{browser}, b{frame}, c{params}, d{model}, e{callback};
  P page = pageFor(browser);
  if (!page || !page->attached || testing) {
    callback->cancel(callback);
    return 1;
  }
  showContextMenu(page, params, model, callback);
  return 1;
}
static int CEF_CALLBACK menuCommand(cef_context_menu_handler_t *, cef_browser_t *browser,
                                    cef_frame_t *frame, cef_context_menu_params_t *params,
                                    int command, cef_event_flags_t) {
  Ref a{browser}, b{frame}, c{params};
  P page = pageFor(browser);
  if (!page)
    return 0;
  if (command == MenuInspect) {
    soon([page] { page->inspect(); });
    return 1;
  }
  std::string link = userFree(params->get_unfiltered_link_url(params));
  if (command == MenuCopyLink) {
    if (webURL(link) && !testing)
      gdk_clipboard_set_text(gdk_display_get_clipboard(gdk_display_get_default()), link.c_str());
    return 1;
  }
  if (command == MenuOpenTab) {
    soon([page, link] {
      std::string error;
      P tab = page->host && !page->forgotten ? newPage(page->anchor, link, error, false) : nullptr;
      if (tab && currentPage(page->anchor) == page && page->attached)
        tab->activate(true);
    });
    return 1;
  }
  // Without a display of its own Chromium keeps a private clipboard.
  if (bridged && (command == MENU_ID_COPY || command == MENU_ID_CUT))
    exportSelection(page);
  if (bridged && command == MENU_ID_PASTE) {
    pasteClipboard(page);
    return 1;
  }
  return 0;
}

static int CEF_CALLBACK scriptDialog(cef_jsdialog_handler_t *, cef_browser_t *browser,
                                     const cef_string_t *, cef_jsdialog_type_t type,
                                     const cef_string_t *message, const cef_string_t *value,
                                     cef_jsdialog_callback_t *callback, int *suppress) {
  Ref a{browser}, b{callback};
  P page = pageFor(browser);
  // A page that is not shown cannot hold its agent behind a dialog.
  if (!page || !page->attached || testing) {
    *suppress = 1;
    return 0;
  }
  showScriptDialog(page, type, text(message).substr(0, 4096), text(value).substr(0, 4096),
                   callback);
  return 1;
}
static int CEF_CALLBACK unloadDialog(cef_jsdialog_handler_t *, cef_browser_t *browser,
                                     const cef_string_t *, int reload,
                                     cef_jsdialog_callback_t *callback) {
  Ref a{browser}, b{callback};
  P page = pageFor(browser);
  if (!page || !page->attached || testing || page->forgotten || browserQuitting) {
    callback->cont(callback, 1, nullptr);
    return 1;
  }
  showScriptDialog(page, 3 + (reload ? 1 : 0), "", "", callback);
  return 1;
}
static void CEF_CALLBACK resetDialogs(cef_jsdialog_handler_t *, cef_browser_t *browser) {
  P page = pageFor(browser);
  releaseCEF(browser);
  if (page)
    closeScriptDialog(page);
}
static int CEF_CALLBACK fileDialog(cef_dialog_handler_t *, cef_browser_t *browser,
                                   cef_file_dialog_mode_t mode, const cef_string_t *title,
                                   const cef_string_t *path, cef_string_list_t,
                                   cef_string_list_t, cef_string_list_t,
                                   cef_file_dialog_callback_t *callback) {
  Ref a{browser}, b{callback};
  P page = pageFor(browser);
  if (!page || !page->attached || testing) {
    callback->cancel(callback);
    return 1;
  }
  showFileDialog(page, mode, text(title), text(path), callback);
  return 1;
}
cef_string_list_t stringList(const std::vector<std::string> &values) {
  cef_string_list_t list = fn_cef_string_list_alloc();
  for (auto &value : values)
    fn_cef_string_list_append(list, Wide(value));
  return list;
}
void freeStringList(cef_string_list_t list) { fn_cef_string_list_free(list); }

// The user chooses where each download goes. Tests never write one.
static int CEF_CALLBACK canDownload(cef_download_handler_t *, cef_browser_t *browser,
                                    const cef_string_t *, const cef_string_t *) {
  P page = pageFor(browser);
  releaseCEF(browser);
  return page && page->attached && !testing;
}
static int CEF_CALLBACK beforeDownload(cef_download_handler_t *, cef_browser_t *browser,
                                       cef_download_item_t *item, const cef_string_t *,
                                       cef_before_download_callback_t *callback) {
  Ref a{browser}, b{item}, c{callback};
  callback->cont(callback, nullptr, 1);
  return 1;
}
static void CEF_CALLBACK downloadUpdated(cef_download_handler_t *, cef_browser_t *browser,
                                         cef_download_item_t *item,
                                         cef_download_item_callback_t *callback) {
  releaseCEF(browser);
  releaseCEF(item);
  releaseCEF(callback);
}
static void CEF_CALLBACK findResult(cef_find_handler_t *, cef_browser_t *browser, int, int count,
                                    const cef_rect_t *, int ordinal, int) {
  P page = pageFor(browser);
  releaseCEF(browser);
  if (page) {
    page->found = count;
    page->foundAt = ordinal;
    syncToolbar(page);
  }
}

static void CEF_CALLBACK methodResult(cef_dev_tools_message_observer_t *, cef_browser_t *browser,
                                      int serial, int success, const void *bytes, size_t length) {
  P page = pageFor(browser);
  releaseCEF(browser);
  if (!page || !page->pending || serial != page->serial)
    return;
  if (length > 32 * 1024 * 1024) {
    page->cancel("Chromium response too large");
    return;
  }
  Json value = Json::object();
  if (length && (!Json::parse((const char *)bytes, length, value) || !value.isObject())) {
    page->cancel("Malformed Chromium response");
    return;
  }
  std::string error;
  if (!success)
    error = value["message"].isString() && !value["message"].str().empty()
                ? value["message"].str()
                : "Chromium command failed";
  page->received(value, error);
}
// Let Chromium split the envelope. Avoid parsing network data, script
// sources and other traffic that won't be shown by the console or log.
static void CEF_CALLBACK devToolsEvent(cef_dev_tools_message_observer_t *, cef_browser_t *browser,
                                       const cef_string_t *method, const void *bytes,
                                       size_t length) {
  P page = pageFor(browser);
  releaseCEF(browser);
  if (!page || page->forgotten || length > 256 * 1024 || !webDocument(page->address))
    return;
  std::string event = text(method);
  if (event != "Overlay.inspectNodeRequested" && event != "Overlay.inspectModeCanceled" &&
      event != "Runtime.consoleAPICalled" && event != "Runtime.exceptionThrown" &&
      event != "Network.responseReceived" && event != "Network.loadingFailed")
    return;
  Json info;
  if (Json::parse((const char *)bytes, length, info) && info.isObject())
    page->observe(event, info);
}

// ---- Starting Chromium --------------------------------------------------

static std::string libraryFolder() {
  Dl_info info;
  if (!dladdr((void *)&libraryFolder, &info) || !info.dli_fname)
    return "";
  char *real = realpath(info.dli_fname, nullptr);
  if (!real)
    return "";
  char *folder = g_path_get_dirname(real);
  std::string out = folder;
  g_free(folder);
  free(real);
  return out;
}
static std::string variable(const char *name) {
  const char *value = g_getenv(name);
  return value && g_path_is_absolute(value) ? value : "";
}
std::string dataFolder() {
  if (isolatedProfile)
    return variable("MOONSHIP_RUNTIME_DIR");
  std::string data = variable("XDG_DATA_HOME"), home = variable("HOME");
  if (data.empty() && !home.empty())
    data = home + "/.local/share";
  return data.empty() ? "" : data + "/moonship";
}
// Chromium ends the whole App when its sandbox cannot start. Ask the
// kernel first, the way Chromium will, and report a plain error instead.
static bool namespaces() {
  pid_t child = fork();
  if (child < 0)
    return false;
  if (!child) {
    if (unshare(CLONE_NEWUSER))
      _exit(1);
    _exit(unshare(CLONE_NEWNET | CLONE_NEWPID) ? 2 : 0);
  }
  int status = 0;
  pid_t waited;
  do {
    waited = waitpid(child, &status, 0);
  } while (waited < 0 && errno == EINTR);
  return waited == child && WIFEXITED(status) && WEXITSTATUS(status) == 0;
}
static std::string language(const std::string &locales, std::string &accept) {
  accept = "en-US,en";
  if (isolatedProfile)
    return "en-US";
  for (const char *const *names = g_get_language_names(); names && *names; names++) {
    std::string name = *names;
    size_t cut = name.find_first_of(".@");
    if (cut != std::string::npos)
      name.resize(cut);
    if (name.size() < 2 || name == "C" || name == "POSIX")
      continue;
    std::replace(name.begin(), name.end(), '_', '-');
    for (std::string candidate : {name, name.substr(0, name.find('-'))})
      if (g_file_test((locales + "/" + candidate + ".pak").c_str(), G_FILE_TEST_IS_REGULAR)) {
        if (candidate != "en-US")
          accept = name + "," + name.substr(0, name.find('-')) + ",en-US,en";
        return candidate;
      }
  }
  return "en-US";
}

// Extension management needs Chrome's own UI. Keep those windows in this
// profile but outside the page registry, the CDP observer and agent commands.
static Handler<cef_client_t> adminClient;
static Handler<cef_life_span_handler_t> adminLife;
static std::map<int, cef_browser_t *> admin;
static void CEF_CALLBACK adminCreated(cef_life_span_handler_t *, cef_browser_t *browser) {
  admin.emplace(browser->get_identifier(browser), browser);
}
static void CEF_CALLBACK adminClosed(cef_life_span_handler_t *, cef_browser_t *browser) {
  auto it = admin.find(browser->get_identifier(browser));
  if (it != admin.end()) {
    releaseCEF(it->second);
    admin.erase(it);
  }
  releaseCEF(browser);
}
static cef_life_span_handler_t *CEF_CALLBACK getAdminLife(cef_client_t *) {
  return lend(adminLife);
}
static void closeAdmin() {
  std::vector<cef_browser_host_t *> hosts;
  for (auto &[_, b] : admin)
    if (auto *host = b->get_host(b))
      hosts.push_back(host);
  for (auto *host : hosts) {
    host->close_browser(host, 1);
    releaseCEF(host);
  }
}
static void extensions(bool manage) {
  if (browserQuitting || (isolatedProfile && !g_getenv("MOONSHIP_TEST_BROWSER_WINDOWS")))
    return;
  if (bridged || admin.size() >= 8) {
    if (!testing)
      noticeSheet("Chromium needs a window", "Check the display or close an extension window.");
    return;
  }
  cef_window_info_t info = {};
  info.size = sizeof(info);
  info.bounds = cef_rect_t{0, 0, 970, 700};
  info.runtime_style = CEF_RUNTIME_STYLE_CHROME;
  cef_browser_settings_t settings = {};
  settings.size = sizeof(settings);
  Wide url(manage ? "chrome://extensions/" : "https://chromewebstore.google.com/");
  auto *b = fn_cef_browser_host_create_browser_sync(&info, lend(adminClient), url, &settings,
                                                    nullptr, nullptr);
  if (!b && !testing)
    noticeSheet("Could not open Chromium", "The extension window could not be created.");
  releaseCEF(b);
  assistPump();
}

static std::string startChromium() {
  if (started)
    return "";
  if (library || failed)
    return "Chromium failed to start. Restart Moonship.";
  std::string folder = libraryFolder();
  if (folder.empty())
    return "Cannot locate the Chromium host";
  std::string root = dataFolder();
  if (root.empty())
    return isolatedProfile ? "Tests require a private runtime directory" : "Missing home directory";
  root += "/Chromium";
  std::string helper = folder + "/moonship-helper";
  if (access(helper.c_str(), X_OK))
    return "The Chromium helper is missing. Reinstall Moonship.";
  if (!namespaces()) {
    failed = true;
    return "Chromium needs unprivileged user namespaces for its sandbox, and this system "
           "does not allow them. Moonship never runs web pages without the sandbox.";
  }
  if (g_mkdir_with_parents(root.c_str(), 0700))
    return "Cannot create the browser profile";
  library = dlopen((folder + "/libcef.so").c_str(), RTLD_LOCAL | RTLD_LAZY);
  if (!library)
    return dlerror();
#define LOAD(name)                                                                                 \
  if (!(fn_##name = (__typeof__(fn_##name))dlsym(library, #name)))                                 \
  return "Missing CEF export " #name
  LOAD(cef_api_hash);
  const char *hash = fn_cef_api_hash(CEF_API_VERSION, 0);
  if (!hash || strcmp(hash, CEF_API_HASH_PLATFORM))
    return "Incompatible Chromium framework";
  LOAD(cef_initialize);
  LOAD(cef_shutdown);
  LOAD(cef_do_message_loop_work);
  LOAD(cef_browser_host_create_browser_sync);
  LOAD(cef_string_userfree_utf16_free);
  LOAD(cef_string_list_alloc);
  LOAD(cef_string_list_append);
  LOAD(cef_string_list_free);
#undef LOAD

  init(application);
  init(pump);
  init(client);
  init(adminClient);
  init(adminLife);
  adminClient.value.get_life_span_handler = getAdminLife;
  adminLife.value.on_after_created = adminCreated;
  adminLife.value.on_before_close = adminClosed;
  init(life);
  init(display);
  init(loads);
  init(navigation);
  init(render);
  init(menus);
  init(scripts);
  init(dialogs);
  init(downloads);
  init(finds);
  init(observer);
  application.value.get_browser_process_handler = getPump;
  pump.value.on_schedule_message_pump_work = schedule;
  client.value.get_life_span_handler = getLife;
  client.value.get_display_handler = getDisplay;
  client.value.get_load_handler = getLoads;
  client.value.get_request_handler = getNavigation;
  client.value.get_render_handler = getRender;
  client.value.get_context_menu_handler = getMenus;
  client.value.get_jsdialog_handler = getScripts;
  client.value.get_dialog_handler = getDialogs;
  client.value.get_download_handler = getDownloads;
  client.value.get_find_handler = getFinds;
  life.value.on_before_popup = beforePopup;
  life.value.on_before_dev_tools_popup = beforeTools;
  life.value.on_after_created = afterCreated;
  life.value.on_before_close = beforeClose;
  display.value.on_title_change = titleChanged;
  display.value.on_address_change = addressChanged;
  display.value.on_cursor_change = cursorChanged;
  display.value.on_tooltip = tooltipChanged;
  loads.value.on_loading_state_change = loadingChanged;
  loads.value.on_load_error = loadFailed;
  navigation.value.on_before_browse = beforeBrowse;
  navigation.value.on_open_urlfrom_tab = openFromTab;
  navigation.value.on_render_process_terminated = processEnded;
  render.value.get_view_rect = viewRect;
  render.value.get_screen_info = screenInfo;
  render.value.on_popup_show = popupShow;
  render.value.on_popup_size = popupSize;
  render.value.on_paint = paint;
  render.value.on_ime_composition_range_changed = compositionRange;
  render.value.on_text_selection_changed = selectionChanged;
  render.value.start_dragging = noDrag;
  menus.value.on_before_context_menu = beforeMenu;
  menus.value.run_context_menu = runMenu;
  menus.value.on_context_menu_command = menuCommand;
  scripts.value.on_jsdialog = scriptDialog;
  scripts.value.on_before_unload_dialog = unloadDialog;
  scripts.value.on_reset_dialog_state = resetDialogs;
  dialogs.value.on_file_dialog = fileDialog;
  downloads.value.can_download = canDownload;
  downloads.value.on_before_download = beforeDownload;
  downloads.value.on_download_updated = downloadUpdated;
  finds.value.on_find_result = findResult;
  observer.value.on_dev_tools_method_result = methodResult;
  observer.value.on_dev_tools_event = devToolsEvent;

  // On X11 Chromium shares the selection through its own connection. On
  // Wayland use its native display too. Only headless mode needs a clipboard bridge.
  std::string ozone = g_getenv("WAYLAND_DISPLAY") ? "wayland" : "headless";
#ifdef GDK_WINDOWING_X11
  if (GDK_IS_X11_DISPLAY(gdk_display_get_default()))
    ozone = "x11";
#endif
  const char *forced = g_getenv("MOONSHIP_BROWSER_OZONE");
  if (forced && (!strcmp(forced, "x11") || !strcmp(forced, "headless")))
    ozone = forced;
  bridged = ozone == "headless";
  std::string platform = "--ozone-platform=" + ozone;
  char *exe = realpath("/proc/self/exe", nullptr);
  // Never the App's own arguments. Chromium must load the toolkit the App
  // already uses. Both test modes use a private profile and no key ring.
  char *args[] = {exe ? exe : (char *)"moonship",
                  (char *)"--no-first-run",
                  (char *)"--no-default-browser-check",
                  (char *)"--disable-background-networking",
                  (char *)"--gtk-version=4",
                  (char *)platform.c_str(),
                  (char *)"--password-store=basic",
                  (char *)"--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
                  nullptr};
  cef_main_args_t argv = {isolatedProfile ? 8 : 6, args};
  cef_settings_t options = {};
  options.size = sizeof(options);
  options.no_sandbox = 0;
  options.external_message_pump = 1;
  options.windowless_rendering_enabled = 1;
  options.remote_debugging_port = 0;
  options.disable_signal_handlers = 1;
  options.log_severity = LOGSEVERITY_WARNING;
  options.background_color = 0xffffffff;
  std::string locales = folder + "/locales", accept;
  Wide rootPath(root), cachePath(root + "/Default"), helperPath(helper), resources(folder),
      localesPath(locales), log(root + "/chromium.log"), locale(language(locales, accept)),
      languages(accept);
  options.root_cache_path = rootPath.s;
  options.cache_path = cachePath.s;
  options.browser_subprocess_path = helperPath.s;
  options.resources_dir_path = resources.s;
  options.locales_dir_path = localesPath.s;
  options.log_file = log.s;
  options.locale = locale.s;
  options.accept_language_list = languages.s;
  started = fn_cef_initialize(&argv, &options, lend(application), nullptr);
  free(exe);
  if (!started)
    failed = true;
  return started ? "" : "Chromium initialization failed";
}

static void observePage(const P &page) {
  if (page->host && !page->observer)
    page->observer = page->host->add_dev_tools_message_observer(page->host, lend(observer));
}
static void enroll(const P &page) {
  pages.push_back(page);
  // A page starts asleep. Showing it or driving it wakes it.
  page->host->was_hidden(page->host, 1);
  assistPump();
  if (group(page->anchor).size() == 1)
    pane(page->anchor, PaneRegister);
  page->ensureObserver();
  if (!page->tools)
    page->startObserving();
  refreshTabs(page->anchor);
}
static P newPage(unsigned anchor, const std::string &url, std::string &error, bool internal) {
  if (browserQuitting) {
    error = "Moonship is closing";
    return nullptr;
  }
  if (!webURL(url) && url != "about:blank" && !internal) {
    error = "Expected an HTTP or HTTPS URL";
    return nullptr;
  }
  if (pages.size() >= kMaxPages) {
    error = "Too many browser tabs are open. Close one first.";
    return nullptr;
  }
  error = startChromium();
  if (!error.empty())
    return nullptr;
  P page = std::make_shared<Page>();
  page->anchor = anchor;
  page->address = url;
  page->internal = internal;
  page->scale = paneScale();
  if (P shown = currentPage(anchor)) {
    page->width = shown->width;
    page->height = shown->height;
  }
  cef_window_info_t info = {};
  info.size = sizeof(info);
  windowless(&info, page->width, page->height);
  cef_browser_settings_t settings = {};
  settings.size = sizeof(settings);
  settings.windowless_frame_rate = paneRefresh();
  settings.background_color = 0xffffffff;
  P outer = adopting;
  adopting = page;
  cef_browser_t *browser = fn_cef_browser_host_create_browser_sync(
      &info, lend(client), Wide(url), &settings, nullptr, nullptr);
  adopting = outer;
  if (browser && !page->browser)
    adopt(page, browser);
  else
    releaseCEF(browser);
  if (!page->browser || !page->host) {
    error = "Cannot create a browser page";
    return nullptr;
  }
  page->number = ++nextNumber;
  enroll(page);
  return page;
}

void Page::ensureObserver() { observePage(shared_from_this()); }
void Page::wake() {
  commands++;
  if (!awake && host) {
    awake = true;
    host->was_hidden(host, 0);
  }
}
// A background tab driven by an agent rests again a second after its
// last command, without pixels and without a compositor.
void Page::settle() {
  if (commands > 0)
    commands--;
  unsigned long ticket = ++rest;
  if (attached || commands)
    return;
  std::weak_ptr<Page> weak = shared_from_this();
  after(1000, [weak, ticket] {
    P p = weak.lock();
    if (!p || p->rest != ticket || p->attached || p->commands || !p->awake || !p->host)
      return;
    p->awake = false;
    p->host->was_hidden(p->host, 1);
  });
}
bool Page::focusLocation() { return focusAddress(shared_from_this()); }
void Page::activate(bool focus) {
  if (forgotten || !host)
    return;
  P self = shared_from_this();
  P previous = currentPage(anchor);
  if (previous != self) {
    if (previous) {
      focus |= previous->attached && paneHasFocus(anchor);
      zoomed = previous->zoomed;
      standalone = previous->standalone;
      stripHeight = previous->stripHeight;
      side = previous->side;
      switching = true;
      detach(previous);
      switching = false;
    }
    current[anchor] = self;
  }
  selected = self;
  focusWhenShown = focus;
  if (!frames.count(anchor))
    pane(anchor, PaneShow);
  if (previous != self)
    pane(anchor, PaneTitle);
  if (focus)
    pane(anchor, PaneFocus);
  present(self);
}
void Page::reveal() {
  activate(false);
  if (!attached && currentPage(anchor).get() == this)
    pane(anchor, PaneReveal);
}
void Page::visitAgent(unsigned agent) { pane(agent, PaneAgent); }
void Page::newTab() {
  std::string error;
  P page = newPage(anchor, "about:blank", error, false);
  if (!page) {
    gtk_widget_error_bell(overlay);
    return;
  }
  page->activate(true);
}
void Page::requestClose() {
  if (host) {
    host->close_browser(host, 0);
    assistPump();
  }
}
// The address row accepts an address or a search, as Chrome's does.
void Page::navigate(const std::string &typed) {
  std::string entry = typed;
  g_strstrip(entry.data());
  entry.resize(strlen(entry.c_str()));
  if (entry.empty() || !browser)
    return;
  std::string url;
  bool spaced = entry.find(' ') != std::string::npos;
  bool local = prefixed(entry, "localhost") || prefixed(entry, "127.") || prefixed(entry, "[");
  if (webURL(entry) || entry == "about:blank" || prefixed(entry, "chrome://"))
    url = entry;
  else if (!spaced && entry.find("://") == std::string::npos &&
           (local || entry.find('.') != std::string::npos) &&
           webURL((local ? "http://" : "https://") + entry))
    url = (local ? "http://" : "https://") + entry;
  else {
    char *query = g_uri_escape_string(entry.substr(0, 2048).c_str(), nullptr, TRUE);
    url = std::string("https://www.google.com/search?q=") + query;
    g_free(query);
  }
  internal = prefixed(url, "chrome://");
  cef_frame_t *frame = browser->get_main_frame(browser);
  if (frame) {
    frame->load_url(frame, Wide(url));
    releaseCEF(frame);
  }
  assistPump();
}
void Page::zoom(int direction) {
  if (!host)
    return;
  zoomLevel = direction ? CLAMP(zoomLevel + direction * 0.5, -4.0, 5.0) : 0;
  host->set_zoom_level(host, zoomLevel);
  assistPump();
}
void Page::find(const std::string &needle, bool forward, bool next) {
  if (host && !needle.empty())
    host->find(host, Wide(needle), forward, 0, next);
}
void Page::stopFinding() {
  found = foundAt = 0;
  if (host)
    host->stop_finding(host, 1);
}
void Page::perform(const std::string &op) {
  if (!host || forgotten)
    return;
  P self = shared_from_this();
  selected = self;
  if (op != "terminal" && op != "hide" && !prefixed(op, "tab-")) {
    pane(anchor, PaneFocus);
    if (!testing && attached && !paneHasFocus(anchor))
      focusPane(self, false);
  }
  if (op == "annotate" || op == "record" || op == "review" || op == "discard" || op == "unshare")
    capturePerform(self, op);
  else if (op == "save-tabs" || op == "restore-tabs" || op == "forget-tabs" || op == "reopen")
    manageTabs(anchor, self, op, group(anchor));
  else if (op == "back")
    browser->go_back(browser);
  else if (op == "forward")
    browser->go_forward(browser);
  else if (op == "reload")
    browser->reload(browser);
  else if (op == "stop")
    browser->stop_load(browser);
  else if (prefixed(op, "tab-")) {
    for (auto &p : group(anchor))
      if (p->number == atoi(op.c_str() + 4))
        p->activate(true);
  } else if (op == "manage-extensions" || op == "visit-store")
    extensions(op == "manage-extensions");
  else if (op == "close-admin" && testing)
    closeAdmin();
  else if (op == "new")
    newTab();
  else if (op == "close")
    requestClose();
  else if (op == "hide")
    hidePane(self);
  else if (op == "zoom")
    pane(anchor, PaneZoom);
  else if (op == "axis")
    pane(anchor, side < 2 ? PaneBelow : PaneRight);
  else if (op == "left")
    pane(anchor, PaneLeft);
  else if (op == "right")
    pane(anchor, PaneRight);
  else if (op == "above")
    pane(anchor, PaneAbove);
  else if (op == "below")
    pane(anchor, PaneBelow);
  else if (op == "reset")
    pane(anchor, PaneReset);
  else if (op == "detach")
    pane(anchor, PaneTab);
  else if (op == "terminal") {
    pane(anchor, PaneReturn);
    focusTerminal();
  } else if (op == "tools")
    inspect();
  else if (op == "phone")
    previewWidth(390, 844);
  else if (op == "tablet")
    previewWidth(768, 1024);
  else if (op == "fit")
    previewWidth(0, 0);
  else if (op == "pick")
    pickElement();
  else if (op == "copy" && webURL(address)) {
    if (!testing)
      gdk_clipboard_set_text(gdk_display_get_clipboard(gdk_display_get_default()),
                             address.c_str());
  } else if (op == "external" && webURL(address) && !isolatedProfile) {
    GtkUriLauncher *launcher = gtk_uri_launcher_new(address.c_str());
    gtk_uri_launcher_launch(launcher, browserWindow(), nullptr, nullptr, nullptr);
    g_object_unref(launcher);
  }
  assistPump();
}
// Developer Tools open as a tab of the same pane. Chromium's own tools
// window would need a display connection of its own.
void Page::inspect() {
  if (!host || tools || forgotten)
    return;
  for (auto &p : group(anchor))
    if (p->tools) {
      p->activate(true);
      return;
    }
  cef_window_info_t info = {};
  info.size = sizeof(info);
  windowless(&info, width, height);
  cef_browser_settings_t settings = {};
  settings.size = sizeof(settings);
  settings.windowless_frame_rate = paneRefresh();
  toolsFor = number;
  host->show_dev_tools(host, &info, lend(client), &settings, nullptr);
  assistPump();
}

P openTab(unsigned anchor, const std::string &address) {
  std::string error;
  return newPage(anchor, address, error, false);
}
void browserNotice(const P &, const std::string &message) {
  if (!testing)
    noticeSheet(message, "");
}

// Without a display of its own Chromium keeps a private clipboard. Text
// the user copies or pastes with a gesture crosses to the system's.
static std::string exported;
void exportSelection(const P &page) {
  if (!bridged || testing || page->selection.empty())
    return;
  exported = page->selection;
  gdk_clipboard_set_text(gdk_display_get_clipboard(gdk_display_get_default()), exported.c_str());
}
void pasteClipboard(const P &page) {
  GdkClipboard *board = gdk_display_get_clipboard(gdk_display_get_default());
  gdk_clipboard_read_text_async(
      board, nullptr,
      [](GObject *source, GAsyncResult *result, gpointer data) {
        auto *weak = (std::weak_ptr<Page> *)data;
        P page = weak->lock();
        delete weak;
        char *pasted = gdk_clipboard_read_text_finish(GDK_CLIPBOARD(source), result, nullptr);
        if (page && page->host && page->browser && pasted && strlen(pasted) <= 4 * 1024 * 1024) {
          cef_frame_t *frame = page->browser->get_main_frame(page->browser);
          // Text Chromium itself copied keeps its formatting.
          if (frame && gdk_clipboard_is_local(GDK_CLIPBOARD(source)) && exported == pasted)
            frame->paste(frame);
          else if (*pasted) {
            cef_range_t none = {UINT32_MAX, UINT32_MAX};
            page->host->ime_commit_text(page->host, Wide(pasted), &none, 0);
          }
          releaseCEF(frame);
          assistPump();
        }
        g_free(pasted);
      },
      new std::weak_ptr<Page>(page));
}

// ---- Agents -------------------------------------------------------------

// Identity comes from the authenticated Terminal. Names are display data
// supplied by the Sidebar, never a field supplied in a browser request.
static std::map<unsigned, std::string> agentNames;

// Keep fast commands readable without redrawing the strip on each poll.
// A long-running wait remains visible until its reply or cancellation.
struct BrowserAccess {
  unsigned terminal = 0, anchor = 0, pending = 0;
  int page = 0;
  double last = 0;
  std::string operation;
  bool expiring = false, named = false;
};
static std::vector<std::shared_ptr<BrowserAccess>> accesses;
static void expire(const std::shared_ptr<BrowserAccess> &a) {
  a->expiring = false;
  if (a->pending)
    return;
  double left = a->last + 2 - monotonic();
  if (left <= 0) {
    accesses.erase(std::remove(accesses.begin(), accesses.end(), a), accesses.end());
    updateBrowserActivity(a->anchor);
    return;
  }
  a->expiring = true;
  after((unsigned)(left * 1000) + 1, [a] { expire(a); });
}
static void finishAccess(const std::shared_ptr<BrowserAccess> &a) {
  if (a->pending)
    a->pending--;
  a->last = monotonic();
  if (!a->expiring && !a->pending)
    expire(a);
}
static std::shared_ptr<BrowserAccess> beginAccess(unsigned terminalID, const P &page,
                                                  const std::string &op) {
  unsigned anchor = page->anchor;
  page->lastAgent = terminalID;
  std::shared_ptr<BrowserAccess> a;
  for (auto &entry : accesses)
    if (entry->page == page->number && entry->terminal == terminalID) {
      a = entry;
      break;
    }
  if (!a) {
    a = std::make_shared<BrowserAccess>();
    a->anchor = anchor;
    a->page = page->number;
    a->terminal = terminalID;
    accesses.push_back(a);
  }
  bool promote = accesses.back() != a;
  if (promote) {
    accesses.erase(std::remove(accesses.begin(), accesses.end(), a), accesses.end());
    accesses.push_back(a);
  }
  a->pending++;
  if (promote || !a->named || (a->pending == 1 && op != a->operation)) {
    a->operation = op;
    a->named = true;
    updateBrowserActivity(anchor);
  }
  return a;
}
static std::string actor(unsigned terminalID) {
  auto name = agentNames.find(terminalID);
  return (name == agentNames.end() ? std::string("Terminal") : name->second) + " #" +
         std::to_string(terminalID);
}
std::string lastAgent(const P &page) { return page->lastAgent ? actor(page->lastAgent) : ""; }
std::vector<BrowserActivity> agentActivity(unsigned anchor, int page) {
  std::vector<BrowserActivity> rows;
  auto addRow = [&rows](unsigned tid, const std::string &op) {
    if (!tid)
      return;
    for (auto &row : rows)
      if (row.terminal == tid)
        return;
    std::string name = actor(tid);
    rows.push_back({tid, name, name + " · " + op});
  };
  for (auto &p : pages)
    if (p->anchor == anchor && (!page || p->number == page) && !p->forgotten &&
        captureRecording(p))
      addRow(captureRecorder(p), "record");
  for (int pass = 0; pass < 2; pass++)
    for (auto a = accesses.rbegin(); a != accesses.rend(); ++a)
      if ((*a)->anchor == anchor && (!page || (*a)->page == page) &&
          ((*a)->pending > 0) == (pass == 0))
        addRow((*a)->terminal, (*a)->operation);
  return rows;
}
static std::string activityLabel(unsigned anchor, bool detail) {
  std::string out;
  for (auto &row : agentActivity(anchor, 0)) {
    if (!out.empty())
      out += detail ? "\n" : " · ";
    out += detail ? row.detail : row.name;
  }
  return out;
}

static P agentPage(unsigned caller) {
  if (P local = currentPage(caller))
    return local;
  // A helper without its own pane can use a single visible tab. Do not
  // guess between multiple panes or silently redirect a command on focus.
  P only;
  for (auto &entry : current) {
    const P &p = entry.second;
    if (p->forgotten || !p->attached)
      continue;
    if (only)
      return nullptr;
    only = p;
  }
  return only;
}
static bool listed(const std::string &value, std::initializer_list<const char *> names) {
  for (const char *name : names)
    if (value == name)
      return true;
  return false;
}

static void agentRequest(unsigned caller, const std::vector<std::string> &args, Response reply) {
  const std::string cmd = args.empty() ? "" : args[0];
  if (browserQuitting || !bound) {
    reply("", "Moonship is closing");
    return;
  }
  if (cmd == "list" && args.size() == 1) {
    Json rows = Json::array();
    P active = agentPage(caller);
    for (auto &p : pages) {
      if (p->forgotten)
        continue;
      Json row = Json::object();
      row.set("page", p->number);
      row.set("terminal", p->anchor);
      row.set("title", p->title);
      row.set("url", p->address);
      row.set("feedback", captureShared(p));
      row.set("recording", captureRecording(p));
      row.set("selected", p == currentPage(p->anchor));
      row.set("current", p == active);
      row.set("visible", p->attached);
      rows.push(row);
    }
    reply(rows.dump(), "");
    return;
  }
  bool background = args.size() == 3 && args[1] == "--background";
  if (cmd == "open" && (args.size() == 2 || background)) {
    if (!webURL(args.back())) {
      reply("", "Expected an HTTP or HTTPS URL");
      return;
    }
    std::string error;
    P p = newPage(caller, args.back(), error, false);
    if (!p) {
      reply("", error);
      return;
    }
    finishAccess(beginAccess(caller, p, cmd));
    if (!background)
      p->activate(false);
    reply(std::to_string(p->number) + "\n", "");
    return;
  }
  if (args.size() < 2) {
    reply("", "See moonship browser help for the command and page id");
    return;
  }
  bool useCurrent = args[1] == "current";
  P active = useCurrent ? agentPage(caller) : nullptr;
  std::vector<P> all = pages;
  for (auto &p : all) {
    if (p->forgotten || (useCurrent ? active != p : args[1] != std::to_string(p->number)))
      continue;
    if (useCurrent && caller != p->anchor &&
        !listed(cmd, {"feedback", "attachment", "snapshot", "text", "wait", "wait-text", "picked",
                      "console", "network", "screenshot", "fullpage"})) {
      reply("", "Use the numeric page id from browser list to act in another terminal's pane.");
      return;
    }
    bool plain = !cmd.empty() && cmd.size() <= 24 &&
                 cmd.find_first_not_of("abcdefghijklmnopqrstuvwxyz-") == std::string::npos;
    std::string op = plain ? cmd : "request";
    bool capture = listed(cmd, {"feedback", "attachment", "record"});
    if (!capture && p->response) {
      reply("", "Page is busy with " + actor(p->operatorID) + ". Retry after it finishes.");
      return;
    }
    auto access = beginAccess(caller, p, op);
    std::weak_ptr<Page> weak = p;
    Response done = [access, reply, weak](const std::string &data, const std::string &error) {
      finishAccess(access);
      if (P p = weak.lock())
        p->settle();
      reply(data, error);
    };
    p->wake();
    // All terminals can manage all tabs. Chromium's own screens and the
    // Developer Tools are not web documents for script or input.
    if (!webDocument(p->address) &&
        !(listed(cmd, {"show", "close", "back", "forward", "stop", "reload", "navigate"}) ||
          (cmd == "wait" && args.size() == 2)))
      done("", "This command requires a web page. Chromium and extension screens are managed by "
               "the user.");
    else if (capture)
      captureAgent(p, args, caller, done);
    else {
      p->operatorID = caller;
      p->run(args, done);
    }
    assistPump();
    return;
  }
  reply("", useCurrent ? "No unique current tab. Use browser list and specify a page id."
                       : "No such page. Use browser list for open tabs.");
}

// The sole socket writer owns fd. Never block the main thread on a reader.
struct Answer {
  int fd;
  bool failed;
  std::string body;
};
static void answer(int fd, const std::string &data, const std::string &error) {
  // A slow reader cannot keep an unbounded number of captures alive.
  // Charge a minimum per response to bound the socket count as well.
  static constexpr size_t floor = 512 * 1024, budget = 64 * 1024 * 1024;
  static std::atomic<size_t> queued{0};
  static GThreadPool *writers = g_thread_pool_new(
        [](gpointer raw, gpointer) {
          Answer *a = (Answer *)raw;
          struct timeval limit = {30, 0};
          setsockopt(a->fd, SOL_SOCKET, SO_SNDTIMEO, &limit, sizeof(limit));
          uint8_t head[5] = {(uint8_t)(a->failed ? 1 : 0)};
          uint32_t length = htonl((uint32_t)a->body.size());
          memcpy(head + 1, &length, 4);
          auto write = [a](const void *data, size_t left) {
            const char *bytes = (const char *)data;
            while (left) {
              ssize_t n = send(a->fd, bytes, left, MSG_NOSIGNAL);
              if (n < 0 && errno == EINTR)
                continue;
              if (n <= 0)
                return false;
              bytes += n;
              left -= n;
            }
            return true;
          };
          if (write(head, sizeof(head)))
            write(a->body.data(), a->body.size());
          close(a->fd);
          queued.fetch_sub(std::max(floor, a->body.size()));
          delete a;
        },
        nullptr, 4, FALSE, nullptr);
  const auto &body = error.empty() ? data : error;
  static const std::string tooLarge = "Browser reply too large";
  bool oversized = body.size() > 32 * 1024 * 1024;
  const auto &out = oversized ? tooLarge : body;
  size_t charge = std::max(floor, out.size());
  if (queued.fetch_add(charge) > budget - charge) {
    queued.fetch_sub(charge);
    close(fd);
    return;
  }
  g_thread_pool_push(writers, new Answer{fd, !error.empty() || oversized, out}, nullptr);
}

extern "C" {
__attribute__((visibility("default"))) void moonship_browser_submit_v1(unsigned owner,
                                                                       const void *input,
                                                                       size_t length, int fd);
__attribute__((visibility("default"))) const char *
moonship_browser_action_v2(void *raw, const char *action, void (*callback)(void *, unsigned, unsigned));
}

// The bytes belong to Rust for the duration of the call only.
void moonship_browser_submit_v1(unsigned owner, const void *input, size_t length, int fd) {
  struct Request {
    unsigned owner;
    int fd;
    std::string bytes;
  };
  auto *request = new Request{owner, fd, std::string()};
  if (input && length <= 256 * 1024)
    request->bytes.assign((const char *)input, length);
  // Rust has already validated UTF-8. NUL separates arguments, including
  // empty ones such as the value of a cleared form field.
  bool valid = input && length && length <= 256 * 1024;
  if (!valid) {
    answer(fd, "", "Invalid browser request");
    delete request;
    return;
  }
  g_idle_add_full(
      G_PRIORITY_DEFAULT,
      [](gpointer data) -> gboolean {
        Request *r = (Request *)data;
        std::vector<std::string> args;
        size_t start = 0;
        for (;;) {
          size_t end = r->bytes.find('\0', start);
          args.push_back(r->bytes.substr(start, end == std::string::npos ? end : end - start));
          if (end == std::string::npos)
            break;
          start = end + 1;
        }
        int fd = r->fd;
        agentRequest(r->owner, args, [fd](const std::string &body, const std::string &error) {
          answer(fd, body, error);
        });
        return G_SOURCE_REMOVE;
      },
      request, [](gpointer data) { delete (Request *)data; });
}

// The App calls this once its main loop has ended. Chromium must close
// each page and write its profile before the process may leave.
static void quitChromium() {
  if (browserQuitting)
    return;
  browserQuitting = true;
  if (!started)
    return;
  closeAdmin();
  for (auto &page : std::vector<P>(pages)) {
    page->cancel("Moonship is closing");
    if (page->host)
      page->host->close_browser(page->host, 1);
  }
  // The App's main loop has ended and its handlers must not run again.
  // Chromium needs only its own work to close a page.
  gint64 limit = g_get_monotonic_time() + 5 * G_USEC_PER_SEC;
  while ((!pages.empty() || !admin.empty()) && g_get_monotonic_time() < limit) {
    fn_cef_do_message_loop_work();
    g_usleep(2000);
  }
  for (int i = 0; i < 10; i++)
    fn_cef_do_message_loop_work();
  if (pumpSource)
    g_source_remove(pumpSource);
  pumpSource = 0;
  started = false;
  fn_cef_shutdown();
}

static std::string actionResult;
const char *moonship_browser_action_v2(void *raw, const char *action,
                                       void (*callback)(void *, unsigned, unsigned)) {
  if (!action)
    return nullptr;
  if (!strncmp(action, "bind", 4)) {
    if (bound || !raw || !GTK_IS_OVERLAY(raw))
      return bound ? "bound" : nullptr;
    overlay = GTK_WIDGET(raw);
    notifyPane = callback;
    testing = !strcmp(action, "bind-test");
    isolatedProfile = testing || !strcmp(action, "bind-window-test");
    nextNumber = g_random_int_range(100000, 1000000);
    installOverlay(overlay);
    bound = true;
    return "bound";
  }
  if (!bound)
    return nullptr;
  if (!strcmp(action, "quit")) {
    quitChromium();
    return "ok";
  }
  if (browserQuitting)
    return nullptr;
  if (!strncmp(action, "layout", 6)) {
    applyLayout(action);
    return "ok";
  }
  std::string request = action;
  std::vector<std::string> tokens;
  {
    gchar **parts = g_strsplit(action, " ", -1);
    for (gchar **part = parts; *part; part++)
      tokens.push_back(*part);
    g_strfreev(parts);
  }
  const std::string op = tokens.empty() ? "" : tokens[0];
  unsigned anchor = tokens.size() > 1 ? (unsigned)strtoul(tokens[1].c_str(), nullptr, 10) : 0;
  P page = currentPage(anchor);
  if (op == "color" && tokens.size() == 4) {
    setPaneColor(atof(tokens[1].c_str()) / 255, atof(tokens[2].c_str()) / 255,
                 atof(tokens[3].c_str()) / 255);
    return "ok";
  }
  if (op == "activity") {
    actionResult = activityLabel(anchor, false);
    return actionResult.c_str();
  }
  if (op == "agents") {
    std::map<unsigned, std::string> names;
    for (auto &pair : tokens) {
      size_t eq = pair.find('=');
      if (eq == std::string::npos || pair.find('=', eq + 1) != std::string::npos)
        continue;
      int id = atoi(pair.substr(0, eq).c_str());
      if (id > 0)
        names[(unsigned)id] = pair.substr(eq + 1);
    }
    if (names != agentNames) {
      agentNames = names;
      std::vector<unsigned> keys;
      for (auto &entry : current)
        keys.push_back(entry.first);
      for (unsigned key : keys)
        updateBrowserActivity(key);
    }
    return "ok";
  }
  if (op == "focus-terminal") {
    focusTerminal();
    return "ok";
  }
  if (op == "drag-on" || op == "drag-off") {
    setPanesDragging(op == "drag-on");
    return "ok";
  }
  if (op == "title") {
    actionResult = page ? tabName(page) : "New Tab";
    return actionResult.c_str();
  }
  if (op == "close-tab") {
    if (page)
      page->requestClose();
    return "ok";
  }
  if (op == "close-pane") {
    auto tabs = group(anchor);
    auto closeAll = [tabs](bool yes) {
      if (yes)
        for (auto &p : tabs)
          p->requestClose();
    };
    if (tabs.size() > 1 && !testing)
      confirmSheet("Close all " + std::to_string(tabs.size()) + " tabs in this browser pane?", "",
                   "Close Tabs", closeAll);
    else
      closeAll(true);
    return "ok";
  }
  if (op == "forget") {
    forgetTabs(anchor);
    bool focused = page && page->attached && paneHasFocus(anchor);
    auto tabs = group(anchor);
    current.erase(anchor);
    frames.erase(anchor);
    for (auto &p : tabs) {
      p->forgotten = true;
      captureRevoke(p);
      switching = true;
      detach(p);
      switching = false;
      p->cancel("Terminal closed");
      if (p->host)
        p->host->close_browser(p->host, 1);
    }
    removePane(anchor);
    if (focused)
      focusTerminal();
    assistPump();
    return "ok";
  }
  bool clicked = false;
  if (op == "reopen" || op == "restore-tabs") {
    manageTabs(anchor, page, op, group(anchor));
  } else if (op == "annotate") {
    if (page) {
      page->markWhenShown = true;
      page->activate(true);
    } else {
      browserNotice(nullptr, "Open a browser page in this Terminal before marking it up");
    }
  } else if (op == "toggle" && page && page->attached) {
    hidePane(page);
  } else if (op == "toggle" || op == "focus" || op == "open" || op == "new") {
    bool link = op == "open";
    auto tabs = group(anchor);
    P p = (link || op == "new") ? nullptr : page ? page : tabs.empty() ? nullptr : tabs.back();
    if (!p) {
      std::string url = "about:blank";
      if (link) {
        if (tokens.size() < 3)
          return nullptr;
        url = request.substr(op.size() + tokens[1].size() + 2);
      }
      std::string error;
      p = newPage(anchor, url, error, false);
      if (!p) {
        if (!testing)
          noticeSheet("Could not open Chromium", error);
        else
          g_printerr("moonship: browser: %s\n", error.c_str());
        return nullptr;
      }
    }
    p->activate(true);
  } else if (testing) {
    selected = page;
    if (op == "close" && selected)
      selected->requestClose();
    if (op == "next")
      switchPage(1);
    if (op.compare(0, 6, "click-") == 0) {
      clicked = page && testClick(page, op.substr(6));
      if (!clicked)
        return nullptr;
    }
  }
  if (!testing)
    return "ok";
  P shown = currentPage(anchor);
  selected = shown;
  Json state = Json::object();
  bool inside = true;
  auto frame = frames.find(anchor);
  if (shown && frame != frames.end() && gtk_widget_get_width(overlay) > 0)
    inside = frame->second.x >= 0 && frame->second.y >= 0 &&
             frame->second.x + frame->second.width <= gtk_widget_get_width(overlay) &&
             frame->second.y + frame->second.height <= gtk_widget_get_height(overlay);
  state.set("attached", shown && shown->attached && inside);
  state.set("loaded", shown && !shown->title.empty() && shown->browser &&
                          !shown->browser->is_loading(shown->browser));
  state.set("visible", shown && shown->attached && shown->awake);
  std::string address;
  if (!admin.empty()) {
    auto *b = admin.rbegin()->second;
    auto *h = b->get_host(b);
    auto *frame = b->get_main_frame(b);
    if (frame && h && h->get_runtime_style(h) == CEF_RUNTIME_STYLE_CHROME && !b->is_loading(b))
      address = userFree(frame->get_url(frame));
    releaseCEF(frame);
    releaseCEF(h);
  }
  state.set("admin", address);
  state.set("pages", (unsigned long)pages.size());
  state.set("address", shown ? shown->address : "");
  state.set("title", shown ? shown->title : "");
  state.set("side", shown ? shown->side : 0u);
  state.set("zoom", shown && shown->zoomed);
  state.set("standalone", shown && shown->standalone);
  state.set("anchor", shown ? shown->anchor : 0u);
  state.set("picking", shown && shown->picking);
  state.set("recording", shown && captureRecording(shown));
  state.set("draft", shown && captureDraft(shown));
  state.set("feedback", shown && captureShared(shown));
  state.set("failure", shown ? captureFailure(shown) : "");
  state.set("barHeight", shown ? stripBarHeight(anchor) : 0);
  state.set("strip", shown && stripAttached(anchor));
  state.set("dragging", panesDragging());
  state.set("clicked", clicked);
  state.set("terminalResponder", terminalFocused());
  state.set("started", started);
  state.set("page", shown ? shown->number : 0);
  state.set("activity", activityLabel(anchor, true));
  // The pages draw off screen. The address row is the adapter's own.
  state.set("chrome", false);
  state.set("windowless",
            shown && shown->host && shown->host->is_window_rendering_disabled(shown->host));
  state.set("toolbar", shown ? (int)kToolbar : 0);
  state.set("content", shown ? shown->height : 0);
  state.set("width", shown ? shown->width : 0);
  state.set("scale", shown ? shown->scale : 0.0);
  state.set("painted", shown ? shown->painted : 0ul);
  state.set("pixels", shown ? shown->pixelWidth : 0);
  state.set("back", shown && shown->back);
  state.set("forward", shown && shown->forward);
  state.set("loading", shown && shown->loading);
  state.set("location", shown ? locationText(shown) : "");
  state.set("status", shown ? shown->status : "");
  state.set("zoomLevel", shown ? shown->zoomLevel : 0.0);
  state.set("found", shown ? shown->found : 0);
  state.set("selection", shown ? shown->selection.substr(0, 256) : "");
  state.set("bridged", bridged);
  state.set("tools", shown && shown->tools);
  int resting = 0;
  for (auto &p : pages)
    resting += !p->awake;
  state.set("asleep", resting);
  actionResult = state.dump();
  return actionResult.c_str();
}
