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
#include <set>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

#include "handler.h"
#include "include/cef_id_mappers.h"
#include "profiles.h"

#ifdef GDK_WINDOWING_X11
#include <gdk/x11/gdkx.h>
#endif

// The windows that show pages, each by the overlay of its view, the main
// one's first: a page no window asked for, or whose window closed, is its.
static std::vector<GtkWidget *> overlays;
static void (*notifyPane)(void *, unsigned, unsigned);
static unsigned long shows;
static bool testing, isolatedProfile, started, failed, bridged, switching;
bool browserQuitting;
static std::vector<P> pages;
static std::map<int, cef_browser_t *> admin;
static P selected, adopting;
static int nextNumber;
static void *library;

bool browserTesting() { return testing; }
bool browserIsolated() { return isolatedProfile; }
bool browserStarted() { return started; }
bool browserBridged() { return bridged; }
const std::vector<P> &allPages() { return pages; }
P selectedPage() { return selected; }
void selectPage(const P &page) { selected = page; }
GtkWidget *browserOverlay(const P &page) {
  return page && page->overlay ? page->overlay : overlays.empty() ? nullptr : overlays.front();
}
double monotonic() { return g_get_monotonic_time() / 1e6; }

#define API(name) static __typeof__(&name) fn_##name
API(cef_api_hash);
API(cef_id_for_command_id_name);
API(cef_initialize);
API(cef_shutdown);
API(cef_run_message_loop);
API(cef_quit_message_loop);
API(cef_do_message_loop_work);
API(cef_browser_host_create_browser_sync);
API(cef_string_userfree_utf16_free);
API(cef_string_list_alloc);
API(cef_string_list_append);
API(cef_string_list_free);
API(cef_string_list_size);
API(cef_string_list_value);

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
std::atomic<int> *refs(cef_base_ref_counted_t *b) {
  return (std::atomic<int> *)((char *)b + b->size);
}
void CEF_CALLBACK add(cef_base_ref_counted_t *b) { refs(b)->fetch_add(1); }
int CEF_CALLBACK drop(cef_base_ref_counted_t *b) { return refs(b)->fetch_sub(1) == 1; }
int CEF_CALLBACK one(cef_base_ref_counted_t *b) { return refs(b)->load() == 1; }
int CEF_CALLBACK any(cef_base_ref_counted_t *b) { return refs(b)->load() > 0; }
} // namespace
void countHandler(cef_base_ref_counted_t *base, size_t size) {
  base->size = size;
  base->add_ref = add;
  base->release = drop;
  base->has_one_ref = one;
  base->has_at_least_one_ref = any;
}

static Handler<cef_app_t> application;
static Handler<cef_browser_process_handler_t> process;
static Handler<cef_client_t> client, adminClient;
static Handler<cef_life_span_handler_t> life, adminLife;
static Handler<cef_load_handler_t> adminLoads;
static Handler<cef_command_handler_t> adminCommands;
static Handler<cef_display_handler_t> display;
static Handler<cef_load_handler_t> loads;
static Handler<cef_request_handler_t> navigation;
static Handler<cef_render_handler_t> render;
static Handler<cef_context_menu_handler_t> menus;
static Handler<cef_jsdialog_handler_t> scripts;
static Handler<cef_dialog_handler_t> dialogs;
static Handler<cef_download_handler_t> downloads;
static Handler<cef_find_handler_t> finds;
static Handler<cef_keyboard_handler_t> typing;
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

