// The native browser adapter is loaded only by Moonship's graphical App.
// Every Page, widget and CEF call lives on the GTK main thread.
#pragma once
#include <gtk/gtk.h>

#include <deque>
#include <functional>
#include <map>
#include <memory>
#include <string>
#include <vector>

#include "include/capi/cef_app_capi.h"
#include "include/capi/cef_browser_capi.h"
#include "include/capi/cef_client_capi.h"

// A JSON value. Chromium's own parser needs the framework, which stays
// unloaded until the first page.
struct Json {
  enum Type { Null, Bool, Number, String, Array, Object };
  Type type = Null;
  bool b = false;
  double n = 0;
  std::string s;
  std::vector<Json> a;
  std::vector<std::pair<std::string, Json>> o;

  Json() {}
  Json(bool v) : type(Bool), b(v) {}
  Json(int v) : type(Number), n(v) {}
  Json(unsigned v) : type(Number), n(v) {}
  Json(long v) : type(Number), n((double)v) {}
  Json(unsigned long v) : type(Number), n((double)v) {}
  Json(double v) : type(Number), n(v) {}
  Json(const char *v) : type(String), s(v ? v : "") {}
  Json(const std::string &v) : type(String), s(v) {}
  static Json array() {
    Json j;
    j.type = Array;
    return j;
  }
  static Json object() {
    Json j;
    j.type = Object;
    return j;
  }
  static const Json null;

  const Json &operator[](const char *key) const;
  bool has(const char *key) const;
  Json &set(const std::string &key, Json value);
  Json &push(Json value);
  void erase(const char *key);
  bool isString() const { return type == String; }
  bool isNumber() const { return type == Number; }
  bool isObject() const { return type == Object; }
  bool isArray() const { return type == Array; }
  bool isNull() const { return type == Null; }
  bool isTrue() const { return type == Bool && b; }
  const std::string &str() const { return s; }
  double num() const { return type == Number ? n : 0; }
  std::string dump() const;
  void dump(std::string &out) const;
  static bool parse(const char *data, size_t length, Json &out);
};

// An empty error is success. The data may be a PNG or a movie.
typedef std::function<void(const std::string &data, const std::string &error)> Response;
typedef std::function<void(const Json &result, const std::string &error)> Completion;

// What the browser tells the window of a page, by its number. Kept in
// sync with app/window/pages.rs. The window decides where each page goes
// and gives its rectangle in points. Chromium never resizes a Terminal.
enum PageNews {
  PageOpened = 1,
  PageTitle,
  PageClosed,
  PagePressed,
  PageActivity,
  PageShow,
  PageNew,
  PageReconcile,
  // Something was typed in a page, or it was read anew: asked by `state`.
  PageState,
  // Cookies brought into a profile were written: told with page 0, asked by
  // `cookies-result`.
  PageImported = 11,
  // Ctrl-W was typed in it: the window closes it as its tab's cross does.
  PageClose = 12,
  // Keys of the window typed in a page, told with the number of their command,
  // and a key let go there: which one is in the bits above the first eight.
  PageCommand = 13,
  PageReleased = 14
};

// The address row replaces the toolbar Chrome draws in its own windows.
enum { kToolbar = 38, kDefaultWidth = 1024, kDefaultHeight = 720, kMaxPages = 100 };

// A site, or a proxy before it, that lets nobody in without a name and a
// password: where that is, as its person reads it, and whether others on the
// way there can read them too.
struct SignIn {
  struct _cef_auth_callback_t *callback;
  std::string place;
  bool proxy, open;
};

