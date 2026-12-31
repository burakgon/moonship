// Page-scoped operations over Chromium's DevTools channel. Neither HTTP
// debugging nor a browser-wide DevTools endpoint is exposed to clients.
#include "page.h"

#include <climits>
#include <cmath>
#include <cstring>
#include <set>

static Json obj(std::initializer_list<std::pair<const char *, Json>> fields) {
  Json o = Json::object();
  for (auto &field : fields)
    o.set(field.first, field.second);
  return o;
}
static std::string literal(const std::string &s) { return Json(s).dump(); }

static bool integer(const std::string &s, int min, int max, int &out) {
  if (s.empty() || s.size() > 12)
    return false;
  size_t digits = s[0] == '-' || s[0] == '+' ? 1 : 0;
  if (digits == s.size() || s.find_first_not_of("0123456789", digits) != std::string::npos)
    return false;
  long n = strtol(s.c_str(), nullptr, 10);
  if (n < min || n > max)
    return false;
  out = (int)n;
  return true;
}

// Methods which act on the page. Exclude arbitrary target attachment,
// profile management, filesystem access, downloads and browser-wide control.
static bool permitted(const std::string &method, const Json &params) {
  static const std::set<std::string> methods = {
      "Accessibility.getFullAXTree",
      "Accessibility.getPartialAXTree",
      "Accessibility.queryAXTree",
      "DOM.getDocument",
      "DOM.querySelector",
      "DOM.querySelectorAll",
      "DOM.getBoxModel",
      "DOM.getOuterHTML",
      "DOM.describeNode",
      "DOM.resolveNode",
      "DOM.getNodeForLocation",
      "DOM.scrollIntoViewIfNeeded",
      "DOM.focus",
      "DOMSnapshot.captureSnapshot",
      "CSS.enable",
      "CSS.getComputedStyleForNode",
      "CSS.getMatchedStylesForNode",
      "DOM.enable",
      "DOM.disable",
      "Input.dispatchKeyEvent",
      "Input.dispatchMouseEvent",
      "Input.insertText",
      "Input.dispatchTouchEvent",
      "Input.synthesizeScrollGesture",
      "Emulation.setDeviceMetricsOverride",
      "Emulation.clearDeviceMetricsOverride",
      "Emulation.setTouchEmulationEnabled",
      "Emulation.setEmulatedMedia",
      "Emulation.setGeolocationOverride",
      "Emulation.clearGeolocationOverride",
      "Emulation.setTimezoneOverride",
      "Emulation.setLocaleOverride",
      "Emulation.setUserAgentOverride",
      "Emulation.setCPUThrottlingRate",
      "Page.enable",
      "Page.captureScreenshot",
      "Page.getNavigationHistory",
      "Page.navigateToHistoryEntry",
      "Page.getFrameTree",
      "Page.getLayoutMetrics",
      "Page.reload",
      "Page.stopLoading",
      "Page.handleJavaScriptDialog",
      "Network.enable",
      "Network.getResponseBody",
      "Network.setCacheDisabled",
      "Network.emulateNetworkConditions",
      "Network.setBypassServiceWorker",
      "Network.setBlockedURLs",
      "Performance.enable",
      "Performance.getMetrics",
      "Runtime.enable",
      "Runtime.evaluate",
      "Runtime.callFunctionOn",
      "Runtime.getProperties",
      "Runtime.releaseObject",
      "Runtime.awaitPromise",
      "Runtime.releaseObjectGroup",
      "Browser.getVersion"};
  if (method == "Page.navigate")
    return params["url"].isString() && webURL(params["url"].str());
  return methods.count(method) != 0;
}

// What would put this computer's clipboard into the page, for an agent of
// another to read there: an editing command, the keys that paste, and the
// middle button, which gives what was selected last.
static bool pastes(const std::string &method, const Json &params) {
  if (method == "Input.dispatchMouseEvent")
    return params["button"].str() == "middle";
  if (method != "Input.dispatchKeyEvent")
    return false;
  if (params.has("commands"))
    return true;
  const int held = (int)params["modifiers"].num(), code = (int)params["windowsVirtualKeyCode"].num();
  const std::string &key = params["key"].str(), &place = params["code"].str();
  const bool v = code == 86 || key == "v" || key == "V" || place == "KeyV";
  const bool insert = code == 45 || key == "Insert" || place == "Insert" || place == "Numpad0";
  return ((held & (2 | 4)) && v) || ((held & 8) && insert);
}

static void append(std::deque<Json> &records, Json record) {
  if (records.size() >= 100)
    records.pop_front();
  records.push_back(std::move(record));
}

static std::string shortText(const Json &value) {
  if (!value.isString())
    return "";
  const std::string &s = value.str();
  if (s.size() <= 2048 || g_utf8_strlen(s.c_str(), -1) <= 2048)
    return s;
  return s.substr(0, g_utf8_offset_to_pointer(s.c_str(), 2048) - s.c_str());
}
static const Json &first(const Json &a, const Json &b) { return a.isNull() ? b : a; }

// Tells what the page sees of the system's look, as it begins and when that
// changes. Developer Tools put their own choice in the place of any other, that
// of nothing too, as they open and on each new page.
static const char lookWorld[] = "Moonship look";
// Why there is no answer from a page that hangs.
static const char unanswered[] = "Chromium gave no answer";
static const char lookScript[] =
    "(() => { const send = globalThis.__moonshipLook;"
    "if (window !== top || typeof send !== 'function' || globalThis.__moonshipDark) return;"
    "const dark = globalThis.__moonshipDark = matchMedia('(prefers-color-scheme: dark)');"
    "const say = how => send(how + (dark.matches ? 'dark' : 'light'));"
    "say('new '); dark.addEventListener('change', () => say('')); })()";

