// The browser's profiles: each its own Chromium profile, a folder with its
// cookies, storage, cache and history. "default" is the one pages had before
// profiles came; "private" keeps nothing on disk, its pages sharing one jar
// until the last of them closes, as Chrome's private windows do. The window
// gives the list, the default and which profile each Terminal's project has;
// a page keeps the profile it opened in.
//
// The browser of another computer has the profiles of that one: "@NAME" is its
// Default, and "@NAME/ID" each other, all with folders of their own beside the
// person's. Their pages go out by a door of the App: a SOCKS server on this
// computer's loopback that carries each connection to the other computer,
// which looks every name up and makes every connection there, those to its
// localhost too. So nothing of this computer or of its network is reached from
// one.
#include "profiles.h"

#include <algorithm>
#include <filesystem>
#include <set>
#include <thread>

#include "handler.h"
#include "include/capi/cef_cookie_capi.h"
#include "include/capi/cef_parser_capi.h"
#include "include/capi/cef_request_context_capi.h"
#include "include/capi/cef_request_context_handler_capi.h"

namespace {
decltype(&cef_request_context_create_context) createContext;
decltype(&cef_parse_json) parseJSON;
Handler<cef_request_context_handler_t> opened;

// The person's as the App gave them last, by their ids. Private has no folder.
struct Profile {
  std::string name, folder;
};
const std::map<std::string, Profile> builtIn = {{"default", {"Default", "Default"}},
                                                {"private", {"Private", ""}}};
std::map<std::string, Profile> known = builtIn;
std::string defaultProfile = "default";
std::map<unsigned, std::string> byTerminal;

// The computers by their names: Default's folder, those of its others by their
// ids, and the port on this computer that all of its pages go out by.
struct Computer {
  std::string folder;
  int door;
  std::map<std::string, std::string> profiles;
};
std::map<std::string, Computer> computers;
// The folders nobody has now, of the person's profiles and of computers.
std::vector<std::string> gone, goneThere;

// What Chromium has of a profile since its first page: it reads the settings
// of a folder first, and until then it makes no page there and takes no word.
struct Context {
  cef_request_context_t *context = nullptr;
  bool open = false;
  std::vector<std::function<void()>> waiting;
};
// By their folders; and Private's, kept in memory alone, by "?" and the name of
// its computer, which is no folder's name.
std::map<std::string, Context> contexts;

// A folder's name the App chose: one level, nothing that leads out of it.
bool plainFolder(const std::string &folder) {
  return !folder.empty() && folder.size() <= 64 && folder[0] != ' ' && folder != "Global" &&
         folder.find_first_not_of("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"
                                  "0123456789-_ ") == std::string::npos;
}
std::vector<std::string> foldersOf(const Computer &computer) {
  std::vector<std::string> folders = {computer.folder};
  for (auto &profile : computer.profiles)
    folders.push_back(profile.second);
  return folders;
}
std::set<std::string> liveFolders() {
  std::set<std::string> live;
  for (auto &profile : known)
    if (!profile.second.folder.empty())
      live.insert(profile.second.folder);
  for (auto &computer : computers)
    for (auto &folder : foldersOf(computer.second))
      live.insert(folder);
  return live;
}
std::filesystem::path pathOf(const std::string &folder) { return chromiumFolder(folder); }

std::string idThere(const std::string &profile) {
  size_t end = profile.find('/');
  return end == std::string::npos ? "default" : profile.substr(end + 1);
}
// The folder of a profile that has one: "" for Private, and for one that
// nobody knows.
std::string folderOf(const std::string &profile) {
  if (keepsNothing(profile))
    return "";
  if (profile.empty() || profile[0] != '@') {
    auto own = known.find(profile);
    return own == known.end() ? "" : own->second.folder;
  }
  auto computer = computers.find(computerOf(profile));
  if (computer == computers.end())
    return "";
  const std::string id = idThere(profile);
  if (id == "default")
    return computer->second.folder;
  auto other = computer->second.profiles.find(id);
  return other == computer->second.profiles.end() ? "" : other->second;
}
std::string keyOf(const std::string &profile) {
  return keepsNothing(profile) ? "?" + computerOf(profile) : folderOf(profile);
}

bool prefer(cef_request_context_t *context, const char *name, const std::string &json) {
  // Taken over by what it is set in.
  cef_value_t *value = parseJSON(Wide(json), JSON_PARSER_RFC);
  cef_string_t error = {};
  bool set = value && context->base.set_preference(&context->base, Wide(name), value, &error);
  if (error.dtor)
    error.dtor(error.str);
  return set;
}
// Every connection by its door, those to a loopback too, which Chromium would
// make itself otherwise; and no call of a page past it, as WebRTC finds ways
// of its own by UDP.
bool setDoor(cef_request_context_t *context, int door) {
  return prefer(context, "proxy",
                "{\"mode\":\"fixed_servers\",\"server\":\"socks5://127.0.0.1:" +
                    std::to_string(door) + "\",\"bypass_list\":\"<-loopback>\"}") &&
         prefer(context, "webrtc.ip_handling_policy", "\"disable_non_proxied_udp\"");
}

// Chromium has read what stands under `key`, or did not in time.
void settle(const std::string &key, bool open) {
  auto found = contexts.find(key);
  if (found == contexts.end())
    return;
  found->second.open |= open;
  auto waiting = std::move(found->second.waiting);
  found->second.waiting.clear();
  for (auto &then : waiting)
    then();
}
void CEF_CALLBACK contextOpened(cef_request_context_handler_t *, cef_request_context_t *context) {
  // Leave Chromium's own work before a page is made.
  soon([context] {
    const std::string path = userFree(context->get_cache_path(context));
    std::string key = path.substr(path.find_last_of('/') + 1);
    // One in memory has no path: it is known by itself.
    if (path.empty())
      for (auto &one : contexts)
        if (one.first[0] == '?') {
          retainCEF(one.second.context);
          if (context->is_same(context, one.second.context))
            key = one.first;
        }
    // Chromium offers no site as an app of its own: it would open in a window
    // Moonship does not have, and no list here would show it.
    prefer(context, "profile.web_app.install_by_user_enabled", "false");
    releaseCEF(context);
    if (!key.empty())
      settle(key, true);
  });
}
void drop(std::map<std::string, Context>::iterator one,
          std::vector<std::function<void()>> &waited) {
  waited.insert(waited.end(), one->second.waiting.begin(), one->second.waiting.end());
  releaseCEF(one->second.context);
  contexts.erase(one);
}
// What Chromium has of a profile nobody has any more goes once its pages do:
// each holds it too.
void dropContexts() {
  std::vector<std::function<void()>> waited;
  const std::set<std::string> live = liveFolders();
  for (auto it = contexts.begin(); it != contexts.end();) {
    auto one = it++;
    const std::string name = one->first.substr(1);
    if (one->first[0] == '?' ? !name.empty() && !computers.count(name) : !live.count(one->first))
      drop(one, waited);
  }
  for (auto &then : waited)
    then();
}

std::string cannotOpen(const std::string &profile) {
  const std::string computer = computerOf(profile);
  if (!computer.empty())
    return computers.count(computer) ? "The browser of " + computer + " cannot be opened."
                                     : computer + " is not connected any more.";
  return known.count(profile) ? "The browser profile " + known[profile].name + " cannot be opened."
                              : "That browser profile is gone.";
}
// The folder of another computer's still has the door of the run before. No
// page goes out by another way than the one of today.
void give(const std::string &profile, const Has &then) {
  auto found = contexts.find(keyOf(profile));
  auto computer = computers.find(computerOf(profile));
  const bool there = computer != computers.end();
  if (found == contexts.end() || !found->second.open || there != (profile[0] == '@') ||
      (there && !setDoor(found->second.context, computer->second.door)))
    return then(nullptr, cannotOpen(profile));
  retainCEF(found->second.context);
  then(found->second.context, "");
}

std::vector<std::string> plainFolders(const Json &list) {
  std::vector<std::string> folders;
  for (auto &folder : list.a)
    if (plainFolder(folder.str()))
      folders.push_back(folder.str());
  return folders;
}
// Of the folders a list has as gone, those still there: they go when Chromium
// next starts.
std::string stillThere(const std::vector<std::string> &folders) {
  std::string left;
  std::error_code none;
  for (auto &folder : folders)
    if (std::filesystem::exists(pathOf(folder), none))
      left += (left.empty() ? "" : "\n") + folder;
  return left;
}
} // namespace