struct Capture;
struct Page : std::enable_shared_from_this<Page> {
  cef_browser_t *browser = nullptr;
  cef_browser_host_t *host = nullptr;
  cef_registration_t *observer = nullptr;
  int number = 0, identifier = -1;
  // The window that has it, and where that one shows it, in points from its
  // top left, with the card's bottom corners it reaches: 1 the left, 2 the
  // right.
  GtkWidget *overlay = nullptr;
  bool placed = false;
  GdkRectangle frame = {0, 0, 0, 0};
  unsigned corners = 0;
  std::string title, address, status;
  // The pictures that its site names for its tab, the one Chromium is asked
  // for among them, and what came of it: width, height and pixels.
  std::vector<std::string> icons;
  size_t iconAsked = 0;
  std::string icon;
  // The profile it is in, as the window says it, and the other computer whose
  // browser that is of: empty for this one's.
  std::string profile = "default", computer;
  // Whether Chromium still reads that profile's folder, before it has the page;
  // whether something was typed in it since it loaded; whether its last load
  // failed; and whether it goes on elsewhere, in another window or in another
  // profile, so that it closes here for good.
  bool making = false, typed = false, unloaded = false, elsewhere = false;
  // The Terminal it was opened from, how it came, its size and when it was
  // last shown.
  unsigned opener = 0, operatorID = 0, lastAgent = 0;
  std::string origin, size = "fit";
  // What it was told of its medium last, as Chromium's own command has it: the
  // person's choice of a light or a dark system is in it, beside what an agent
  // asked for. Whether it tells what it sees of that; the sessions that say it
  // after Developer Tools, and whether one more is on its way; and until when
  // those tools take it away as they come, and whether it is asked just now.
  // Whether a press on its button waits for what it sees, and one more after it,
  // which one in a page that Chromium still makes does too. How often it was
  // told of its medium.
  Json medium;
  bool looksOut = false, joining = false, asking = false;
  bool switching = false, switchAgain = false;
  unsigned words = 0;
  std::vector<std::string> lookSessions;
  gint64 toolsUntil = 0;
  unsigned long shown = 0;
  bool focusWhenShown = false, markWhenShown = false, reportedRecording = false;
  bool loading = false, back = false, forward = false;
  // Only the pages the window shows are attached. The others sleep and
  // keep no pixels.
  bool attached = false, awake = false, internal = false;
  // It has rested since an agent's input last waited for it.
  bool rested = false;
  int width = kDefaultWidth, height = kDefaultHeight - kToolbar;
  double scale = 1, zoomLevel = 0;
  GdkTexture *texture = nullptr, *popup = nullptr;
  GBytes *pixels = nullptr;
  int pixelWidth = 0, pixelHeight = 0;
  cef_rect_t popupRect = {0, 0, 0, 0};
  bool popupShown = false;
  unsigned long painted = 0;
  std::string selection, cursor, tooltip;
  cef_rect_t caret = {0, 0, 0, 0};
  int commands = 0;
  unsigned long rest = 0;

  // What the page had counted of presses and keys before the one it is given
  // undrawn: that is told as done if the page counted it.
  Json undrawn;
  std::string objectGroup;
  int picked = 0;
  bool picking = false;
  std::deque<Json> console, network;
  Completion pending;
  int serial = 0;
  // The window's own questions that wait for an answer, by their ids.
  std::map<int, Completion> asked;
  Response response;
  unsigned long generation = 0;
  std::unique_ptr<Capture> capture;
  int found = 0, foundAt = 0;
  // Who waits for a name and a password, the first the one that is asked for.
  std::deque<SignIn> signIns;

  Page();
  ~Page();
  void ensureObserver();
  void perform(const std::string &action);
  void focus();
  void reveal();
  void requestClose();
  bool inspect(const cef_point_t *at = nullptr);
  bool focusLocation();
  void navigate(const std::string &typed);
  void zoom(int direction);
  void find(const std::string &text, bool forward, bool next);
  void stopFinding();
  void wake();
  void settle();