unsigned after(unsigned milliseconds, std::function<void()> work) {
  auto *boxed = new std::function<void()>(std::move(work));
  return g_timeout_add_full(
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
static P newPage(GtkWidget *overlay, unsigned opener, const std::string &url, std::string &error,
                 bool internal, const std::string &origin, const std::string &profile);
static void list(const P &page);
static void begin(const P &page);
static void watch(const P &page);

// Chromium's Linux loop dispatches GTK sources on the same GLib context.
// Enter it once, after the event that opened the first page returns. Leave
// it running across tab closes so that the next page can reuse the profile.
static bool inBrowserLoop;
static gint64 closeDeadline;
static void runBrowserLoop() {
  if (!started || browserQuitting)
    return;
  inBrowserLoop = true;
  fn_cef_run_message_loop();
  inBrowserLoop = false;
}

static void leaveBrowserLoop() {
  if (inBrowserLoop) {
    inBrowserLoop = false;
    fn_cef_quit_message_loop();
  }
}

// Quit from the last OnBeforeClose, including Chrome's extension windows.
static void checkTermination() {
  if (browserQuitting && pages.empty() && admin.empty())
    leaveBrowserLoop();
}

void tell(const P &page, PageNews news) {
  GtkWidget *overlay = browserOverlay(page);
  if (!browserQuitting && overlay && notifyPane && page && page->number)
    notifyPane(overlay, (unsigned)page->number, news);
}
void tellKey(GtkWidget *overlay, unsigned command, guint keycode) {
  if (!browserQuitting && overlay && notifyPane)
    notifyPane(overlay, command, (command ? PageCommand : PageReleased) | keycode << 8);
}
void tellImported() {
  GtkWidget *overlay = browserOverlay(nullptr);
  if (!browserQuitting && overlay && notifyPane)
    notifyPane(overlay, 0, PageImported);
}
static P numbered(const std::string &number) {
  for (auto &page : pages)
    if (std::to_string(page->number) == number)
      return page;
  return nullptr;
}
static void focusTerminal(GtkWidget *overlay) {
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
  bool focused = page->attached && paneHasFocus(page->number);
  leavePane(page);
  // GTK leaves the keyboard nowhere when its widget goes away.
  if (focused && !switching)
    focusTerminal(page->overlay);
}
static void present(const P &page) {
  if (!page)
    return;
  if (!page->placed || !page->overlay || !page->host) {
    detach(page);
    return;
  }
  // The App supplies points from the top left of its view.
  GdkRectangle r = page->frame;
  if (r.width < 120 || r.height - kToolbar < 60) {
    detach(page);
    return;
  }
  if (!page->attached)
    page->shown = ++shows;
  showPane(page, r, page->corners);
  if (page->focusWhenShown && !testing)
    focusPane(page, page->address.empty() || page->address == "about:blank");
  page->focusWhenShown = false;
  showSignIn(page);
  captureReattach(page);
  if (page->markWhenShown) {
    soon([page] {
      if (page->markWhenShown && page->attached) {
        page->markWhenShown = false;
        page->perform("annotate");
      }
    });
  }
}
static void fitBrowser() {
  // Pages that go first, so that the keyboard can move to one that comes.
  std::vector<P> all = pages;
  for (auto &page : all)
    if (!page->placed)
      present(page);
  for (auto &page : all)
    if (page->placed)
      present(page);
}
// Each page a window shows: "number,x,y,width,height,corners". Its others
// go; those of another window stay as they are.
static void applyLayout(GtkWidget *overlay, const char *arg) {
  for (auto &page : pages)
    if (page->overlay == overlay)
      page->placed = false;
  gchar **parts = g_strsplit(arg, " ", -1);
  for (gchar **part = parts; *part; part++) {
    unsigned number, round = 0;
    int x, y, w, h;
    if (sscanf(*part, "%u,%d,%d,%d,%d,%u", &number, &x, &y, &w, &h, &round) < 5)
      continue;
    for (auto &page : pages)
      if ((unsigned)page->number == number && page->overlay == overlay) {
        page->placed = true;
        page->frame = GdkRectangle{x, y, w, h};
        page->corners = round;
      }
  }
  g_strfreev(parts);
  fitBrowser();
}
// A page goes to another window as it is, which shows it with its next
// layout. One that is shown stays awake until then, so that what plays in
// it plays on.
static void take(const P &page, GtkWidget *overlay) {
  if (page->overlay == overlay)
    return;
  bool shown = page->attached;
  if (shown)
    page->wake();
  detach(page);
  removePane(page->number);
  page->overlay = overlay;
  page->placed = false;
  if (page->host && overlay)
    page->host->set_windowless_frame_rate(page->host, paneRefresh(overlay));
  if (shown)
    page->settle();
  moveScriptDialog(page);
  moveSignIn(page);
}
// A window closes, and leaves the pages it had to the main one.
static void unbind(GtkWidget *overlay) {
  overlays.erase(std::remove(overlays.begin(), overlays.end(), overlay), overlays.end());
  if (panesDragging() == overlay)
    setPanesDragging(nullptr);
  forgetOver(overlay);
  std::vector<P> all = pages;
  for (auto &page : all)
    if (page->overlay == overlay)
      take(page, browserOverlay(nullptr));
  leaveClosed(overlay, browserOverlay(nullptr));
}
void updateBrowserActivity(const P &page) {
  if (!page)
    return;
  page->reportedRecording = captureRecording(page);
  tell(page, PageActivity);
}
void refreshTabs(const P &page) {
  if (page && page->reportedRecording != captureRecording(page))
    updateBrowserActivity(page);
}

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

// ---- Names and passwords ------------------------------------------------

// Parts of a page that lie behind one door each ask for it: one answer opens
// it for all of them.
void answerSignIn(const P &page, bool given, const std::string &name, const std::string &password) {
  if (page->signIns.empty())
    return;
  std::deque<SignIn> all;
  all.swap(page->signIns);
  const std::string place = all.front().place;
  const bool proxy = all.front().proxy;
  for (auto &one : all) {
    if (one.place != place || one.proxy != proxy) {
      page->signIns.push_back(one);
      continue;
    }
    if (given)
      one.callback->cont(one.callback, Wide(name), Wide(password));
    else
      one.callback->cancel(one.callback);
    releaseCEF(one.callback);
  }
  showSignIn(page);
}
// The page goes elsewhere, or closes: who asked is not waited for any more.
static void forgetSignIns(const P &page) {
  closeSignIn(page);
  std::deque<SignIn> all;
  all.swap(page->signIns);
  for (auto &one : all) {
    one.callback->cancel(one.callback);
    releaseCEF(one.callback);
  }
}
// Told on a thread of Chromium's own. A page that is not shown asks once it
// is; until then it loads.
static int CEF_CALLBACK credentialsWanted(cef_request_handler_t *, cef_browser_t *browser,
                                          const cef_string_t *origin, int proxy,
                                          const cef_string_t *host, int port, const cef_string_t *,
                                          const cef_string_t *, cef_auth_callback_t *callback) {
  int identifier = browser ? browser->get_identifier(browser) : -1;
  releaseCEF(browser);
  if (identifier < 0 || testing) {
    releaseCEF(callback);
    return 0;
  }
  SignIn asks{callback, text(host) + ":" + std::to_string(port), proxy != 0, false};
  std::string url = text(origin);
  if (!proxy && webURL(url)) {
    size_t from = url.find("://") + 3;
    asks.place = url.substr(from, url.find('/', from) - from);
    std::string name = hostName(url);
    asks.open = prefixed(url, "http://") && name != "localhost" && name != "::1" &&
                !prefixed(name, "127.");
  }
  soon([asks, identifier] {
    for (auto &page : pages)
      if (page->identifier == identifier && page->host && !browserQuitting) {
        page->signIns.push_back(asks);
        showSignIn(page);
        return;
      }
    asks.callback->cancel(asks.callback);
    releaseCEF(asks.callback);
  });
  return 1;
}

// ---- Chromium callbacks -------------------------------------------------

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
static cef_keyboard_handler_t *CEF_CALLBACK getTyping(cef_client_t *) { return lend(typing); }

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
  if (browserQuitting || !opener || !opener->host || !gesture ||
      pages.size() >= kMaxPages ||
      !(url.empty() || webURL(url) || url == "about:blank" || prefixed(url, "blob:")))
    return 1;
  windowless(info, opener->width, opener->height);
  settings->windowless_frame_rate = paneRefresh(browserOverlay(opener));
  settings->background_color = 0xffffffff;
  return 0;
}
// Developer Tools open, whoever asked for them, in a window of Chromium's own.
// Here they change nothing but what the page was told of light and dark.
static void CEF_CALLBACK beforeTools(cef_life_span_handler_t *, cef_browser_t *browser,
                                     cef_window_info_t *, cef_client_t **out,
                                     cef_browser_settings_t *, cef_dictionary_value_t **, int *) {
  Ref a{browser};
  if (*out != &adminClient.value) {
    releaseCEF(*out);
    *out = lend(adminClient);
  }
  if (P page = pageFor(browser)) {
    page->toolsUntil = g_get_monotonic_time() + 10 * G_USEC_PER_SEC;
    soon([page] { page->watchLook(); });
  }
}
static void adopt(const P &page, cef_browser_t *browser) {
  page->browser = browser;
  page->identifier = browser->get_identifier(browser);
  page->host = browser->get_host(browser);
}
// What is no page of ours is kept until it has closed: Chromium ends after the
// last of them. One that was on its way as Moonship quits closes at once, for
// whoever closes the others has been there.
static void keep(cef_browser_t *browser, bool close) {
  admin.emplace(browser->get_identifier(browser), browser);
  if (cef_browser_host_t *host = close ? browser->get_host(browser) : nullptr) {
    host->close_browser(host, 1);
    releaseCEF(host);
  }
}
static void CEF_CALLBACK adminClosed(cef_life_span_handler_t *, cef_browser_t *browser);
static void CEF_CALLBACK afterCreated(cef_life_span_handler_t *, cef_browser_t *browser) {
  if (adopting && adopting->identifier < 0) {
    adopt(adopting, browser);
    return;
  }
  cef_browser_host_t *host = browser->get_host(browser);
  int source = host ? host->get_opener_identifier(host) : 0;
  P opener;
  for (auto &p : pages)
    if (source && p->identifier == source)
      opener = p;
  if (!host || !opener || !opener->host || browserQuitting || pages.size() >= kMaxPages) {
    releaseCEF(host);
    keep(browser, true);
    return;
  }
  P page = std::make_shared<Page>();
  page->browser = browser;
  page->identifier = browser->get_identifier(browser);
  page->host = host;
  page->number = ++nextNumber;
  page->overlay = opener->overlay;
  page->opener = opener->opener;
  page->profile = opener->profile;
  page->computer = opener->computer;
  // A tab right after the page it came from: the window decides.
  page->origin = "page " + std::to_string(opener->number);
  page->width = opener->width;
  page->height = opener->height;
  page->scale = opener->scale;
  if (!opener->look().empty())
    page->medium = page->mediumWith(opener->look());
  list(page);
  begin(page);
  // Leave Chromium's creation of the page before the window hears of it. Its
  // page sets out only as this returns, too, and Chromium keeps back what it is
  // told before that until the page is there. Told after, it knows all of it
  // from its first line on, as any other page does.
  soon([page] {
    if (!page->host)
      return;
    watch(page);
    tell(page, PageOpened);
  });
}
static void CEF_CALLBACK beforeClose(cef_life_span_handler_t *, cef_browser_t *browser) {
  P page = pageFor(browser);
  if (!page) {
    adminClosed(nullptr, browser);
    return;
  }
  releaseCEF(browser);
  if (page == adopting)
    return;
  if (!browserQuitting)
    rememberTab(page);
  captureRevoke(page);
  closeScriptDialog(page);
  forgetSignIns(page);
  detach(page);
  page->cancel("The page closed");
  bool enrolled = std::find(pages.begin(), pages.end(), page) != pages.end();
  pages.erase(std::remove(pages.begin(), pages.end(), page), pages.end());
  removePane(page->number);
  if (selected == page)
    selected = nullptr;
  releaseCEF(page->observer);
  page->observer = nullptr;
  releaseCEF(page->host);
  page->host = nullptr;
  releaseCEF(page->browser);
  page->browser = nullptr;
  leftProfile(page);
  if (enrolled)
    tell(page, PageClosed);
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
  tell(page, PageTitle);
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
  std::string next = text(url);
  if (next != page->address)
    captureDismiss(page);
  page->address = std::move(next);
  if (!webDocument(page->address)) {
    page->console.clear();
    page->network.clear();
    if (page->response)
      page->cancel("Page changed to a Chromium or extension screen");
  }
  // A page without a title goes by its address.
  tell(page, PageTitle);
  syncToolbar(page);
}

// The picture that a site has for the tabs of its pages: the first of a few it
// names that Chromium can read, twice as large as a tab shows it.
enum { kIcon = 32, kIcons = 4 };
static Handler<cef_download_image_callback_t> icons;
static void askIcon(const P &page) {
  if (page->host && page->iconAsked < page->icons.size())
    page->host->download_image(page->host, Wide(page->icons[page->iconAsked]), 1, kIcon, 0,
                               lend(icons));
}
static void setIcon(const P &page, const std::string &icon) {
  if (page->icon == icon)
    return;
  page->icon = icon;
  tell(page, PageTitle);
}
static void CEF_CALLBACK iconsNamed(cef_display_handler_t *, cef_browser_t *browser,
                                    cef_string_list_t urls) {
  P page = pageFor(browser);
  releaseCEF(browser);
  if (!page)
    return;
  std::vector<std::string> named;
  for (size_t i = 0; i < fn_cef_string_list_size(urls) && named.size() < kIcons; i++) {
    cef_string_t url = {};
    if (fn_cef_string_list_value(urls, i, &url) && url.length)
      named.push_back(text(&url));
    if (url.dtor)
      url.dtor(url.str);
  }
  if (named == page->icons)
    return;
  page->icons = std::move(named);
  page->iconAsked = 0;
  if (page->icons.empty())
    setIcon(page, "");
  else
    askIcon(page);
}
static void CEF_CALLBACK iconCame(cef_download_image_callback_t *, const cef_string_t *url, int,
                                  cef_image_t *image) {
  Ref held{image};
  int width = 0, height = 0;
  cef_binary_value_t *pixels =
      image && !image->is_empty(image)
          ? image->get_as_bitmap(image, 2, CEF_COLOR_TYPE_RGBA_8888, CEF_ALPHA_TYPE_PREMULTIPLIED,
                                 &width, &height)
          : nullptr;
  Ref kept{pixels};
  std::string raw(pixels ? pixels->get_size(pixels) : 0, 0), icon, from = text(url);
  if (width > 0 && height > 0 && width <= 4 * kIcon && height <= 4 * kIcon &&
      raw.size() == (size_t)width * height * 4 &&
      pixels->get_data(pixels, raw.data(), raw.size(), 0) == raw.size()) {
    gchar *coded = g_base64_encode((const guchar *)raw.data(), raw.size());
    icon = std::to_string(width) + " " + std::to_string(height) + " " + coded;
    g_free(coded);
  }
  // Every page that waits for this one has it, or asks for its next.
  std::vector<P> waiting;
  for (const P &page : pages)
    if (page->iconAsked < page->icons.size() && page->icons[page->iconAsked] == from)
      waiting.push_back(page);
  for (const P &page : waiting) {
    page->iconAsked = icon.empty() ? page->iconAsked + 1 : page->icons.size();
    if (page->iconAsked < page->icons.size())
      askIcon(page);
    else
      setIcon(page, icon);
  }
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
// Another document is there: what was typed went with the one before it.
static void CEF_CALLBACK loadStarted(cef_load_handler_t *, cef_browser_t *browser,
                                     cef_frame_t *frame, cef_transition_type_t) {
  Ref a{browser}, b{frame};
  P page = frame->is_main(frame) ? pageFor(browser) : nullptr;
  if (!page)
    return;
  bool typed = page->typed;
  page->typed = page->unloaded = false;
  if (typed)
    tell(page, PageState);
}
// Off-screen pages have no built-in error screen. Say why nothing loaded.
static void CEF_CALLBACK loadFailed(cef_load_handler_t *, cef_browser_t *browser,
                                    cef_frame_t *frame, cef_errorcode_t code,
                                    const cef_string_t *reason, const cef_string_t *url) {
  Ref a{browser}, b{frame};
  P page = pageFor(browser);
  if (page && frame->is_main(frame) && code == ERR_ABORTED)
    forgetSignIns(page);
  if (!page || !frame->is_main(frame) || code == ERR_ABORTED)
    return;
  page->unloaded = true;
  std::string why = text(reason);
  // Its computer said so by the door: nobody listens there, or nothing is.
  if (!page->computer.empty() &&
      (code == ERR_SOCKS_CONNECTION_FAILED || code == ERR_SOCKS_CONNECTION_HOST_UNREACHABLE))
    why = "Nothing answers there on " + page->computer + ".";
  page->status = "This page could not be loaded\n" + text(url).substr(0, 256) + "\n" +
                 (why.empty() ? "Error " + std::to_string((int)code) : why.substr(0, 256));
  redrawPage(page);
}

// The pages the window wrote and had us show: no other file opens here, and
// to an agent these are none it may work with.
static std::set<std::string> writtenPages;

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
  bool fromChrome = page && prefixed(page->address, "chrome://");
  bool typed = page && page->internal;
  if (page && !redirect)
    page->internal = false;
  if (page)
    forgetSignIns(page);
  bool allowed = webURL(url) || url == "about:blank" || prefixed(url, "blob:") ||
                 writtenPages.count(url) || (internal && (gesture || fromChrome || typed));
  if (page && allowed)
    captureDismiss(page);
  return !allowed;
}
// A link of a page in a tab right after it: told what that one is told of light
// and dark, as each page is that another opens.
static void openLink(const std::weak_ptr<Page> &from, const std::string &url) {
  soon([from, url] {
    P source = from.lock();
    if (!source || !source->host || browserQuitting)
      return;
    std::string error;
    P page = newPage(source->overlay, source->opener, url, error, false,
                     "page " + std::to_string(source->number), source->profile);
    if (!page)
      browserNotice(source, error);
    else if (!source->look().empty())
      page->showLook(source->look());
  });
}
// A modified click asks for another tab.
static int CEF_CALLBACK openFromTab(cef_request_handler_t *, cef_browser_t *browser,
                                    cef_frame_t *frame, const cef_string_t *target,
                                    cef_window_open_disposition_t disposition, int gesture) {
  Ref a{browser}, b{frame};
  P source = pageFor(browser);
  std::string url = text(target);
  if (source && source->host && gesture && webURL(url))
    openLink(source, url);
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
  info->device_scale_factor = (float)(page ? page->scale : paneScale(browserOverlay(page)));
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
  if (page && webURL(link)) {
    model->add_separator(model);
    model->add_item(model, MenuOpenTab, Wide("Open Link in New Tab"));
    model->add_item(model, MenuCopyLink, Wide("Copy Link Address"));
  }
  if (page) {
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
    cef_point_t at = {params->get_xcoord(params), params->get_ycoord(params)};
    soon([page, at] { page->inspect(&at); });
    return 1;
  }
  std::string link = userFree(params->get_unfiltered_link_url(params));
  if (command == MenuCopyLink) {
    if (webURL(link) && !testing)
      gdk_clipboard_set_text(gdk_display_get_clipboard(gdk_display_get_default()), link.c_str());
    return 1;
  }
  if (command == MenuOpenTab) {
    openLink(page, link);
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
  if (!page || !page->attached || testing || !page->host || browserQuitting) {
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
// Called once the site has had a key and did nothing with it.
static int CEF_CALLBACK keyLeft(cef_keyboard_handler_t *, cef_browser_t *browser,
                                const cef_key_event_t *event, cef_event_handle_t) {
  Ref a{browser};
  return event && keyUnused(pageFor(browser), *event);
}

static void CEF_CALLBACK methodResult(cef_dev_tools_message_observer_t *, cef_browser_t *browser,
                                      int serial, int success, const void *bytes, size_t length) {
  P page = pageFor(browser);
  releaseCEF(browser);
  if (!page || page->answered(serial, success, bytes, length))
    return;
  if (!page->pending || serial != page->serial)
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
  if (!page || !page->host || length > 256 * 1024 || !webDocument(page->address))
    return;
  std::string event = text(method);
  if (event != "Overlay.inspectNodeRequested" && event != "Overlay.inspectModeCanceled" &&
      event != "Runtime.consoleAPICalled" && event != "Runtime.exceptionThrown" &&
      event != "Network.responseReceived" && event != "Network.loadingFailed" &&
      event != "Runtime.bindingCalled")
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
static std::string dataFolder() {
  if (isolatedProfile)
    return variable("MOONSHIP_RUNTIME_DIR");
  std::string data = variable("XDG_DATA_HOME"), home = variable("HOME");
  if (data.empty() && !home.empty())
    data = home + "/.local/share";
  return data.empty() ? "" : data + "/moonship";
}
std::string chromiumFolder(const std::string &name) {
  std::string data = dataFolder();
  return data.empty() ? "" : data + "/Chromium" + (name.empty() ? "" : "/" + name);
}
void *chromiumFunction(const char *name) { return dlsym(library, name); }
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

// Extension management and Developer Tools need Chrome's own UI. Keep those
// windows in the page's profile but outside the page registry, the CDP observer
// and agent commands. What else Chromium opens by itself, as another window of
// one of those, is of them too: it cannot end with a window that nobody closes.
static cef_browser_process_handler_t *CEF_CALLBACK getProcess(cef_app_t *) {
  return lend(process);
}
static cef_client_t *CEF_CALLBACK getAdminClient(cef_browser_process_handler_t *) {
  return lend(adminClient);
}
static void CEF_CALLBACK adminCreated(cef_life_span_handler_t *, cef_browser_t *browser) {
  keep(browser, browserQuitting);
}
static void CEF_CALLBACK adminClosed(cef_life_span_handler_t *, cef_browser_t *browser) {
  auto it = admin.find(browser->get_identifier(browser));
  if (it != admin.end()) {
    releaseCEF(it->second);
    admin.erase(it);
  }
  releaseCEF(browser);
  checkTermination();
}
static cef_life_span_handler_t *CEF_CALLBACK getAdminLife(cef_client_t *) {
  return lend(adminLife);
}
// Developer Tools of a page are there. A moment later they have said what they
// say as they come, and from then on a person chooses in them.
static void CEF_CALLBACK adminLoaded(cef_load_handler_t *, cef_browser_t *browser,
                                     cef_frame_t *frame, int) {
  Ref a{browser}, b{frame};
  if (!frame->is_main(frame) || !prefixed(userFree(frame->get_url(frame)), "devtools://"))
    return;
  cef_browser_host_t *host = browser->get_host(browser);
  int of = host ? host->get_opener_identifier(host) : 0;
  releaseCEF(host);
  for (auto &p : pages)
    if (of && p->identifier == of)
      p->toolsUntil = MIN(p->toolsUntil, g_get_monotonic_time() + 3 * G_USEC_PER_SEC);
}
static cef_load_handler_t *CEF_CALLBACK getAdminLoads(cef_client_t *) {
  return lend(adminLoads);
}
// No site becomes an app from there either: nothing here would list it. In the C
// API a missing predicate returns zero.
static std::set<int> appCommands;
static int CEF_CALLBACK adminCommand(cef_command_handler_t *, cef_browser_t *browser, int command,
                                     cef_window_open_disposition_t) {
  releaseCEF(browser);
  return appCommands.count(command);
}
static int CEF_CALLBACK adminMenuItem(cef_command_handler_t *, cef_browser_t *browser, int command) {
  releaseCEF(browser);
  return !appCommands.count(command);
}
static int CEF_CALLBACK adminPageIcon(cef_command_handler_t *,
                                      cef_chrome_page_action_icon_type_t icon) {
  return icon != CEF_CPAIT_PWA_INSTALL;
}
static int CEF_CALLBACK adminButton(cef_command_handler_t *, cef_chrome_toolbar_button_type_t) {
  return 1;
}
static cef_command_handler_t *CEF_CALLBACK getAdminCommands(cef_client_t *) {
  return lend(adminCommands);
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
// Whether one can open here, up to so many. A person is told where it cannot.
static bool hasWindows(const P &page, size_t most) {
  if (browserQuitting || (isolatedProfile && !g_getenv("MOONSHIP_TEST_BROWSER_WINDOWS")))
    return false;
  if (!bridged && admin.size() < most)
    return true;
  if (!testing)
    noticeSheet(browserOverlay(page), "Chromium needs a window",
                "Check the display or close another window of Chromium.");
  return false;
}
static void extensions(const P &page, bool manage) {
  if (!hasWindows(page, 8))
    return;
  // Private has none of its own: they are Default's, of the same computer.
  const std::string own = page->computer.empty() ? "default" : "@" + page->computer;
  withProfile(keepsNothing(page->profile) ? own : page->profile,
              [page, manage](cef_request_context_t *context, const std::string &) {
    if (browserQuitting) {
      releaseCEF(context);
      return;
    }
    cef_window_info_t info = {};
    info.size = sizeof(info);
    info.bounds = cef_rect_t{0, 0, 970, 700};
    info.runtime_style = CEF_RUNTIME_STYLE_CHROME;
    cef_browser_settings_t settings = {};
    settings.size = sizeof(settings);
    Wide url(manage ? "chrome://extensions/" : "https://chromewebstore.google.com/");
    auto *b = context ? fn_cef_browser_host_create_browser_sync(&info, lend(adminClient), url,
                                                                &settings, nullptr, context)
                      : nullptr;
    if (!b && !testing)
      noticeSheet(browserOverlay(page), "Could not open Chromium",
                  "The extension window could not be created.");
    releaseCEF(b);
  });
}

// Whether the desktop opens a key ring with its session, by the names
// Chromium knows. On any other a question for the ring's password may never
// be seen, and no page loads before it is answered.
static bool keyRing() {
  const char *session = g_getenv("XDG_CURRENT_DESKTOP");
  char **names = g_strsplit(session ? session : "", ":", -1);
  bool opens = false;
  for (char **name = names; *name; name++)
    for (const char *known : {"GNOME", "KDE", "Unity", "X-Cinnamon", "XFCE", "Pantheon", "Deepin",
                              "DDE", "UKUI", "COSMIC"})
      opens |= !g_ascii_strcasecmp(*name, known);
  g_strfreev(names);
  return opens;
}

static std::string startChromium() {
  if (started)
    return "";
  if (library || failed)
    return "Chromium failed to start. Restart Moonship.";
  std::string folder = libraryFolder();
  if (folder.empty())
    return "Cannot locate the Chromium host";
  std::string root = chromiumFolder("");
  if (root.empty())
    return isolatedProfile ? "Tests require a private runtime directory" : "Missing home directory";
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
  LOAD(cef_id_for_command_id_name);
  LOAD(cef_initialize);
  LOAD(cef_shutdown);
  LOAD(cef_run_message_loop);
  LOAD(cef_quit_message_loop);
  LOAD(cef_do_message_loop_work);
  LOAD(cef_browser_host_create_browser_sync);
  LOAD(cef_string_userfree_utf16_free);
  LOAD(cef_string_list_alloc);
  LOAD(cef_string_list_append);
  LOAD(cef_string_list_free);
  LOAD(cef_string_list_size);
  LOAD(cef_string_list_value);
#undef LOAD
  std::string why = loadProfiles();
  if (!why.empty())
    return why;

  init(client);
  init(adminClient);
  init(adminLife);
  init(adminLoads);
  init(adminCommands);
  init(application);
  init(process);
  application.value.get_browser_process_handler = getProcess;
  process.value.get_default_client = getAdminClient;
  adminClient.value.get_life_span_handler = getAdminLife;
  adminClient.value.get_load_handler = getAdminLoads;
  adminClient.value.get_command_handler = getAdminCommands;
  adminLife.value.on_after_created = adminCreated;
  adminLife.value.on_before_close = adminClosed;
  adminLoads.value.on_load_end = adminLoaded;
  adminCommands.value.on_chrome_command = adminCommand;
  adminCommands.value.is_chrome_app_menu_item_visible = adminMenuItem;
  adminCommands.value.is_chrome_app_menu_item_enabled = adminMenuItem;
  adminCommands.value.is_chrome_page_action_icon_visible = adminPageIcon;
  adminCommands.value.is_chrome_toolbar_button_visible = adminButton;
  for (const char *name : {"IDC_INSTALL_PWA", "IDC_CREATE_SHORTCUT", "IDC_OPEN_IN_PWA_WINDOW"})
    appCommands.insert(fn_cef_id_for_command_id_name(name));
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
  init(typing);
  init(observer);
  init(icons);
  icons.value.on_download_image_finished = iconCame;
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
  client.value.get_keyboard_handler = getTyping;
  life.value.on_before_popup = beforePopup;
  life.value.on_before_dev_tools_popup = beforeTools;
  life.value.on_after_created = afterCreated;
  life.value.on_before_close = beforeClose;
  display.value.on_title_change = titleChanged;
  display.value.on_address_change = addressChanged;
  display.value.on_favicon_urlchange = iconsNamed;
  display.value.on_cursor_change = cursorChanged;
  display.value.on_tooltip = tooltipChanged;
  loads.value.on_loading_state_change = loadingChanged;
  loads.value.on_load_start = loadStarted;
  loads.value.on_load_error = loadFailed;
  navigation.value.on_before_browse = beforeBrowse;
  navigation.value.on_open_urlfrom_tab = openFromTab;
  navigation.value.on_render_process_terminated = processEnded;
  navigation.value.get_auth_credentials = credentialsWanted;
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
  typing.value.on_key_event = keyLeft;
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
  // already uses, and leave the question for a name and a password to us: its
  // own wants a window of Chrome's, and ends the App with a page that has none.
  // The desktop takes the windows of Chromium's own for the App's, by the name
  // of its class. The key ring keeps the cookies' key where the desktop opens
  // it. Both test modes use a private profile and no key ring.
  char *args[] = {exe ? exe : (char *)"moonship",
                  (char *)"--no-first-run",
                  (char *)"--no-default-browser-check",
                  (char *)"--disable-background-networking",
                  (char *)"--disable-chrome-login-prompt",
                  (char *)"--gtk-version=4",
                  (char *)"--class=moonship",
                  (char *)platform.c_str(),
                  (char *)"--password-store=basic",
                  (char *)"--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1, EXCLUDE localhost",
                  nullptr};
  cef_main_args_t argv = {isolatedProfile ? 10 : keyRing() ? 8 : 9, args};
  cef_settings_t options = {};
  options.size = sizeof(options);
  options.no_sandbox = 0;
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
  // Chromium's own; each page is in what its profile's folder makes
  // (profiles.cc).
  options.cache_path = cachePath.s;
  options.persist_session_cookies = 1;
  options.browser_subprocess_path = helperPath.s;
  options.resources_dir_path = resources.s;
  options.locales_dir_path = localesPath.s;
  options.log_file = log.s;
  options.locale = locale.s;
  options.accept_language_list = languages.s;
  forgetFolders();
  started = fn_cef_initialize(&argv, &options, lend(application), nullptr);
  free(exe);
  if (started)
    soon(runBrowserLoop);
  else
    failed = true;
  return started ? "" : "Chromium initialization failed";
}

static void observePage(const P &page) {
  if (page->host && !page->observer)
    page->observer = page->host->add_dev_tools_message_observer(page->host, lend(observer));
}
// A page that Chromium has not made goes.
static void unlist(const P &page) {
  page->making = false;
  pages.erase(std::remove(pages.begin(), pages.end(), page), pages.end());
  removePane(page->number);
  if (selected == page)
    selected = nullptr;
  leftProfile(page);
  tell(page, PageClosed);
  checkTermination();
}
static void list(const P &page) {
  pages.push_back(page);
  // A page opened behind is nobody's current until it is shown.
  page->shown = page->origin.rfind("agent-background", 0) == 0 ? 0 : ++shows;
}
// Chromium has it. A page starts asleep: showing it or driving it wakes it.
static void begin(const P &page) {
  page->host->was_hidden(page->host, 1);
  page->ensureObserver();
}
static void watch(const P &page) {
  page->startObserving();
  const bool pressed = page->switchAgain;
  if (!page->look().empty())
    page->showLook(page->look());
  page->switchAgain = false;
  if (pressed)
    page->switchLook();
}
// Has Chromium make the page, in what the pages of its profile are made in.
static bool make(const P &page, cef_request_context_t *context) {
  cef_window_info_t info = {};
  info.size = sizeof(info);
  windowless(&info, page->width, page->height);
  cef_browser_settings_t settings = {};
  settings.size = sizeof(settings);
  settings.windowless_frame_rate = paneRefresh(browserOverlay(page));
  settings.background_color = 0xffffffff;
  P outer = adopting;
  adopting = page;
  cef_browser_t *browser = fn_cef_browser_host_create_browser_sync(
      &info, lend(client), Wide(page->address), &settings, nullptr, context);
  adopting = outer;
  if (browser && !page->browser)
    adopt(page, browser);
  else
    releaseCEF(browser);
  return page->browser && page->host;
}
// In its profile: with the first one there Chromium reads the profile's folder,
// which takes it some milliseconds. Until then the page has its number and its
// tab, and nothing in it.
static bool makeThere(const P &page, std::string &error) {
  struct Asked {
    bool over = false;
    std::string why;
  };
  auto asked = std::make_shared<Asked>();
  page->making = true;
  page->number = ++nextNumber;
  list(page);
  withProfile(page->profile, [page, asked](cef_request_context_t *context,
                                           const std::string &why) {
    // It closed before, or the App does.
    if (!page->making || browserQuitting) {
      releaseCEF(context);
      return;
    }
    page->making = false;
    if (context && make(page, context)) {
      begin(page);
      watch(page);
      present(page);
      return;
    }
    asked->why = context ? "Cannot create a browser page" : why;
    if (!asked->over)
      return;
    GtkWidget *overlay = browserOverlay(page);
    // One that came from another profile closed there: it can be opened again.
    rememberTab(page);
    unlist(page);
    if (!testing)
      noticeSheet(overlay, "Could not open the page", asked->why);
  });
  asked->over = true;
  error = asked->why;
  if (error.empty())
    return true;
  pages.erase(std::remove(pages.begin(), pages.end(), page), pages.end());
  return false;
}
static P newPage(GtkWidget *overlay, unsigned opener, const std::string &url, std::string &error,
                 bool internal, const std::string &origin, const std::string &profile) {
  if (browserQuitting) {
    error = "Moonship is closing";
    return nullptr;
  }
  if (!webURL(url) && url != "about:blank" && !internal && !writtenPages.count(url)) {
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
  page->opener = opener;
  page->origin = origin;
  page->address = url;
  page->internal = internal;
  page->overlay = overlay;
  page->profile = profile;
  page->computer = computerOf(profile);
  page->scale = paneScale(browserOverlay(page));
  if (selected) {
    page->width = selected->width;
    page->height = selected->height;
  }
  if (!makeThere(page, error))
    return nullptr;
  tell(page, PageOpened);
  return page;
}

void Page::ensureObserver() { observePage(shared_from_this()); }
void Page::wake() {
  commands++;
  if (!awake && host) {
    awake = rested = true;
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
// Takes the keys, now if it is shown or once it is.
void Page::focus() {
  if (!host && !making)
    return;
  selected = shared_from_this();
  focusWhenShown = true;
  present(selected);
}
void Page::reveal() { tell(shared_from_this(), PageShow); }
void Page::requestClose() {
  if (host)
    host->close_browser(host, 0);
  else if (making)
    unlist(shared_from_this());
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
}
void Page::zoom(int direction) {
  if (!host)
    return;
  zoomLevel = direction ? CLAMP(zoomLevel + direction * 0.5, -4.0, 5.0) : 0;
  host->set_zoom_level(host, zoomLevel);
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
  if (op == "light" || op == "dark" || op == "follow")
    return showLook(op == "follow" ? "" : op);
  if (op == "switch-look") {
    if (host)
      switchLook();
    else
      switchAgain = !switchAgain;
    return;
  }
  if (!host)
    return;
  P self = shared_from_this();
  selected = self;
  if ((op == "annotate" || op == "record" || op == "review" || op == "pick") && !testing &&
      attached && !paneHasFocus(number))
    focusPane(self, false);
  if (op == "annotate" && !attached) {
    markWhenShown = true;
    tell(self, PageShow);
  } else if (op == "annotate" || op == "record" || op == "review" || op == "discard" ||
             op == "unshare")
    capturePerform(self, op);
  else if (op == "back")
    browser->go_back(browser);
  else if (op == "forward")
    browser->go_forward(browser);
  else if (op == "reload")
    browser->reload(browser);
  else if (op == "mute" || op == "unmute")
    host->set_audio_muted(host, op == "mute");
  else if (op == "stop")
    browser->stop_load(browser);
  else if (op == "manage-extensions" || op == "visit-store")
    extensions(self, op == "manage-extensions");
  else if (op == "close-admin" && testing)
    closeAdmin();
  else if (op == "new")
    tell(self, PageNew);
  else if (op == "close")
    requestClose();
  else if (op == "tools")
    inspect();
  else if (op == "phone" || op == "tablet" || op == "fit") {
    size = op;
    if (op == "phone")
      previewWidth(390, 844);
    else if (op == "tablet")
      previewWidth(768, 1024);
    else
      previewWidth(0, 0);
  } else if (op == "pick")
    pickElement();
  else if (op == "copy" && webURL(address)) {
    if (!testing)
      gdk_clipboard_set_text(gdk_display_get_clipboard(gdk_display_get_default()),
                             address.c_str());
  } else if (op == "external" && webURL(address) && !isolatedProfile) {
    GtkUriLauncher *launcher = gtk_uri_launcher_new(address.c_str());
    gtk_uri_launcher_launch(launcher, browserWindow(self), nullptr, nullptr, nullptr);
    g_object_unref(launcher);
  }
}
// Developer Tools of the page, on what is at a point of it where one is given:
// whether they are there. CEF opens them in a window of Chromium's alone, never
// in one of our panes, and has that window in front where it is there already.
bool Page::inspect(const cef_point_t *at) {
  if (!host || (!host->has_dev_tools(host) && !hasWindows(shared_from_this(), kMaxPages)))
    return false;
  cef_window_info_t info = {};
  info.size = sizeof(info);
  cef_browser_settings_t settings = {};
  settings.size = sizeof(settings);
  host->show_dev_tools(host, &info, lend(adminClient), &settings, at);
  return host->has_dev_tools(host);
}

void browserNotice(const P &page, const std::string &message) {
  if (!testing)
    noticeSheet(browserOverlay(page), message, "");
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
        }
        g_free(pasted);
      },
      new std::weak_ptr<Page>(page));
}

// ---- Agents -------------------------------------------------------------

// Identity comes from the authenticated Terminal, which is a number on a
// computer: the empty name is this one. Names are display data supplied by
// the Sidebar, never a field supplied in a browser request.
static std::map<std::string, std::map<unsigned, std::string>> agentNames;

// Keep fast commands in sight for two seconds without telling the window
// of each poll. A long-running wait stays until its reply or cancellation.
struct BrowserAccess {
  unsigned terminal = 0, pending = 0;
  std::weak_ptr<Page> page;
  double last = 0;
  std::string operation;
  bool expiring = false;
};
static std::vector<std::shared_ptr<BrowserAccess>> accesses;
static void expire(const std::shared_ptr<BrowserAccess> &a) {
  a->expiring = false;
  if (a->pending)
    return;
  double left = a->last + 2 - monotonic();
  if (left <= 0) {
    accesses.erase(std::remove(accesses.begin(), accesses.end(), a), accesses.end());
    updateBrowserActivity(a->page.lock());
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
  page->lastAgent = terminalID;
  std::shared_ptr<BrowserAccess> a;
  for (auto &entry : accesses)
    if (entry->page.lock() == page && entry->terminal == terminalID) {
      a = entry;
      break;
    }
  bool fresh = !a;
  if (!a) {
    a = std::make_shared<BrowserAccess>();
    a->page = page;
    a->terminal = terminalID;
    accesses.push_back(a);
  }
  a->pending++;
  a->operation = op;
  if (fresh)
    updateBrowserActivity(page);
  return a;
}
// The Terminal that works with a page: one of the page's own computer.
static std::string actor(const P &page) {
  auto &names = agentNames[page->computer];
  auto name = names.find(page->operatorID);
  return (name == names.end() ? std::string("Terminal") : name->second) + " #" +
         std::to_string(page->operatorID);
}
// An agent has the pages of its own computer's browser and no others: the
// number of any other is no page to it.
static bool reaches(const std::string &computer, const P &page) {
  return page->host && page->computer == computer;
}
// The Terminals working with a page now, the one recording it first.
static std::vector<unsigned> agentActivity(const P &page) {
  std::vector<unsigned> ids;
  if (page && captureRecording(page) && captureRecorder(page))
    ids.push_back(captureRecorder(page));
  for (auto a = accesses.rbegin(); a != accesses.rend(); ++a)
    if ((*a)->page.lock() == page && std::find(ids.begin(), ids.end(), (*a)->terminal) == ids.end())
      ids.push_back((*a)->terminal);
  return ids;
}

// The page a Terminal means by "current": the one it opened that was shown
// last, or the only page shown, which it may only read.
static P agentPage(const std::string &computer, unsigned caller) {
  P own, only;
  int visible = 0;
  for (auto &p : pages) {
    if (!reaches(computer, p))
      continue;
    if (p->opener == caller && p->shown && (!own || p->shown > own->shown))
      own = p;
    if (p->attached) {
      visible++;
      only = p;
    }
  }
  return own ? own : visible == 1 ? only : nullptr;
}
template <typename Names = std::initializer_list<const char *>>
static bool listed(const std::string &value, const Names &names) {
  return std::find(names.begin(), names.end(), value) != names.end();
}

static void agentRequest(const std::string &computer, unsigned caller,
                         const std::vector<std::string> &args, Response reply) {
  const std::string cmd = args.empty() ? "" : args[0];
  if (browserQuitting || overlays.empty()) {
    reply("", "Moonship is closing");
    return;
  }
  if (cmd == "list" && args.size() == 1) {
    Json rows = Json::array();
    P active = agentPage(computer, caller);
    for (auto &p : pages) {
      if (!reaches(computer, p))
        continue;
      Json row = Json::object();
      row.set("page", p->number);
      row.set("terminal", p->opener);
      row.set("title", p->title);
      row.set("url", p->address);
      row.set("feedback", captureShared(p));
      row.set("recording", captureRecording(p));
      row.set("selected", p->attached);
      row.set("current", p == active);
      row.set("visible", p->attached);
      // By its id: the window says it by the name that whoever asks knows, and
      // whether it is open to that one.
      row.set("in", p->profile);
      rows.push(row);
    }
    reply(rows.dump(), "");
    return;
  }
  // open [--background] [--profile NAME] URL, the options in any order.
  bool background = false, opening = cmd == "open" && args.size() >= 2;
  std::string asked;
  for (size_t i = 1; opening && i + 1 < args.size(); i++) {
    if (args[i] == "--background" && !background)
      background = true;
    else if (args[i] == "--profile" && asked.empty() && i + 2 < args.size())
      asked = args[++i];
    else
      opening = false;
  }
  if (opening) {
    if (!webURL(args.back())) {
      reply("", "Expected an HTTP or HTTPS URL");
      return;
    }
    // In the profile the window says, which knows what is open to the agent;
    // for one of another computer in that one's browser.
    const std::string profile = !asked.empty()     ? profileNamed(asked)
                                : computer.empty() ? profileFor(caller)
                                                   : profileNamed("@" + computer);
    if (profile.empty() || computerOf(profile) != computer) {
      reply("", asked.empty() ? computer + " is not connected any more."
                              : "No browser profile is called " + asked +
                                    ". See moonship browser profiles.");
      return;
    }
    // In the browser of the agent's project, behind: never the keys.
    auto open = [profile, caller, args, background, reply] {
      std::string error;
      std::string origin = (background ? "agent-background " : "agent ") + std::to_string(caller);
      // The main window hears of it, and decides where it goes.
      P p = newPage(browserOverlay(nullptr), caller, args.back(), error, false, origin, profile);
      if (!p) {
        reply("", error);
        return;
      }
      finishAccess(beginAccess(caller, p, "open"));
      reply(std::to_string(p->number) + "\n", "");
    };
    // Its number is told once there is a page to work with.
    std::string error = startChromium();
    if (!error.empty()) {
      reply("", error);
      return;
    }
    withProfile(profile, [open, reply](cef_request_context_t *context, const std::string &why) {
      releaseCEF(context);
      if (context)
        open();
      else
        reply("", why);
    });
    return;
  }
  if (args.size() < 2) {
    reply("", "See moonship browser help for the command and page id");
    return;
  }
  bool useCurrent = args[1] == "current";
  P active = useCurrent ? agentPage(computer, caller) : nullptr;
  std::vector<P> all = pages;
  for (auto &p : all) {
    if (!reaches(computer, p) ||
        (useCurrent ? active != p : args[1] != std::to_string(p->number)))
      continue;
    if (useCurrent && caller != p->opener &&
        !listed(cmd, {"feedback", "attachment", "snapshot", "text", "wait", "wait-text", "picked",
                      "console", "network", "screenshot", "fullpage"})) {
      reply("", "Use the numeric page id from browser list to act on a page another terminal "
                "opened.");
      return;
    }
    bool plain = !cmd.empty() && cmd.size() <= 24 &&
                 cmd.find_first_not_of("abcdefghijklmnopqrstuvwxyz-") == std::string::npos;
    std::string op = plain ? cmd : "request";
    bool capture = listed(cmd, {"feedback", "attachment", "record"});
    if (!capture && p->response) {
      reply("", "Page is busy with " + actor(p) + ". Retry after it finishes.");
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
    return;
  }
  reply("", useCurrent ? "No unique current page. Use browser list and specify a page id."
                       : "No such page. Use browser list for open pages.");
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
__attribute__((visibility("default"))) void moonship_browser_submit_v2(const char *computer,
                                                                       unsigned owner,
                                                                       const void *input,
                                                                       size_t length, int fd);
__attribute__((visibility("default"))) const char *
moonship_browser_action_v2(void *raw, const char *action, void (*callback)(void *, unsigned, unsigned));
}

// An agent's command, from Terminal `owner` of `computer`: empty for this
// one. The bytes belong to Rust for the duration of the call only.
void moonship_browser_submit_v2(const char *computer, unsigned owner, const void *input,
                                size_t length, int fd) {
  struct Request {
    std::string computer;
    unsigned owner;
    int fd;
    std::string bytes;
  };
  auto *request = new Request{computer ? computer : "", owner, fd, std::string()};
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
        agentRequest(r->computer, r->owner, args,
                     [fd](const std::string &body, const std::string &error) {
                       answer(fd, body, error);
                     });
        return G_SOURCE_REMOVE;
      },
      request, [](gpointer data) { delete (Request *)data; });
}

// The App asks both loops to stop on the GTK thread. Force closing the
// pages completes asynchronously, while Chromium still dispatches work.
static void stopBrowserLoop() {
  if (browserQuitting)
    return;
  browserQuitting = true;
  if (!started)
    return;
  closeDeadline = g_get_monotonic_time() + 5 * G_USEC_PER_SEC;
  closeAdmin();
  for (auto &page : std::vector<P>(pages)) {
    page->cancel("Moonship is closing");
    if (page->host)
      page->host->close_browser(page->host, 1);
    else if (page->making)
      unlist(page);
  }
  checkTermination();
  // Keep shutdown bounded even if a renderer never acknowledges the close.
  if (inBrowserLoop)
    after(5000, leaveBrowserLoop);
}

// GTK has returned. A quit queued with the first open may have prevented
// the idle from entering Chromium at all. Drain just those early closes
// without starting a nested GTK loop or dispatching new App events.
static void quitChromium() {
  if (!started)
    return;
  stopBrowserLoop();
  auto left = [] { return !pages.empty() || !admin.empty(); };
  while (left() && g_get_monotonic_time() < closeDeadline) {
    fn_cef_do_message_loop_work();
    g_usleep(2000);
  }
  started = false;
  closeProfiles();
  // Chromium must not end while one is open, as one that still asks whether its
  // page may be left. It goes with the App then.
  if (!left())
    fn_cef_shutdown();
}

static std::string actionResult;
const char *moonship_browser_action_v2(void *raw, const char *action,
                                       void (*callback)(void *, unsigned, unsigned)) {
  if (!action)
    return nullptr;
  auto *overlay = (GtkWidget *)raw;
  // Each window that shows pages, once.
  if (!strncmp(action, "bind", 4)) {
    if (!raw || !GTK_IS_OVERLAY(raw))
      return nullptr;
    if (std::find(overlays.begin(), overlays.end(), overlay) != overlays.end())
      return "bound";
    if (!notifyPane) {
      notifyPane = callback;
      testing = !strcmp(action, "bind-test");
      isolatedProfile = testing || !strcmp(action, "bind-window-test");
      nextNumber = g_random_int_range(100000, 1000000);
    }
    installOverlay(overlay);
    overlays.push_back(overlay);
    return "bound";
  }
  if (!strcmp(action, "unbind")) {
    unbind(overlay);
    return "ok";
  }
  if (!notifyPane)
    return nullptr;
  if (!strcmp(action, "stop-loop")) {
    stopBrowserLoop();
    return "ok";
  }
  if (!strcmp(action, "quit")) {
    quitChromium();
    return "ok";
  }
  if (browserQuitting)
    return nullptr;
  if (!strncmp(action, "layout", 6)) {
    applyLayout(overlay, action);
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
  P page = tokens.size() > 1 ? numbered(tokens[1]) : nullptr;
  // The card's colour, which the address row is of.
  if (op == "color" && tokens.size() == 5) {
    setPaneColor(atof(tokens[1].c_str()) / 255, atof(tokens[2].c_str()) / 255,
                 atof(tokens[3].c_str()) / 255);
    return "ok";
  }
  // The keys a person gave commands of the window themselves.
  if (op == "keys") {
    setChords(tokens);
    return "ok";
  }
  // Whether it is recorded, then the Terminals working with it.
  if (op == "activity") {
    actionResult = page && captureRecording(page) ? "1" : "0";
    for (unsigned terminal : agentActivity(page))
      actionResult += " " + std::to_string(terminal);
    return actionResult.c_str();
  }
  // The agents by their Terminals: "agents ID=NAME …" of this computer,
  // "agents-on COMPUTER ID=NAME …" of another.
  if (op == "agents" || (op == "agents-on" && tokens.size() > 1)) {
    std::map<unsigned, std::string> names;
    for (auto &pair : tokens) {
      size_t eq = pair.find('=');
      if (eq == std::string::npos || pair.find('=', eq + 1) != std::string::npos)
        continue;
      int id = atoi(pair.substr(0, eq).c_str());
      if (id > 0)
        names[(unsigned)id] = pair.substr(eq + 1);
    }
    agentNames[op == "agents" ? "" : tokens[1]] = names;
    return "ok";
  }
  // What this host can do beside the rest, for the window to offer.
  if (op == "features")
    return "profiles import computers files";
  if (op == "profiles") {
    actionResult = setProfiles(request.substr(op.size()));
    return actionResult.c_str();
  }
  // The computers whose browsers are used here: their folders and doors.
  if (op == "computers") {
    actionResult = setComputers(request.substr(op.size()));
    return actionResult.c_str();
  }
  if (op == "computer-of") {
    actionResult = page ? page->computer : "";
    return actionResult.c_str();
  }
  // Where a profile keeps what it has, made or not: nothing for Private.
  if (op == "folder" && tokens.size() == 2) {
    actionResult = profileFolder(tokens[1]);
    return actionResult.c_str();
  }
  // The profile of the page an agent means: "page-profile COMPUTER TERMINAL
  // PAGE", "-" for this computer. Nothing where that is no page of its
  // computer's.
  if (op == "page-profile" && tokens.size() == 4) {
    const std::string computer = tokens[1] == "-" ? "" : tokens[1];
    P meant = tokens[3] == "current"
                  ? agentPage(computer, (unsigned)strtoul(tokens[2].c_str(), nullptr, 10))
                  : numbered(tokens[3]);
    actionResult = meant && reaches(computer, meant) ? meant->profile : "";
    return actionResult.c_str();
  }
  // Cookies brought from another browser into a profile: "ok" once they are on
  // their way, else why they are not.
  if (op == "cookies") {
    actionResult = startChromium();
    if (actionResult.empty())
      actionResult = importCookies(request.substr(op.size()))
                         ? "ok"
                         : "The browser takes the cookies of another profile. Try again in a "
                           "moment.";
    return actionResult.c_str();
  }
  if (op == "cookies-result") {
    actionResult = importResult();
    return actionResult.c_str();
  }
  if (op == "typed")
    return page && page->typed ? "1" : "";
  // Its computer is there again: what could not be loaded is, once more.
  if (op == "retry" && tokens.size() == 2) {
    for (auto &p : std::vector<P>(pages))
      if (p->unloaded && reaches(tokens[1], p))
        p->browser->reload(p->browser);
    return "ok";
  }
  if (op == "state" && page) {
    Json state = Json::object();
    state.set("profile", page->profile);
    state.set("typed", page->typed);
    state.set("look", page->look());
    actionResult = state.dump();
    return actionResult.c_str();
  }
  if (op == "focus-terminal") {
    focusTerminal(overlay);
    return "ok";
  }
  if (op == "drag-on" || op == "drag-off") {
    setPanesDragging(op == "drag-on" ? overlay : nullptr);
    return "ok";
  }
  // What the window drew over its pages, "over MENU x,y,width,height,round …"
  // in points from its top left, and whether a menu of its is open. All of it
  // at once: what it does not name is over none any more.
  if (op == "over") {
    std::vector<Cut> cuts;
    for (size_t i = 2; i < tokens.size(); i++) {
      gchar **parts = g_strsplit(tokens[i].c_str(), ",", -1);
      if (g_strv_length(parts) >= 4) {
        auto number = [&](guint at) { return at < g_strv_length(parts) ? g_ascii_strtod(parts[at], nullptr) : 0.0; };
        Cut cut;
        cut.x = number(0), cut.y = number(1), cut.width = number(2), cut.height = number(3), cut.round = number(4);
        if (cut.width > 0 && cut.height > 0)
          cuts.push_back(cut);
      }
      g_strfreev(parts);
    }
    setPanesOver(overlay, tokens.size() > 1 && tokens[1] == "1", cuts);
    return "ok";
  }
  if (op == "title") {
    actionResult = page ? tabName(page) : "New Page";
    return actionResult.c_str();
  }
  if (op == "address") {
    actionResult = page ? page->address : "";
    return actionResult.c_str();
  }
  if (op == "origin") {
    actionResult = page ? page->origin : "";
    return actionResult.c_str();
  }
  if (op == "icon") {
    actionResult = page ? page->icon : "";
    return actionResult.c_str();
  }
  // What holds of a page now, for its menu.
  if (op == "menu" && page) {
    actionResult = page->size;
    if (!page->look().empty())
      actionResult += " " + page->look();
    if (webURL(page->address))
      actionResult += " web";
    if (page->picking)
      actionResult += " picking";
    if (captureRecording(page))
      actionResult += " recording";
    if (captureBusy(page))
      actionResult += " busy";
    if (captureDraft(page))
      actionResult += " draft";
    if (captureShared(page))
      actionResult += " shared";
    return actionResult.c_str();
  }
  if (op == "close" && page) {
    page->requestClose();
    return "ok";
  }
  // One that goes on in a window elsewhere closes here at once: its site is
  // not asked, and it does not open again here.
  if (op == "drop" && page) {
    page->elsewhere = true;
    if (page->host)
      page->host->close_browser(page->host, 1);
    else
      page->requestClose();
    return "ok";
  }
  if (op == "focus" && page) {
    page->focus();
    return "ok";
  }
  if (op == "perform" && page && tokens.size() == 3) {
    page->perform(tokens[2]);
    return "ok";
  }
  // From its window to this one, as it is: a page, or where one closed
  // lately was, to come back here.
  if (op == "take" && tokens.size() == 2) {
    if (page)
      take(page, overlay);
    else
      takeClosed((unsigned)strtoul(tokens[1].c_str(), nullptr, 10), overlay);
    return "ok";
  }
  // The page that would open again: the number it had. "closed @NAME" is of
  // that computer's browser.
  if (op == "closed") {
    actionResult = closedLast(overlay, tokens.size() > 1 ? computerOf(tokens[1]) : "");
    return actionResult.c_str();
  }
  // A page again in another profile, at its address and from its opener: "move
  // PAGE PROFILE" answers the new page's number, and the old one closes at
  // once: the window looked whether something was typed in it. A cleared
  // profile's pages come back so, signed out. From one computer's browser into
  // another's no Terminal there opened it.
  if (op == "move" && page && tokens.size() == 3) {
    const std::string profile = profileNamed(tokens[2]);
    std::string error;
    P p = profile.empty()
              ? nullptr
              : newPage(page->overlay, computerOf(profile) == page->computer ? page->opener : 0,
                        page->address.empty() ? "about:blank" : page->address, error, false, "",
                        profile);
    if (!p)
      return nullptr;
    if (!page->look().empty())
      p->showLook(page->look());
    page->elsewhere = true;
    if (page->host)
      page->host->close_browser(page->host, 1);
    else
      page->requestClose();
    actionResult = std::to_string(p->number);
    return actionResult.c_str();
  }
  // A page opened from a Terminal: its number. "open-in PROFILE FROM URL" and
  // "new-in PROFILE FROM" open it in a profile; else it is the one of the
  // Terminal's project, or the default. "show" is "open" for a file the window
  // wrote.
  bool file = op == "show" || op == "show-in";
  bool named = op == "open-in" || op == "show-in" || op == "new-in";
  bool blank = op == "new" || op == "new-in";
  if (op == "open" || op == "show" || blank || op == "reopen" || named) {
    const size_t from = named ? 2 : 1;
    unsigned opener =
        tokens.size() > from ? (unsigned)strtoul(tokens[from].c_str(), nullptr, 10) : 0;
    std::string url = "about:blank";
    std::string profile = !named              ? profileFor(opener)
                          : tokens.size() > 1 ? profileNamed(tokens[1])
                                              : "";
    if (op == "open" || op == "open-in" || file) {
      if (tokens.size() < from + 2)
        return nullptr;
      size_t skip = op.size() + 1;
      for (size_t i = 1; i <= from; i++)
        skip += tokens[i].size() + 1;
      url = request.substr(skip);
      if (file && prefixed(url, "file:///"))
        writtenPages.insert(url);
    }
    // In the profile it had. A page of another computer never goes out from
    // this one: with its computer gone it does not open.
    std::string look;
    if (op == "reopen") {
      std::string had;
      url = reopenAddress(overlay, tokens.size() > 2 ? computerOf(tokens[2]) : "", had, look);
      if (url.empty())
        return nullptr;
      const std::string still = profileNamed(had);
      profile = still.empty() && computerOf(had).empty() ? profile : still;
    }
    if (profile.empty())
      return nullptr;
    std::string error;
    P p = newPage(overlay, opener, url, error, false, "", profile);
    if (!p) {
      if (!testing)
        noticeSheet(overlay, "Could not open Chromium", error);
      else
        g_printerr("moonship: browser: %s\n", error.c_str());
      return nullptr;
    }
    if (!look.empty())
      p->showLook(look);
    // A blank page takes the keys in its address once it is shown.
    p->focusWhenShown = blank;
    actionResult = std::to_string(p->number);
    return actionResult.c_str();
  }
  // What follows is the window's and Chromium's state for the tests: asked
  // by "testing-state", or with a click. "state" with a page in front is
  // that page's own, above.
  bool clicked = false;
  if (testing && op.compare(0, 6, "click-") == 0) {
    selected = page;
    clicked = page && testClick(page, op.substr(6));
    if (!clicked)
      return nullptr;
  }
  if (!testing)
    return "ok";
  P shown = page;
  Json state = Json::object();
  bool inside = !shown || shown->overlay == overlay;
  if (shown && shown->placed && gtk_widget_get_width(overlay) > 0)
    inside = inside && shown->frame.x >= 0 && shown->frame.y >= 0 &&
             shown->frame.x + shown->frame.width <= gtk_widget_get_width(overlay) &&
             shown->frame.y + shown->frame.height <= gtk_widget_get_height(overlay);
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
  state.set("opener", shown ? shown->opener : 0u);
  state.set("size", shown ? shown->size : "");
  state.set("picking", shown && shown->picking);
  state.set("recording", shown && captureRecording(shown));
  state.set("capturing", shown && (shown->markWhenShown || captureBusy(shown)));
  state.set("draft", shown && captureDraft(shown));
  state.set("reviewing", shown && captureReviewing(shown));
  // What the mark-up window's "…" offers, a dim one in brackets, and how
  // large a pixel of the picture is in it.
  Json choices = Json::array();
  if (shown)
    for (auto &item : captureChoices(shown))
      choices.push(item.separator ? "-" : item.disabled ? "(" + item.label + ")" : item.label);
  state.set("choices", choices);
  state.set("scale", shown ? captureScale(shown) : 0);
  state.set("feedback", shown && captureShared(shown));
  state.set("failure", shown ? captureFailure(shown) : "");
  state.set("dragging", panesDragging() != nullptr);
  // What is cut out of it for what the window drew over it, and whether a
  // menu of the window's has the presses.
  Json cuts = Json::array();
  for (auto &cut : shown ? cutsOf(shown) : std::vector<Cut>()) {
    Json one = Json::array();
    for (double part : {cut.x, cut.y, cut.width, cut.height, cut.round})
      one.push(part);
    cuts.push(one);
  }
  state.set("cuts", cuts);
  state.set("menuOpen", menuOver(overlay));
  state.set("clicked", clicked);
  state.set("terminalResponder", terminalFocused(overlay));
  state.set("started", started);
  state.set("page", shown ? shown->number : 0);
  std::string activity;
  for (unsigned terminal : agentActivity(shown))
    activity += (activity.empty() ? "" : " ") + std::to_string(terminal);
  state.set("activity", activity);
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
  state.set("tools", shown && shown->host && shown->host->has_dev_tools(shown->host));
  int resting = 0;
  for (auto &p : pages)
    resting += !p->awake;
  state.set("asleep", resting);
  actionResult = state.dump();
  return actionResult.c_str();
}