std::string loadProfiles() {
  createContext = (decltype(createContext))chromiumFunction("cef_request_context_create_context");
  if (!createContext)
    return "Missing CEF export cef_request_context_create_context";
  parseJSON = (decltype(parseJSON))chromiumFunction("cef_parse_json");
  if (!parseJSON)
    return "Missing CEF export cef_parse_json";
  init(opened);
  opened.value.on_request_context_initialized = contextOpened;
  return "";
}

std::string computerOf(const std::string &profile) {
  if (profile.empty() || profile[0] != '@')
    return "";
  return profile.substr(1, profile.find('/') - 1);
}
bool keepsNothing(const std::string &profile) {
  return profile == "private" || (!computerOf(profile).empty() && idThere(profile) == "private");
}

std::string setProfiles(const std::string &words) {
  Json list;
  if (!Json::parse(words.data(), words.size(), list) || !list.isObject())
    return "";
  known = builtIn;
  // Default's folder is the window's to give, as it changes when its data is
  // cleared; Private has none.
  for (auto &row : list["profiles"].a) {
    const std::string &id = row["id"].str(), &folder = row["folder"].str();
    if (!id.empty() && id != "private" && row["name"].isString() && plainFolder(folder))
      known[id] = {row["name"].str(), folder};
  }
  const std::string &chosen = list["default"].str();
  defaultProfile = known.count(chosen) ? chosen : "default";
  byTerminal.clear();
  for (auto &terminal : list["terminals"].o) {
    int number = atoi(terminal.first.c_str());
    if (number > 0 && terminal.second.isString())
      byTerminal[(unsigned)number] = terminal.second.str();
  }
  gone = plainFolders(list["gone"]);
  dropContexts();
  return stillThere(gone);
}