  // Control
  void inspection(const char *method, const Json &params, const std::string &session = "");
  void ask(const char *method, const Json &params, Completion done);
  bool answered(int id, bool success, const void *bytes, size_t length);
  void pickElement();
  void stopPicking();
  void previewWidth(int width, int height);
  // What it is told of the system instead of how that looks: "light" or "dark",
  // empty for nothing.
  std::string look() const;
  void showLook(const std::string &look);
  Json mediumWith(const std::string &look) const;
  void tellLook();
  void tookMedium(const Json &next);
  void tellMedium(const Json &next);
  unsigned nextWord();
  void switchLook();
  void seen(std::function<void(const std::string &look)> done, bool again);
  void speakLast();
  void watchLook();
  void lookSeen(const std::string &look, bool fresh);
  void startObserving();
  void cancel(const std::string &reason);
  void received(const Json &result, const std::string &error);
  void observe(const std::string &event, const Json &info);
  void run(const std::vector<std::string> &arguments, Response reply);
  void act(const std::vector<std::string> &arguments);
  void finish(const std::string &data, const std::string &error);
  void result(const Json &value);
  bool send(const char *method, const Json &params);
  void call(const char *method, const Json &params, Completion done);
  void simple(const char *method, const Json &params);
  void evaluate(const std::string &expression, std::function<void(const Json &)> done);
  void own(const std::string &expression, std::function<void(const Json &)> done);
  void whenDrawn(std::function<void(const Json &undrawn)> act, int again);
  void waitFor(const std::string &selector, bool any, bool text);
  void point(const Json &point, bool hover);
  void element(const std::string &selector, const std::string &action, const std::string &value);
  void key(const std::string &key);
  void snapshot();
  void capturePNG(const Json &params);
  void describeSelection(int node, Json item);
};
typedef std::shared_ptr<Page> P;

// browser.cc
extern bool browserQuitting;
const std::vector<P> &allPages();
P selectedPage();
void selectPage(const P &page);
void tell(const P &page, PageNews news);
// Cookies brought into a profile were written, or could not be.
void tellImported();
void tellKey(GtkWidget *overlay, unsigned command, guint keycode);
// A page's capture or selection changed: the window hears of a recording.
void refreshTabs(const P &page);
void updateBrowserActivity(const P &page);
bool browserTesting();
bool browserIsolated();
bool browserStarted();
bool browserBridged();
void browserNotice(const P &page, const std::string &message);
bool webURL(const std::string &url);
bool webDocument(const std::string &url);
unsigned after(unsigned milliseconds, std::function<void()> work);
void soon(std::function<void()> work);
// Runs the work off the main thread, then the result on it.
void offMain(std::function<std::function<void()>()> work);
std::string text(const cef_string_t *s);
std::u16string wide(const std::string &utf8);
struct Wide {
  std::u16string value;
  cef_string_t s;
  explicit Wide(const std::string &utf8) : value(wide(utf8)) {
    s.str = value.empty() ? nullptr : &value[0];
    s.length = value.size();
    s.dtor = nullptr;
  }
  operator const cef_string_t *() const { return &s; }
};
void retainCEF(void *p);
void releaseCEF(void *p);
std::string userFree(cef_string_userfree_t s);
// A folder in the one where Chromium keeps what pages leave, or that one.
std::string chromiumFolder(const std::string &name);
// A function of Chromium's library, once that is loaded.
void *chromiumFunction(const char *name);
std::string hostName(const std::string &url);
std::string tabName(const P &page);
double monotonic();
// The window a page is in, or else the main one.
GtkWidget *browserOverlay(const P &page);
// Gives the place that is asked for a name and a password, or none of either.
void answerSignIn(const P &page, bool given, const std::string &name, const std::string &password);
std::string uuid();
void exportSelection(const P &page);
void pasteClipboard(const P &page);
cef_string_list_t stringList(const std::vector<std::string> &values);
void freeStringList(cef_string_list_t list);