// Inspection belongs to the human. Its DevTools ids are separate from
// the one in-flight CLI command so a hover cannot consume an agent reply.
// No two are alike: of what a page is told while it is on its way somewhere,
// as each that another page opened is at first, Chromium passes on only the
// first of those with one id.
static int inspectionID() {
  static int last;
  last = last % 99999999 + 1;
  return 1000000000 + last;
}
static bool dispatch(const Page &page, int id, const char *method, const Json &params,
                     const std::string &session) {
  Json message = obj({{"id", id}, {"method", method}, {"params", params}});
  if (!session.empty())
    message.set("sessionId", session);
  std::string words = message.dump();
  return page.host && page.host->send_dev_tools_message(page.host, words.data(), words.size());
}
void Page::inspection(const char *method, const Json &params, const std::string &session) {
  dispatch(*this, inspectionID(), method, params, session);
}
// The same with an answer, for `done` on the main thread. Chromium may give it
// before this returns. A page that hangs or died gives none: after 15 seconds
// it is not waited for any more.
void Page::ask(const char *method, const Json &params, Completion done) {
  int id = inspectionID();
  asked[id] = std::move(done);
  std::weak_ptr<Page> weak = shared_from_this();
  auto over = [weak, id](const char *why) {
    P self = weak.lock();
    if (!self || !self->asked.count(id))
      return;
    Completion done = std::move(self->asked[id]);
    self->asked.erase(id);
    done(Json::object(), why);
  };
  if (dispatch(*this, id, method, params, ""))
    after(15000, [over] { over(unanswered); });
  else
    over("Chromium rejected the command");
}
// Whether this answers one of those. An answer too large is none.
bool Page::answered(int id, bool success, const void *bytes, size_t length) {
  auto it = asked.find(id);
  if (it == asked.end())
    return false;
  Completion done = std::move(it->second);
  asked.erase(it);
  auto value = std::make_shared<Json>();
  success = success && length <= 1024 * 1024 && Json::parse((const char *)bytes, length, *value);
  // Leave CEF's observer before anything more is sent.
  P self = shared_from_this();
  soon([self, done, value, success] {
    if (self->host)
      done(success ? *value : Json::object(), success ? "" : "Chromium command failed");
  });
  return true;
}
void Page::previewWidth(int w, int h) {
  if (!w) {
    inspection("Emulation.clearDeviceMetricsOverride", Json::object());
    return;
  }
  double fit = MIN(1.0, MIN(width / (double)w, height / (double)h));
  inspection("Emulation.setDeviceMetricsOverride",
             obj({{"width", w},
                  {"height", h},
                  {"deviceScaleFactor", 1},
                  {"scale", MAX(0.05, fit)},
                  {"mobile", false}}));
}
std::string Page::look() const {
  std::string look;
  for (auto &feature : medium["features"].a)
    if (feature["name"].str() == "prefers-color-scheme") {
      const std::string &value = feature["value"].str();
      look = value == "light" || value == "dark" ? value : "";
    }
  return look;
}
// The same medium with another look. Chromium is told all of it at once: each
// such command takes the place of the one before.
Json Page::mediumWith(const std::string &look) const {
  Json features = Json::array();
  for (auto &feature : medium["features"].a)
    if (feature["name"].str() != "prefers-color-scheme")
      features.push(feature);
  if (!look.empty())
    features.push(obj({{"name", "prefers-color-scheme"}, {"value", look}}));
  return obj({{"media", medium["media"].str()}, {"features", features}});
}
void Page::tellLook() {
  inspection("Emulation.setEmulatedMedia", medium);
  if (!lookSessions.empty())
    inspection("Emulation.setEmulatedMedia", medium, lookSessions.back());
}
void Page::tookMedium(const Json &next) {
  medium = next;
  if (look().empty()) {
    for (auto &session : lookSessions)
      inspection("Target.detachFromTarget", obj({{"sessionId", session}}));
    lookSessions.clear();
  } else if (host) {
    if (!looksOut) {
      looksOut = true;
      inspection("Runtime.addBinding",
                 obj({{"name", "__moonshipLook"}, {"executionContextName", lookWorld}}));
      inspection("Page.addScriptToEvaluateOnNewDocument",
                 obj({{"source", lookScript}, {"worldName", lookWorld}, {"runImmediately", true}}));
    }
    if (!lookSessions.empty())
      inspection("Emulation.setEmulatedMedia", medium, lookSessions.back());
    else if (host->has_dev_tools(host))
      speakLast();
    watchLook();
  }
  tell(shared_from_this(), PageState);
}
// One more word to it of its medium: each counts from the moment it is said. A
// press that still waits for what the page sees has no say after it.
unsigned Page::nextWord() {
  switching = switchAgain = false;
  return ++words;
}
// It holds from one address to the next, until the person says otherwise. A
// page that Chromium has not made yet is told as it begins.
void Page::showLook(const std::string &look) {
  nextWord();
  Json next = mediumWith(look);
  inspection("Emulation.setEmulatedMedia", next);
  tookMedium(next);
}
// What it sees of the system's look now: "light" or "dark", and empty where it
// does not say. In a world of our own, for a site can have its scripts be told
// something else. That world goes with the document: asked just as another one
// came, it is asked `again`.
void Page::seen(std::function<void(const std::string &look)> done, bool again) {
  std::weak_ptr<Page> weak = shared_from_this();
  Completion sees = [weak, done, again](const Json &result, const std::string &error) {
    P self = weak.lock();
    if (!error.empty() && error != unanswered && again && self) {
      self->seen(done, false);
      return;
    }
    const Json &dark = result["result"]["value"];
    done(dark.type != Json::Bool ? "" : dark.b ? "dark" : "light");
  };
  ask("Page.getFrameTree", Json::object(), [weak, sees](const Json &tree, const std::string &error) {
    P self = weak.lock();
    if (!self || !error.empty()) {
      sees(Json::object(), error);
      return;
    }
    self->ask("Page.createIsolatedWorld",
              obj({{"frameId", tree["frameTree"]["frame"]["id"].str()}, {"worldName", lookWorld}}),
              [weak, sees](const Json &world, const std::string &error) {
                P self = weak.lock();
                if (!self || !error.empty()) {
                  sees(Json::object(), error);
                  return;
                }
                self->ask("Runtime.evaluate",
                          obj({{"expression", "matchMedia('(prefers-color-scheme: dark)').matches"},
                               {"contextId", world["executionContextId"]},
                               {"silent", true},
                               {"returnByValue", true}}),
                          sees);
              });
  });
}
// The other of the two, for whoever tests a site in both. Where that is what
// the page sees without a choice, nothing is chosen for it any more. Pressed
// again before the page said what it sees, it is the other of that then. What
// somebody chooses by name meanwhile stands.
void Page::switchLook() {
  if (switching) {
    switchAgain = !switchAgain;
    return;
  }
  const std::string had = look();
  // What a session of its own said for it goes a moment later than the rest.
  const unsigned rest = lookSessions.empty() ? 0 : 100;
  if (!had.empty())
    showLook("");
  switching = true;
  const unsigned word = words;
  std::weak_ptr<Page> weak = shared_from_this();
  after(rest, [weak, had, word] {
    P self = weak.lock();
    if (!self || self->words != word)
      return;
    self->seen([weak, had, word](const std::string &sees) {
      P self = weak.lock();
      if (!self || self->words != word)
        return;
      const bool again = self->switchAgain;
      self->switching = self->switchAgain = false;
      const std::string from = had.empty() ? sees : had, to = from == "dark" ? "light" : "dark";
      if (!from.empty() && sees != to)
        self->showLook(to);
      if (again)
        self->switchLook();
    }, true);
  });
}
// Has the look come after what Developer Tools say of it. On every new page
// Chromium takes up what each of its sessions said in the order they began, and
// theirs began after this one: that they say nothing would be the last word,
// from the page's first line on. So one more session of ours says it.
void Page::speakLast() {
  if (joining || !host)
    return;
  joining = true;
  std::weak_ptr<Page> weak = shared_from_this();
  ask("Target.getTargetInfo", Json::object(), [weak](const Json &info, const std::string &) {
    P self = weak.lock();
    if (!self)
      return;
    self->ask("Target.attachToTarget",
              obj({{"targetId", info["targetInfo"]["targetId"].str()}, {"flatten", true}}),
              [weak](const Json &result, const std::string &) {
                P self = weak.lock();
                if (!self)
                  return;
                self->joining = false;
                const std::string &session = result["sessionId"].str();
                if (!session.empty() && !self->look().empty())
                  self->lookSessions.push_back(session);
                else if (!session.empty())
                  self->inspection("Target.detachFromTarget", obj({{"sessionId", session}}));
                if (!self->look().empty())
                  self->tellLook();
              });
  });
}
// Developer Tools are opening: a moment later they say that they want no look of
// their own, once, and a page out of sight behind them tells of nothing that
// changes. So it is asked until then.
void Page::watchLook() {
  if (asking || !host || look().empty() || g_get_monotonic_time() >= toolsUntil)
    return;
  asking = true;
  std::weak_ptr<Page> weak = shared_from_this();
  seen([weak](const std::string &sees) {
    P self = weak.lock();
    if (!self)
      return;
    if (!sees.empty() && !self->look().empty() && sees != self->look() &&
        g_get_monotonic_time() < self->toolsUntil) {
      self->toolsUntil = MIN(self->toolsUntil, g_get_monotonic_time() + G_USEC_PER_SEC);
      self->speakLast();
    }
    after(200, [weak] {
      if (P self = weak.lock()) {
        self->asking = false;
        self->watchLook();
      }
    });
  }, false);
}
// The page sees another look than was chosen for it, as it begins or suddenly.
// Developer Tools took it away on a new page, or as they went. What a person
// chooses in them while they are open is the page's look from then on.
void Page::lookSeen(const std::string &sees, bool fresh) {
  if (look().empty() || sees == look() || !host)
    return;
  if (!host->has_dev_tools(host))
    tellLook();
  else if (fresh)
    speakLast();
  else if (!joining && g_get_monotonic_time() >= toolsUntil)
    showLook(sees);
}
// The same for an agent, which is answered once Chromium has it, and counts then:
// one that it refuses says nothing. What was said since then came after it.
void Page::tellMedium(const Json &next) {
  P self = shared_from_this();
  const unsigned word = words;
  call("Emulation.setEmulatedMedia", next,
       [self, next, word](const Json &result, const std::string &error) {
         if (!error.empty()) {
           self->cancel(error);
           return;
         }
         if (self->words == word) {
           self->nextWord();
           self->tookMedium(next);
         }
         self->result(result);
       });
}
void Page::stopPicking() {
  if (!picking)
    return;
  picking = false;
  inspection("Overlay.setInspectMode", obj({{"mode", "none"}}));
  inspection("Overlay.disable", Json::object());
  refreshTabs(shared_from_this());
}
void Page::pickElement() {
  if (picking) {
    stopPicking();
    return;
  }
  picking = true;
  picked = 0;
  inspection("DOM.enable", Json::object());
  inspection("Overlay.enable", Json::object());
  inspection("Overlay.setInspectMode",
             obj({{"mode", "searchForNode"},
                  {"highlightConfig",
                   obj({{"showInfo", true},
                        {"showStyles", true},
                        {"contentColor", obj({{"r", 51}, {"g", 132}, {"b", 255}, {"a", 0.25}})},
                        {"borderColor", obj({{"r", 51}, {"g", 132}, {"b", 255}, {"a", 0.9}})}})}}));
  refreshTabs(shared_from_this());
}