std::string setComputers(const std::string &words) {
  Json list;
  if (!Json::parse(words.data(), words.size(), list) || !list.isObject())
    return "";
  computers.clear();
  for (auto &row : list["computers"].a) {
    const std::string &name = row["name"].str(), &folder = row["folder"].str();
    double door = row["door"].num();
    if (name.empty() || !plainFolder(folder) || !(door >= 1 && door <= 65535))
      continue;
    Computer computer = {folder, (int)door, {}};
    for (auto &other : row["profiles"].a)
      if (!other["id"].str().empty() && plainFolder(other["folder"].str()))
        computer.profiles[other["id"].str()] = other["folder"].str();
    computers[name] = computer;
  }
  goneThere = plainFolders(list["gone"]);
  dropContexts();
  for (auto &computer : computers) {
    std::vector<std::string> keys = foldersOf(computer.second);
    keys.push_back("?" + computer.first);
    for (auto &key : keys) {
      auto found = contexts.find(key);
      if (found != contexts.end() && found->second.open)
        setDoor(found->second.context, computer.second.door);
    }
  }
  return stillThere(goneThere);
}

std::string profileNamed(const std::string &name) {
  if (!name.empty() && name[0] == '@')
    return computers.count(computerOf(name)) && !keyOf(name).empty() ? name : "";
  if (known.count(name))
    return name;
  for (auto &profile : known)
    if (!g_ascii_strcasecmp(profile.second.name.c_str(), name.c_str()))
      return profile.first;
  return "";
}
std::string profileFor(unsigned terminal) {
  auto project = byTerminal.find(terminal);
  return project != byTerminal.end() && known.count(project->second) ? project->second
                                                                     : defaultProfile;
}
std::string profileFolder(const std::string &profile) {
  const std::string folder = folderOf(profile);
  return folder.empty() ? "" : chromiumFolder(folder);
}