// view.cc
void installOverlay(GtkWidget *overlay);
void showPane(const P &page, const GdkRectangle &frame, unsigned corners);
void leavePane(const P &page);
void removePane(unsigned number);
bool paneAttached(const P &page);
bool paneHasFocus(unsigned number);
void focusPane(const P &page, bool location);
bool focusAddress(const P &page);
void redrawPage(const P &page);
void syncToolbar(const P &page);
void setPageCursor(const P &page);
void setPageTooltip(const P &page);
void setPaneColor(double r, double g, double b);
void setChords(const std::vector<std::string> &words);
bool keyUnused(const P &page, const cef_key_event_t &event);
void paneColor(double &r, double &g, double &b);
// What a window drew over its pages, in points from its top left: each place
// as x, y, width, height and round. It is cut out of them, as they lie over
// the window's own view; and while a menu of its is open, every press goes
// through them to it.
struct Cut {
  double x = 0, y = 0, width = 0, height = 0, round = 0;
};
void setPanesOver(GtkWidget *overlay, bool menu, const std::vector<Cut> &cuts);
void forgetOver(GtkWidget *overlay);
// What is cut out of a page, from its own top left; whether a menu is open.
std::vector<Cut> cutsOf(const P &page);
bool menuOver(GtkWidget *overlay);
// The window a tab is dragged in, if any.
void setPanesDragging(GtkWidget *overlay);
GtkWidget *panesDragging();
bool testClick(const P &page, const std::string &identifier);
double paneScale(GtkWidget *overlay);
int paneRefresh(GtkWidget *overlay);
bool terminalFocused(GtkWidget *overlay);
void noticeSheet(GtkWidget *overlay, const std::string &message, const std::string &detail);
GtkWindow *browserWindow(const P &page);
void showContextMenu(const P &page, struct _cef_context_menu_params_t *params,
                     struct _cef_menu_model_t *model,
                     struct _cef_run_context_menu_callback_t *callback);
void showScriptDialog(const P &page, int kind, const std::string &message, const std::string &value,
                      struct _cef_jsdialog_callback_t *callback);
void closeScriptDialog(const P &page);
void moveScriptDialog(const P &page);
// The window that asks for a page's first one of `signIns`, once.
void showSignIn(const P &page);
void closeSignIn(const P &page);
void moveSignIn(const P &page);
void showFileDialog(const P &page, int mode, const std::string &title, const std::string &path,
                    struct _cef_file_dialog_callback_t *callback);
void imeRange(const P &page);
std::string locationText(const P &page);
struct MenuItem {
  std::string label, action;
  std::function<void()> run;
  bool separator = false, checked = false, disabled = false;
  // Its key, as GTK writes one ("<Control>s"), and a line under its name.
  std::string key, line;
};
// The closed callback tells whether an item ran.
void popupMenu(GtkWidget *widget, double x, double y, const std::vector<MenuItem> &items,
               std::function<void(bool)> closed = nullptr);
// The menu of a "…" at the end of a window's foot: over it, its end at the
// button's, which stays lit while it is open.
void popupOver(GtkWidget *button, const std::vector<MenuItem> &items);
// What Chromium's own menu would offer that a page without one needs.
std::vector<MenuItem> browserMenu(const P &page);
void drawIcon(cairo_t *cr, const std::string &name, double x, double y, double size);

// capture.cc
bool captureBusy(const P &page);
bool captureRecording(const P &page);
bool captureDraft(const P &page);
bool captureReviewing(const P &page);
std::vector<MenuItem> captureChoices(const P &page);
double captureScale(const P &page);
bool captureShared(const P &page);
long captureSeconds(const P &page);
unsigned captureRecorder(const P &page);
std::string captureFailure(const P &page);
void capturePerform(const P &page, const std::string &op);
void captureAgent(const P &page, const std::vector<std::string> &args, unsigned caller,
                  Response reply);
void captureHide(const P &page);
void captureDismiss(const P &page);
void captureReattach(const P &page);
void captureRevoke(const P &page);
void capturePainted(const P &page);
bool captureTest(const P &page, const std::string &action);
bool flattenPNG(const std::string &png, std::string &out);
// Addresses of pages closed lately, the last first to come back: in the
// window that had the page, and in the browser it was in.
void rememberTab(const P &page);
std::string closedLast(GtkWidget *overlay, const std::string &computer);
std::string reopenAddress(GtkWidget *overlay, const std::string &computer, std::string &profile,
                          std::string &look);
void takeClosed(unsigned number, GtkWidget *overlay);
void leaveClosed(GtkWidget *overlay, GtkWidget *to);