// When the page was loaded, and how many presses, keys and changes of text
// it counted since. What went into a frame of its own is not in it.
static const std::string countScript =
    "[performance.timeOrigin,...['pointerdown','keydown','beforeinput'].map("
    "e=>performance.eventCounts.get(e)||0)]";

void Page::finish(const std::string &data, const std::string &reason) {
  if (undrawn.isArray() && reason.empty()) {
    std::string before = undrawn.dump();
    undrawn = Json::null;
    P self = shared_from_this();
    own(countScript, [self, before, data](const Json &now) {
      if (now.dump() == before)
        self->cancel("The page is not drawn yet and may not have taken this. Check it before "
                     "retrying.");
      else
        self->finish(data, "");
    });
    return;
  }
  undrawn = Json::null;
  if (!objectGroup.empty()) {
    inspection("Runtime.releaseObjectGroup", obj({{"objectGroup", objectGroup}}));
    objectGroup.clear();
  }
  Response done = std::move(response);
  response = nullptr;
  pending = nullptr;
  generation++;
  if (done)
    done(data, reason);
}
void Page::cancel(const std::string &reason) {
  finish("", reason.empty() ? "Browser command failed" : reason);
}
void Page::result(const Json &value) { finish(value.dump(), ""); }
bool Page::send(const char *method, const Json &params) {
  serial = serial % 500000000 + 1;
  std::string request = obj({{"id", serial}, {"method", method}, {"params", params}}).dump();
  bool sent = host && host->send_dev_tools_message(host, request.data(), request.size());
  if (!sent)
    cancel("Chromium rejected the command");
  return sent;
}
// Tells once in each document that something was typed there. A page can go on
// in another profile, or one of another computer in another window, where it
// loads anew: what was typed does not go along.
static const char typedScript[] =
    "(() => { const send = window.__moonshipTyped;"
    "if (typeof send !== 'function' || window.__moonshipTyping) return;"
    "window.__moonshipTyping = 1;"
    "const heard = e => { if (!e.isTrusted) return; removeEventListener('input', heard, true);"
    "try { send('1'); } catch (x) {} };"
    "addEventListener('input', heard, true); })()";