void withProfile(const std::string &profile, Has then) {
  const std::string key = keyOf(profile), computer = computerOf(profile);
  if (key.empty() || (!computer.empty() && !computers.count(computer)))
    return then(nullptr, cannotOpen(profile));
  Context &one = contexts[key];
  if (!one.context) {
    Wide path(keepsNothing(profile) ? "" : chromiumFolder(key));
    cef_request_context_settings_t settings = {};
    settings.size = sizeof(settings);
    settings.cache_path = path.s;
    settings.persist_session_cookies = 1;
    one.context = createContext(&settings, lend(opened));
    if (!one.context) {
      contexts.erase(key);
      return then(nullptr, cannotOpen(profile));
    }
    after(10000, [key, made = one.context] {
      auto found = contexts.find(key);
      if (found != contexts.end() && found->second.context == made)
        settle(key, false);
    });
  }
  if (one.open)
    return give(profile, then);
  one.waiting.push_back([profile, then] { give(profile, then); });
}

void leftProfile(const P &page) {
  if (!keepsNothing(page->profile))
    return;
  for (auto &other : allPages())
    if (other != page && other->profile == page->profile)
      return;
  auto found = contexts.find(keyOf(page->profile));
  if (found == contexts.end() || !found->second.waiting.empty())
    return;
  releaseCEF(found->second.context);
  contexts.erase(found);
}

// Each is renamed aside at once, which takes a folder of a gigabyte no longer
// than an empty one, and removed beside the App's work. What a run left aside
// goes too.
void forgetFolders() {
  std::error_code none;
  const std::set<std::string> live = liveFolders();
  for (auto *folders : {&gone, &goneThere})
    for (auto &folder : *folders)
      if (!live.count(folder))
        std::filesystem::rename(pathOf(folder), pathOf(".gone-" + uuid()), none);
  const std::filesystem::path root = pathOf("");
  std::thread([root] {
    std::error_code none;
    std::vector<std::filesystem::path> aside;
    for (std::filesystem::directory_iterator at(root, none), end; !none && at != end; at.increment(none))
      if (at->path().filename().string().rfind(".gone-", 0) == 0)
        aside.push_back(at->path());
    for (auto &folder : aside)
      std::filesystem::remove_all(folder, none);
  }).detach();
}

// ---- Cookies of another browser ------------------------------------------

namespace {
// Those of the hosts chosen that are already there go first, then each is
// written, then the profile's store is flushed.
struct Import {
  bool running = false, writing = false;
  // Which one it is: what is still told of one before counts no more.
  unsigned long turn = 0;
  size_t pending = 0, imported = 0, failed = 0, replaced = 0;
  std::string error;
  std::set<std::string> hosts;
  std::vector<Json> cookies;
  cef_cookie_manager_t *manager = nullptr;
} import;
Handler<cef_cookie_visitor_t> visitor;
Handler<cef_set_cookie_callback_t> written;

void finishImport(const std::string &error) {
  if (!import.running)
    return;
  import.running = false;
  import.turn++;
  import.error = error;
  import.cookies.clear();
  if (import.manager) {
    import.manager->flush_store(import.manager, nullptr);
    releaseCEF(import.manager);
    import.manager = nullptr;
  }
  tellImported();
}
void writeAll(unsigned long turn) {
  if (!import.running || import.writing || turn != import.turn)
    return;
  import.writing = true;
  import.pending = import.cookies.size();
  for (auto &from : import.cookies) {
    Wide name(from["name"].str()), value(from["value"].str()), domain(from["domain"].str()),
        path(from["path"].str());
    cef_cookie_t cookie = {};
    cookie.size = sizeof(cookie);
    cookie.name = name.s;
    cookie.value = value.s;
    cookie.domain = domain.s;
    cookie.path = path.s;
    cookie.secure = from["secure"].isTrue() || from["secure"].num() != 0;
    cookie.httponly = from["httponly"].isTrue() || from["httponly"].num() != 0;
    // Chromium counts from the year 1601, in millionths of a second.
    auto expires = (int64_t)std::clamp(from["expires"].num(), 0.0, 253402300799.0);
    if (expires > 0) {
      cookie.has_expires = 1;
      cookie.expires.val = (expires + 11644473600LL) * 1000000LL;
    }
    cookie.same_site = (cef_cookie_same_site_t)(int)std::clamp(from["samesite"].num(), 0.0, 3.0);
    cookie.priority = CEF_COOKIE_PRIORITY_MEDIUM;
    // A cookie Chromium refuses at once hears no answer.
    if (!import.manager->set_cookie(import.manager, Wide(from["url"].str()), &cookie,
                                    lend(written))) {
      import.failed++;
      import.pending--;
    }
  }
  if (!import.pending)
    finishImport("");
}
int CEF_CALLBACK visitCookie(cef_cookie_visitor_t *, const cef_cookie_t *cookie, int, int,
                             int *deleteCookie) {
  // A cookie the profile has goes where one of its host comes: the window names
  // each host the reader took, and nothing is matched by its end here.
  std::string host = text(&cookie->domain);
  host.erase(0, host.find_first_not_of('.'));
  char *lower = g_ascii_strdown(host.c_str(), -1);
  if (import.hosts.count(lower)) {
    *deleteCookie = 1;
    import.replaced++;
  }
  g_free(lower);
  return 1;
}
// Chromium lets its visitor go once every cookie was seen: one is left then,
// which is ours.
int CEF_CALLBACK visitorReleased(cef_base_ref_counted_t *base) {
  int left = ((Handler<cef_cookie_visitor_t> *)base)->count.fetch_sub(1) - 1;
  if (left == 1)
    soon([turn = import.turn] { writeAll(turn); });
  return left == 0;
}
void CEF_CALLBACK cookieWritten(cef_set_cookie_callback_t *, int success) {
  soon([turn = import.turn, success] {
    if (!import.running || turn != import.turn)
      return;
    (success ? import.imported : import.failed)++;
    if (import.pending && !--import.pending)
      finishImport("");
  });
}
} // namespace

