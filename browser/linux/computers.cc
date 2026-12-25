// The browsers of other computers. The pages of one keep what they keep in a
// folder of their own beside the person's, and go out by a door of the App: a
// SOCKS server on this computer's loopback that carries each connection to the
// other computer, which looks every name up and makes every connection there,
// those to its localhost too. So nothing of this computer or of its network is
// reached from one.
#include "computers.h"

#include <filesystem>
#include <set>
#include <thread>

#include "handler.h"
#include "include/capi/cef_parser_capi.h"
#include "include/capi/cef_request_context_capi.h"
#include "include/capi/cef_request_context_handler_capi.h"

namespace {
decltype(&cef_request_context_create_context) createContext;
decltype(&cef_parse_json) parseJSON;
Handler<cef_request_context_handler_t> opened;

struct Computer {
  std::string folder;
  int door;
};
// As the App gave them last, by their names, and the folders nobody has now.
std::map<std::string, Computer> computers;
std::vector<std::string> gone;

// What Chromium has of a folder since its first page: it reads the folder's
// settings first, and until then it makes no page there and takes no word.
struct Folder {
  cef_request_context_t *context = nullptr;
  bool open = false;
  std::vector<std::function<void()>> waiting;
};
std::map<std::string, Folder> folders;

// A folder's name the App chose: one level, nothing that leads out of it.
bool plainFolder(const std::string &folder) {
  return !folder.empty() && folder.size() <= 64 && folder[0] != ' ' && folder != "Global" &&
         folder.find_first_not_of("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"
                                  "0123456789-_ ") == std::string::npos;
}
std::set<std::string> liveFolders() {
  std::set<std::string> live;
  for (auto &computer : computers)
    live.insert(computer.second.folder);
  return live;
}
std::filesystem::path pathOf(const std::string &folder) { return chromiumFolder(folder); }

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

// Chromium has read the folder, or did not in time.
void settle(const std::string &name, bool open) {
  auto folder = folders.find(name);
  if (folder == folders.end())
    return;
  folder->second.open |= open;
  auto waiting = std::move(folder->second.waiting);
  folder->second.waiting.clear();
  for (auto &then : waiting)
    then();
}
void CEF_CALLBACK folderOpened(cef_request_context_handler_t *, cef_request_context_t *context) {
  std::string path = userFree(context->get_cache_path(context));
  releaseCEF(context);
  std::string name = path.substr(path.find_last_of('/') + 1);
  // Leave Chromium's own work before a page is made.
  soon([name] { settle(name, true); });
}

// The folder still has the door of the run before. No page goes out by
// another way than the one of today.
void give(const std::string &name, const Has &then) {
  auto computer = computers.find(name);
  auto folder = computer == computers.end() ? folders.end() : folders.find(computer->second.folder);
  if (folder == folders.end())
    return then(nullptr, name + " is not connected any more.");
  cef_request_context_t *context = folder->second.context;
  if (!folder->second.open || !setDoor(context, computer->second.door))
    return then(nullptr, "The browser of " + name + " cannot be opened.");
  retainCEF(context);
  then(context, "");
}
} // namespace

std::string loadComputers() {
  createContext = (decltype(createContext))chromiumFunction("cef_request_context_create_context");
  if (!createContext)
    return "Missing CEF export cef_request_context_create_context";
  parseJSON = (decltype(parseJSON))chromiumFunction("cef_parse_json");
  if (!parseJSON)
    return "Missing CEF export cef_parse_json";
  init(opened);
  opened.value.on_request_context_initialized = folderOpened;
  return "";
}

std::string setComputers(const std::string &words) {
  Json list;
  if (!Json::parse(words.data(), words.size(), list) || !list.isObject())
    return "";
  computers.clear();
  for (auto &row : list["computers"].a) {
    const std::string &name = row["name"].str(), &folder = row["folder"].str();
    double door = row["door"].num();
    if (!name.empty() && plainFolder(folder) && door >= 1 && door <= 65535)
      computers[name] = {folder, (int)door};
  }
  gone.clear();
  std::string left;
  std::error_code none;
  for (auto &folder : list["gone"].a)
    if (plainFolder(folder.str())) {
      gone.push_back(folder.str());
      if (std::filesystem::exists(pathOf(folder.str()), none))
        left += (left.empty() ? "" : "\n") + folder.str();
    }
  // What Chromium has of a folder nobody has any more goes once its pages do:
  // each holds it too.
  std::vector<std::function<void()>> waited;
  const std::set<std::string> live = liveFolders();
  for (auto it = folders.begin(); it != folders.end();) {
    if (live.count(it->first)) {
      ++it;
      continue;
    }
    waited.insert(waited.end(), it->second.waiting.begin(), it->second.waiting.end());
    releaseCEF(it->second.context);
    it = folders.erase(it);
  }
  for (auto &computer : computers) {
    auto folder = folders.find(computer.second.folder);
    if (folder != folders.end() && folder->second.open)
      setDoor(folder->second.context, computer.second.door);
  }
  for (auto &then : waited)
    then();
  return left;
}

void withComputer(const std::string &name, Has then) {
  auto computer = computers.find(name);
  if (computer == computers.end())
    return then(nullptr, name + " is not connected any more.");
  const std::string at = computer->second.folder;
  Folder &folder = folders[at];
  if (!folder.context) {
    Wide path(chromiumFolder(at));
    cef_request_context_settings_t settings = {};
    settings.size = sizeof(settings);
    settings.cache_path = path.s;
    folder.context = createContext(&settings, lend(opened));
    if (!folder.context) {
      folders.erase(at);
      return then(nullptr, "The browser of " + name + " cannot be opened.");
    }
    after(10000, [at] { settle(at, false); });
  }
  if (folder.open)
    return give(name, then);
  folder.waiting.push_back([name, then] { give(name, then); });
}

// Each is renamed aside at once, which takes a folder of a gigabyte no longer
// than an empty one, and removed beside the App's work. What a run left aside
// goes too.
void forgetComputers() {
  std::error_code none;
  const std::set<std::string> live = liveFolders();
  for (auto &folder : gone)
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

void closeComputers() {
  for (auto &folder : folders)
    releaseCEF(folder.second.context);
  folders.clear();
}