void Page::startObserving() {
  send("Runtime.enable", Json::object());
  send("Network.enable", Json::object());
  // The script of a new document runs only while its page is observed.
  send("Page.enable", Json::object());
  send("Runtime.addBinding", obj({{"name", "__moonshipTyped"}}));
  send("Page.addScriptToEvaluateOnNewDocument",
       obj({{"source", typedScript}, {"runImmediately", true}}));
}
void Page::call(const char *method, const Json &params, Completion completion) {
  if (!response || !host)
    return;
  if (!webDocument(address) && strcmp(method, "Page.navigate")) {
    cancel("This command requires a web page");
    return;
  }
  pending = std::move(completion);
  send(method, params);
}
void Page::received(const Json &result, const std::string &error) {
  Completion callback = std::move(pending);
  pending = nullptr;
  // Leave CEF's observer before sending a follow-up or closing the page.
  unsigned long mine = generation;
  P self = shared_from_this();
  auto value = std::make_shared<Json>(result);
  soon([self, mine, callback, value, error] {
    if (self->generation != mine || !self->response || !callback)
      return;
    callback(*value, error);
  });
}
void Page::observe(const std::string &event, const Json &info) {
  if (event.compare(0, 8, "Overlay.") == 0) {
    if (!picking)
      return;
    if (event == "Overlay.inspectNodeRequested")
      picked = (int)info["backendNodeId"].num();
    P self = shared_from_this();
    soon([self] { self->stopPicking(); });
  } else if (event == "Runtime.consoleAPICalled") {
    std::string line;
    int count = 0;
    for (auto &item : info["args"].a) {
      const Json &value = first(item["value"], item["description"]);
      if (value.isNull())
        continue;
      if (count++)
        line += " ";
      line += shortText(value.isString() ? value : Json(value.dump()));
      if (count == 8)
        break;
    }
    append(console, obj({{"type", info["type"].isString() ? info["type"] : Json("log")},
                         {"text", shortText(Json(line))}}));
  } else if (event == "Runtime.exceptionThrown") {
    const Json &detail = info["exceptionDetails"];
    append(console, obj({{"type", "exception"},
                         {"text", shortText(first(detail["exception"]["description"],
                                                  detail["text"]))}}));
  } else if (event == "Network.responseReceived") {
    const Json &res = info["response"];
    std::string address;
    GUri *uri = g_uri_parse(res["url"].str().c_str(), G_URI_FLAGS_PARSE_RELAXED, nullptr);
    if (uri) {
      char *bare = g_uri_join(G_URI_FLAGS_NONE, g_uri_get_scheme(uri), nullptr, g_uri_get_host(uri),
                              g_uri_get_port(uri), g_uri_get_path(uri), nullptr, nullptr);
      address = bare ? bare : "";
      g_free(bare);
      g_uri_unref(uri);
    }
    append(network, obj({{"requestId", info["requestId"].isString() ? info["requestId"] : Json("")},
                         {"status", res["status"].isNumber() ? res["status"] : Json(0)},
                         {"url", shortText(Json(address))}}));
  } else if (event == "Network.loadingFailed") {
    append(network, obj({{"requestId", info["requestId"].isString() ? info["requestId"] : Json("")},
                         {"error", shortText(info["errorText"])}}));
  } else if (event == "Runtime.bindingCalled" && info["name"].str() == "__moonshipLook") {
    const std::string &said = info["payload"].str();
    const bool fresh = said.rfind("new ", 0) == 0;
    const std::string sees = fresh ? said.substr(4) : said;
    P self = shared_from_this();
    if (sees == "light" || sees == "dark")
      soon([self, sees, fresh] { self->lookSeen(sees, fresh); });
  } else if (event == "Runtime.bindingCalled" && info["name"].str() == "__moonshipTyped" && !typed) {
    typed = true;
    tell(shared_from_this(), PageState);
  }
}