bool importCookies(const std::string &words) {
  if (import.running)
    return false;
  Json asked;
  bool read = Json::parse(words.data(), words.size(), asked) && asked["cookies"].isArray() &&
              asked["replace"].isArray();
  const unsigned long turn = import.turn;
  import = Import();
  import.running = true;
  import.turn = turn;
  if (!read) {
    finishImport("The cookies to bring were not readable.");
    return true;
  }
  for (auto &cookie : asked["cookies"].a)
    if (cookie["name"].isString() && cookie["value"].isString() && cookie["domain"].isString() &&
        cookie["path"].isString() && webURL(cookie["url"].str()))
      import.cookies.push_back(cookie);
    else
      import.failed++;
  for (auto &host : asked["replace"].a)
    if (!host.str().empty()) {
      char *lower = g_ascii_strdown(host.str().c_str(), -1);
      import.hosts.insert(lower);
      g_free(lower);
    }
  if (!visitor.value.visit) {
    init(visitor);
    visitor.value.base.release = visitorReleased;
    visitor.value.visit = visitCookie;
    init(written);
    written.value.on_complete = cookieWritten;
  }
  const std::string profile = asked["profile"].isString() ? asked["profile"].str() : "default";
  withProfile(profile, [turn](cef_request_context_t *context, const std::string &) {
    if (!import.running || turn != import.turn) {
      releaseCEF(context);
      return;
    }
    import.manager = context ? context->get_cookie_manager(context, nullptr) : nullptr;
    releaseCEF(context);
    if (!import.manager)
      return finishImport("The profile's cookies could not be reached.");
    if (!import.manager->visit_all_cookies(import.manager, lend(visitor)))
      writeAll(turn);
  });
  // Chromium answers each cookie; should it not, this ends with what was
  // counted.
  after(60000, [turn] {
    if (turn == import.turn)
      finishImport("Chromium did not answer for every cookie.");
  });
  return true;
}
std::string importResult() {
  Json result = Json::object();
  result.set("imported", (unsigned long)import.imported);
  result.set("failed", (unsigned long)import.failed);
  result.set("replaced", (unsigned long)import.replaced);
  if (!import.error.empty())
    result.set("error", import.error);
  return result.dump();
}

void closeProfiles() {
  releaseCEF(import.manager);
  import.manager = nullptr;
  for (auto &one : contexts)
    releaseCEF(one.second.context);
  contexts.clear();
}