void Page::simple(const char *method, const Json &params) {
  P self = shared_from_this();
  call(method, params, [self](const Json &result, const std::string &error) {
    if (!error.empty())
      self->cancel(error);
    else
      self->result(result);
  });
}
void Page::evaluate(const std::string &expression, std::function<void(const Json &)> done) {
  P self = shared_from_this();
  call("Runtime.evaluate",
       obj({{"expression", expression}, {"awaitPromise", true}, {"returnByValue", true}}),
       [self, done](const Json &result, const std::string &error) {
         const Json &exception = result["exceptionDetails"];
         if (!error.empty() || !exception.isNull()) {
           const Json &why = first(exception["exception"]["description"], exception["text"]);
           self->cancel(!error.empty() ? error : why.isString() ? why.str() : "JavaScript failed");
           return;
         }
         done(first(result["result"]["value"], result["result"]["unserializableValue"]));
       });
}
void Page::waitFor(const std::string &selector, bool any, bool inText) {
  if (!response || !browser)
    return;
  unsigned long mine = generation;
  P self = shared_from_this();
  auto retry = [self, mine, selector, any, inText] {
    after(80, [self, mine, selector, any, inText] {
      if (self->generation == mine)
        self->waitFor(selector, any, inText);
    });
  };
  if (browser->is_loading(browser)) {
    retry();
    return;
  }
  if (!any && !webDocument(address)) {
    finish("", "");
    return;
  }
  std::string js = "document.readyState === 'complete' && location.href !== 'about:blank'";
  if (any)
    js = inText ? "!!document.body?.innerText.includes(" + literal(selector) + ")"
                : "Array.from(document.querySelectorAll(" + literal(selector) +
                      ")).some(e=>e.checkVisibility({opacityProperty:true,visibilityProperty:"
                      "true})&&e.getClientRects().length>0)";
  evaluate(js, [self, retry](const Json &value) {
    if (value.isTrue())
      self->result(Json(true));
    else
      retry();
  });
}
// What the page says to an expression in Moonship's own world, where its
// changes to what is read there do not reach: null where it could not be
// asked.
void Page::own(const std::string &expression, std::function<void(const Json &)> done) {
  P self = shared_from_this();
  call("Page.getFrameTree", Json::object(),
       [self, expression, done](const Json &tree, const std::string &) {
         const Json &frame = tree["frameTree"]["frame"]["id"];
         if (!frame.isString()) {
           done(Json::null);
           return;
         }
         self->call("Page.createIsolatedWorld",
                    obj({{"frameId", frame}, {"worldName", "Moonship elements"}}),
                    [self, expression, done](const Json &world, const std::string &) {
                      const Json &context = world["executionContextId"];
                      if (!context.isNumber()) {
                        done(Json::null);
                        return;
                      }
                      self->call("Runtime.evaluate",
                                 obj({{"expression", expression},
                                      {"contextId", context},
                                      {"awaitPromise", true},
                                      {"returnByValue", true}}),
                                 [done](const Json &answer, const std::string &) {
                                   done(answer["result"]["value"]);
                                 });
                    });
       });
}
// A page that rests behind another is not drawn, and neither is what it
// loads meanwhile. From when that could be drawn until it is, Chromium drops
// each press and key and still answers as if the page had it. An agent's
// command wakes the page: `act` waits for what it holds to be drawn once.
//
// Where nothing is drawn in five seconds, the page's stylesheet may be long
// in coming, and it takes input meanwhile. `act` then gets what the page had
// counted before, to tell whether it did.
void Page::whenDrawn(std::function<void(const Json &undrawn)> act, int again) {
  P self = shared_from_this();
  bool kept = !rested;
  rested = false;
  // The second frame begins once the first is made, and a page that was busy
  // until its time was up gets a moment more for them. One that took a press
  // or a key since it was woken takes more. Text says nothing: Chromium does
  // not drop it.
  own("performance.getEntriesByType('paint').length>0" +
          (kept ? "||" + countScript + ".slice(1,3).some(n=>n)" : std::string()) +
          "||new Promise(done=>{setTimeout(()=>setTimeout(()=>done(" + countScript +
          "),200),4800);requestAnimationFrame(()=>requestAnimationFrame(()=>done(true)))})",
      [self, act, again](const Json &answer) {
        if (!answer.isNull()) {
          act(answer.isArray() ? answer : Json::null);
          return;
        }
        // As another page comes in there is for a moment none to ask.
        if (!again) {
          self->cancel("Chromium could not reach the page");
          return;
        }
        unsigned long mine = self->generation;
        after(50, [self, act, again, mine] {
          if (self->generation == mine)
            self->whenDrawn(act, again - 1);
        });
      });
}
void Page::point(const Json &at, bool hover) {
  if (!at.isArray() || at.a.size() != 2 || !at.a[0].isNumber() || !at.a[1].isNumber()) {
    cancel("No visible target. Check the snapshot and any overlays.");
    return;
  }
  Json p = obj({{"x", at.a[0]}, {"y", at.a[1]}, {"type", "mouseMoved"}});
  if (hover) {
    simple("Input.dispatchMouseEvent", p);
    return;
  }
  p.set("type", "mousePressed");
  p.set("button", "left");
  p.set("clickCount", 1);
  P self = shared_from_this();
  call("Input.dispatchMouseEvent", p, [self, p](const Json &, const std::string &error) {
    if (!error.empty()) {
      self->cancel(error);
      return;
    }
    Json up = p;
    up.set("type", "mouseReleased");
    self->simple("Input.dispatchMouseEvent", up);
  });
}

// Resolve once. Both CSS selectors and snapshot references pass the
// same visibility and hit tests before dispatching native Chromium input.
void Page::element(const std::string &selector, const std::string &action,
                   const std::string &value) {
  bool node = !selector.empty() && selector[0] == '@';
  int ref = 0;
  if (node && !integer(selector.substr(1), 1, INT_MAX, ref)) {
    cancel("Expected @ followed by the snapshot node id");
    return;
  }
  std::string expression = "document.querySelector(" + literal(selector) + ")";
  std::string group = "moonship-" + std::to_string(generation);
  objectGroup = group;
  Json params = node ? obj({{"backendNodeId", ref}, {"objectGroup", group}})
                     : obj({{"expression", expression}, {"objectGroup", group}});
  P self = shared_from_this();
  call(node ? "DOM.resolveNode" : "Runtime.evaluate", params,
       [self, node, action, value](const Json &r, const std::string &error) {
         const Json &object = r[node ? "object" : "result"]["objectId"];
         bool thrown = !r["exceptionDetails"].isNull();
         if (!error.empty() || !object.isString() || thrown) {
           self->cancel(!error.empty() ? error
                        : thrown       ? "Invalid selector"
                                       : "No matching element. Take a fresh snapshot.");
           return;
         }
         static const char *fn =
             "function(op,v){"
             "const e=this;if(!e.isConnected)throw Error('Element no longer on page');"
             "if(op==='text')return (e.innerText??e.textContent?? '').slice(0,131072);"
             "e.scrollIntoView({block:'center',inline:'center',behavior:'instant'});"
             "if(!e.checkVisibility({opacityProperty:true,visibilityProperty:true}))throw "
             "Error('Element is hidden');"
             "if(op!=='hover' && "
             "(e.matches(':disabled')||e.closest('[aria-disabled=true]')))throw Error('Element "
             "is disabled');"
             "const "
             "r=e.getBoundingClientRect(),x=(Math.max(0,r.left)+Math.min(innerWidth,r.right))/2,"
             "y=(Math.max(0,r.top)+Math.min(innerHeight,r.bottom))/2;"
             "if(!e.contains(e.getRootNode().elementFromPoint(x,y)))throw Error('Element is "
             "covered');"
             "if(op==='fill'){"
             " if(e.readOnly||!e.matches('textarea,input:is([type=text],[type=email],[type=url],["
             "type=tel],[type=search],[type=password],:not([type]))'))throw Error('Expected an "
             "editable text field');"
             // Background documents can have an active input without matching :focus.
             // Check the target in its own document or shadow root before sending text.
             " e.focus();if(e.getRootNode().activeElement!==e)throw Error('Could not focus the "
             "field');"
             " e.select();return true;}"
             "if(op==='select'){"
             " if(!(e instanceof HTMLSelectElement))throw Error('Expected a select menu');"
             " const o=[...e.options].find(o=>o.value===v&&!o.matches(':disabled'));"
             " if(!o)throw Error('No enabled option with that value');"
             " e.value=v;for(const t of ['input','change'])e.dispatchEvent(new "
             "Event(t,{bubbles:true}));return true;}"
             "if(window!==top)throw Error('Use frame-specific coordinates for embedded frames');"
             "return [x,y]}";
         Json arguments = Json::array();
         arguments.push(obj({{"value", action}}));
         arguments.push(obj({{"value", value}}));
         self->call("Runtime.callFunctionOn",
                    obj({{"objectId", object},
                         {"functionDeclaration", fn},
                         {"arguments", arguments},
                         {"returnByValue", true}}),
                    [self, action, value](const Json &result, const std::string &err) {
                      const Json &exception = result["exceptionDetails"];
                      if (!err.empty() || !exception.isNull()) {
                        const Json &why = exception["exception"]["description"];
                        self->cancel(!err.empty()     ? err
                                     : why.isString() ? why.str()
                                                      : "Cannot use element");
                        return;
                      }
                      const Json &answer = result["result"]["value"];
                      if (action == "fill") {
                        if (!value.empty())
                          self->simple("Input.insertText", obj({{"text", value}}));
                        else
                          self->key("Backspace");
                      } else if (action == "text" || action == "select")
                        self->result(answer);
                      else
                        self->point(answer, action == "hover");
                    });
       });
}
void Page::key(const std::string &name) {
  static const std::map<std::string, int> codes = {
      {"Enter", 13},     {"Tab", 9},         {"Escape", 27},    {"Backspace", 8},
      {"Delete", 46},    {"ArrowLeft", 37},  {"ArrowUp", 38},   {"ArrowRight", 39},
      {"ArrowDown", 40}, {"Home", 36},       {"End", 35},       {"PageUp", 33},
      {"PageDown", 34},  {"Space", 32}};
  auto code = codes.find(name);
  if (code == codes.end()) {
    cancel("Use type for text or cdp Input.dispatchKeyEvent for other keys");
    return;
  }
  Json p = obj({{"type", "keyDown"},
                {"key", name == "Space" ? " " : name.c_str()},
                {"code", name},
                {"windowsVirtualKeyCode", code->second}});
  if (name == "Enter")
    p.set("text", "\r");
  if (name == "Space")
    p.set("text", " ");
  P self = shared_from_this();
  call("Input.dispatchKeyEvent", p, [self, p](const Json &, const std::string &error) {
    if (!error.empty()) {
      self->cancel(error);
      return;
    }
    Json up = p;
    up.set("type", "keyUp");
    up.erase("text");
    self->simple("Input.dispatchKeyEvent", up);
  });
}
void Page::snapshot() {
  P self = shared_from_this();
  call("Accessibility.getFullAXTree", Json::object(),
       [self](const Json &r, const std::string &error) {
         if (!error.empty()) {
           self->cancel(error);
           return;
         }
         static const std::set<std::string> kept = {"disabled", "checked",  "expanded", "selected",
                                                    "focused",  "required", "pressed",  "readonly",
                                                    "invalid",  "level"};
         static const std::set<std::string> states = {"checked", "expanded", "selected",
                                                      "pressed"};
         Json nodes = Json::array();
         for (auto &n : r["nodes"].a) {
           if (n["ignored"].isTrue() || !n["backendDOMNodeId"].isNumber())
             continue;
           const Json &role = n["role"]["value"];
           if (role.isString() && (role.str() == "InlineTextBox" || role.str() == "generic"))
             continue;
           Json entry =
               obj({{"id", "@" + std::to_string((long)n["backendDOMNodeId"].num())},
                    {"role", role.isString() ? role : Json("")},
                    {"name", shortText(n["name"]["value"])}});
           for (auto &property : n["properties"].a) {
             const Json &key = property["name"];
             if (!key.isString() || !kept.count(key.str()))
               continue;
             const Json &value = property["value"]["value"];
             bool off = value.isNull() || (value.isString() && value.str() == "false") ||
                        (value.type == Json::Bool && !value.b);
             if (!off || (states.count(key.str()) && !value.isNull()))
               entry.set(key.str(), value);
           }
           nodes.push(entry);
           if (nodes.a.size() >= 2000)
             break;
         }
         self->result(nodes);
       });
}
// Chrome can return a transparent surface for pages that rely on the
// browser's white canvas. Composite only the PNG, never change the DOM or
// override the site's colors. Leave raw CDP captures untouched.
void Page::capturePNG(const Json &params) {
  P self = shared_from_this();
  call("Page.captureScreenshot", params, [self](const Json &r, const std::string &err) {
    if (!err.empty()) {
      self->cancel(err);
      return;
    }
    unsigned long mine = self->generation;
    auto encoded = std::make_shared<std::string>(r["data"].str());
    offMain([self, mine, encoded]() -> std::function<void()> {
      auto png = std::make_shared<std::string>();
      gsize length = 0;
      guchar *raw = g_base64_decode(encoded->c_str(), &length);
      std::string data((const char *)raw, raw ? length : 0);
      g_free(raw);
      if (!data.empty() && !flattenPNG(data, *png))
        png->clear();
      return [self, mine, png] {
        if (self->generation == mine)
          self->finish(*png, png->empty() ? "Screenshot unavailable" : "");
      };
    });
  });
}
void Page::describeSelection(int node, Json item) {
  objectGroup = uuid();
  P self = shared_from_this();
  call("DOM.resolveNode", obj({{"backendNodeId", node}, {"objectGroup", objectGroup}}),
       [self, item](const Json &result, const std::string &error) {
         const Json &object = result["object"]["objectId"];
         if (!object.isString() || !error.empty()) {
           self->result(item);
           return;
         }
         static const char *function =
             "function(){const r=this.getBoundingClientRect(),s=getComputedStyle(this);"
             "const styles={}; for(const k of "
             "['display','color','backgroundColor','fontFamily','fontSize',"
             "'fontWeight','lineHeight','padding','margin','gap','borderRadius','alignItems','"
             "justifyContent'])"
             "styles[k]=s[k].slice(0,256);"
             "return {rect:{x:r.x,y:r.y,width:r.width,height:r.height},styles,"
             "viewport:{width:innerWidth,height:innerHeight}}}";
         self->call("Runtime.callFunctionOn",
                    obj({{"objectId", object},
                         {"functionDeclaration", function},
                         {"returnByValue", true},
                         {"objectGroup", self->objectGroup}}),
                    [self, item](const Json &details, const std::string &failure) {
                      Json full = item;
                      const Json &value = details["result"]["value"];
                      if (failure.empty() && value.isObject())
                        for (const char *key : {"rect", "styles", "viewport"})
                          if (value[key].isObject())
                            full.set(key, value[key]);
                      self->result(full);
                    });
       });
}
void Page::run(const std::vector<std::string> &args, Response reply) {
  if (response) {
    reply("", "Page is busy");
    return;
  }
  const std::string op = args.empty() ? "" : args[0];
  size_t count = args.size();
  if (count == 2 && op == "close") {
    requestClose();
    reply("", "");
    return;
  }
  response = std::move(reply);
  unsigned long mine = ++generation;
  std::weak_ptr<Page> weak = shared_from_this();
  P self = shared_from_this();
  after(25000, [weak, mine] {
    P p = weak.lock();
    if (p && p->generation == mine)
      p->cancel("Browser command timed out. Check the page before retrying.");
  });
  static const std::set<std::string> input = {"click", "hover",  "type",  "key",
                                              "fill",  "select", "scroll"};
  if (!input.count(op) && !(op == "cdp" && count > 2 && args[2].rfind("Input.", 0) == 0)) {
    act(args);
    return;
  }
  // Chromium drops no move of the pointer, and does not answer for a wheel
  // the page did not get.
  bool dropped = op == "click" || op == "type" || op == "key" || op == "fill";
  whenDrawn(
      [self, args, dropped](const Json &undrawn) {
        self->undrawn = dropped ? undrawn : Json::null;
        self->act(args);
      },
      20);
}
void Page::act(const std::vector<std::string> &args) {
  const std::string op = args.empty() ? "" : args[0];
  size_t count = args.size();
  P self = shared_from_this();
  if (count == 2) {
    if (op == "text") {
      evaluate("document.body?.innerText.slice(0,131072)?? ''",
               [self](const Json &value) { self->result(value); });
      return;
    }
    if (op == "picked") {
      int node = picked;
      if (!node) {
        cancel(picking ? "Waiting for the user to point at an element"
                       : "No element pointed at. Ask the user to choose Point at an Element in the "
                         "page's “…” menu.");
        return;
      }
      call("DOM.describeNode", obj({{"backendNodeId", node}, {"depth", 0}}),
           [self, node](const Json &result, const std::string &error) {
             const Json &n = result["node"];
             if (!error.empty() || !n.isObject()) {
               self->cancel("The element is gone. Ask the user to point at it again.");
               return;
             }
             static const std::set<std::string> kept = {"id",    "role", "aria-label",
                                                        "class", "name", "data-testid"};
             const auto &attrs = n["attributes"].a;
             Json item = obj({{"id", "@" + std::to_string(node)},
                              {"tag", n["localName"].isString() ? n["localName"] : Json("")}});
             for (size_t i = 0; i + 1 < attrs.size(); i += 2)
               if (attrs[i].isString() && kept.count(attrs[i].str()))
                 item.set("html-" + attrs[i].str(), shortText(attrs[i + 1]));
             self->describeSelection(node, item);
           });
      return;
    }
    if (op == "snapshot") {
      snapshot();
      return;
    }
    if (op == "console" || op == "network") {
      Json rows = Json::array();
      for (auto &row : op == "console" ? console : network)
        rows.push(row);
      result(rows);
      return;
    }
    if (op == "screenshot") {
      capturePNG(obj({{"format", "png"}, {"captureBeyondViewport", false}}));
      return;
    }
    if (op == "fullpage") {
      call("Page.getLayoutMetrics", Json::object(),
           [self](const Json &metrics, const std::string &error) {
             const Json &size = metrics["cssContentSize"];
             double w = ceil(size["width"].num()), h = ceil(size["height"].num());
             if (!error.empty() || w < 1 || h < 1 || w > 16384 || h > 16384 || w * h > 32000000) {
               self->cancel(!error.empty() ? error
                                           : "Page too large. Use screenshot for the viewport.");
               return;
             }
             self->capturePNG(
                 obj({{"format", "png"},
                      {"captureBeyondViewport", true},
                      {"clip",
                       obj({{"x", 0}, {"y", 0}, {"width", w}, {"height", h}, {"scale", 1}})}}));
           });
      return;
    }
    if (op == "wait") {
      waitFor("", false, false);
      return;
    }
    if (op == "show")
      reveal();
    else if (op == "back")
      browser->go_back(browser);
    else if (op == "forward")
      browser->go_forward(browser);
    else if (op == "reload")
      browser->reload(browser);
    else if (op == "stop")
      browser->stop_load(browser);
    else if (op == "devtools") {
      if (!inspect()) {
        cancel("Developer Tools need a window of Chromium's own, and none can open here.");
        return;
      }
    } else {
      cancel("See moonship browser help");
      return;
    }
    finish("", "");
    return;
  }
  if (count == 3) {
    const std::string &arg = args[2];
    if (op == "wait" || op == "wait-text") {
      waitFor(arg, true, op == "wait-text");
      return;
    }
    if (op == "click" || op == "hover" || op == "text") {
      element(arg, op, "");
      return;
    }
    if (op == "type") {
      simple("Input.insertText", obj({{"text", arg}}));
      return;
    }
    if (op == "key") {
      key(arg);
      return;
    }
    if (op == "eval") {
      evaluate(arg, [self](const Json &value) { self->result(value); });
      return;
    }
    if (op == "navigate" && webURL(arg)) {
      simple("Page.navigate", obj({{"url", arg}}));
      return;
    }
    if (op == "viewport" && arg == "reset") {
      simple("Emulation.clearDeviceMetricsOverride", Json::object());
      return;
    }
    if (op == "appearance" && (arg == "light" || arg == "dark" || arg == "reset")) {
      tellMedium(mediumWith(arg == "reset" ? "" : arg));
      return;
    }
  }
  if (count == 4 && (op == "fill" || op == "select")) {
    element(args[2], op, args[3]);
    return;
  }
  if (count == 4 && op == "viewport") {
    int w, h;
    if (integer(args[2], 1, 4096, w) && integer(args[3], 1, 4096, h)) {
      simple("Emulation.setDeviceMetricsOverride",
             obj({{"width", w}, {"height", h}, {"deviceScaleFactor", 1}, {"mobile", false}}));
      return;
    }
  }
  if (count == 4 && op == "scroll") {
    int x, y;
    if (integer(args[2], -100000, 100000, x) && integer(args[3], -100000, 100000, y)) {
      simple("Input.dispatchMouseEvent",
             obj({{"type", "mouseWheel"}, {"x", 50}, {"y", 50}, {"deltaX", x}, {"deltaY", y}}));
      return;
    }
  }
  if ((count == 3 || count == 4) && op == "cdp") {
    Json params = Json::object();
    if (count == 4 && (!Json::parse(args[3].data(), args[3].size(), params) || !params.isObject())) {
      cancel("Expected a JSON object");
      return;
    }
    if (!permitted(args[2], params)) {
      cancel("Method unavailable on this page");
      return;
    }
    if (!computer.empty() && pastes(args[2], params)) {
      cancel("The clipboard is the person's, on their own computer. Use type for text.");
      return;
    }
    // What it says of light and dark is the page's look from then on.
    if (args[2] == "Emulation.setEmulatedMedia")
      tellMedium(params);
    else
      simple(args[2].c_str(), params);
    return;
  }
  cancel("Invalid browser command or arguments. See moonship browser help");
}
