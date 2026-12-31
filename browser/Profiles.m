// Profiles of the browser: each its own Chromium profile, a folder under
// the root with its cookies, storage, cache and history. "default" is the
// one pages had before profiles came; "private" keeps nothing on disk, its
// pages sharing one jar until the last of them closes, as Chrome's private
// windows do. The window gives the list, the default and which profile
// each Terminal's project has; a page keeps the profile it opened in.
//
// The browser of another computer has the profiles of that one: "@NAME" is
// its Default, and "@NAME/ID" each other, all with folders of their own
// beside the person's. Their pages go out by a door of this App: a SOCKS
// server on the loopback that carries each connection to NAME, which looks
// every name up and makes every connection there, those to localhost too. So
// nothing of this computer or its network is reached from one.
#import "Page.h"
#include "include/capi/cef_cookie_capi.h"
#include "include/capi/cef_download_handler_capi.h"
#include "include/capi/cef_parser_capi.h"
#include "include/capi/cef_request_context_handler_capi.h"
#include <dlfcn.h>
#include <stdatomic.h>
#include <stdio.h>

static __typeof__(&cef_request_context_create_context) createContext;
static __typeof__(&cef_parse_json) parseJSON;
static __typeof__(&cef_string_userfree_utf16_free) freeText;

NSString *loadProfileFunctions(void *library) {
  createContext = dlsym(library, "cef_request_context_create_context");
  if (!createContext)
    return @"Missing CEF export cef_request_context_create_context";
  freeText = dlsym(library, "cef_string_userfree_utf16_free");
  if (!freeText)
    return @"Missing CEF export cef_string_userfree_utf16_free";
  parseJSON = dlsym(library, "cef_parse_json");
  return parseJSON ? nil : @"Missing CEF export cef_parse_json";
}

static cef_string_t cefString(NSString *s) {
  size_t n = s.length;
  unichar *buf = calloc(n + 1, sizeof(unichar));
  if (!buf)
    abort();
  [s getCharacters:buf range:NSMakeRange(0, n)];
  return (cef_string_t){(char16_t *)buf, n, NULL};
}
static NSString *cefText(const cef_string_t *s) {
  return s && s->length ? [NSString stringWithCharacters:(unichar *)s->str length:s->length] : @"";
}
static void releaseRef(void *p) {
  cef_base_ref_counted_t *base = p;
  if (base)
    base->release(base);
}

// The folder Chromium keeps its profiles in: under Application Support,
// or under the private runtime folder of a test.
NSString *chromiumRoot(NSString **error) {
  NSDictionary *env = NSProcessInfo.processInfo.environment;
  if (browserIsolated()) {
    NSString *runtime = env[@"MOONSHIP_RUNTIME_DIR"];
    if (!runtime.isAbsolutePath) {
      *error = @"Tests require a private runtime directory";
      return nil;
    }
    return [runtime stringByAppendingPathComponent:@"Chromium"];
  }
  NSString *home = env[@"HOME"];
  if (!home.isAbsolutePath) {
    *error = @"Missing home directory";
    return nil;
  }
  return [home stringByAppendingPathComponent:
                   @"Library/Application Support/com.bgnresearch.moonship/Chromium"];
}

// The profiles as the window last gave them: id → name and folder.
static NSDictionary<NSString *, NSDictionary *> *known;
static NSDictionary *builtIn(void) {
  return @{
    @"default" : @{@"name" : @"Default", @"folder" : @"Default"},
    @"private" : @{@"name" : @"Private", @"folder" : @""}
  };
}
static NSString *defaultProfile = @"default";
static NSDictionary<NSNumber *, NSString *> *byTerminal;
static NSArray<NSString *> *gone;
static NSMutableDictionary<NSString *, NSValue *> *contexts;
// Private's contexts, kept in memory alone: this computer's by "", and those
// of other computers by their names.
static NSMutableDictionary<NSString *, NSValue *> *privates;
static NSUInteger openedInMemory;
// The folders of contexts that Chromium has opened: it reads a folder's
// settings first, and until then a page there is refused.
static NSMutableSet<NSString *> *ready;
// The browsers of other computers as the window last gave them: name →
// folder and door, the port on this computer their pages go out by, and the
// folders of its other profiles by their ids.
static NSDictionary<NSString *, NSDictionary *> *computers;
static NSArray<NSString *> *goneOfComputers;

// A folder's name the window chose: one level, nothing that leads out.
static BOOL plainFolder(NSString *folder) {
  if (![folder isKindOfClass:NSString.class] || !folder.length || folder.length > 64)
    return NO;
  NSCharacterSet *allowed = [NSCharacterSet
      characterSetWithCharactersInString:
          @"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_ "];
  return [folder rangeOfCharacterFromSet:allowed.invertedSet].location == NSNotFound &&
         ![folder hasPrefix:@" "] && ![folder isEqual:@"Global"];
}
static NSArray<NSString *> *plainFolders(id list) {
  NSMutableArray *folders = [NSMutableArray array];
  for (NSString *folder in [list isKindOfClass:NSArray.class] ? list : @[])
    if (plainFolder(folder))
      [folders addObject:folder];
  return folders;
}
// The folders that are in use: of the person's profiles and of computers.
static NSArray<NSString *> *foldersOf(NSDictionary *computer) {
  return [@[ computer[@"folder"] ] arrayByAddingObjectsFromArray:[computer[@"profiles"] allValues]];
}
static NSSet<NSString *> *liveFolders(void) {
  NSMutableSet *live = [NSMutableSet setWithArray:[(known ?: builtIn()).allValues valueForKey:@"folder"]];
  for (NSDictionary *computer in computers.allValues)
    [live addObjectsFromArray:foldersOf(computer)];
  return live;
}
// A context whose folder nothing has any more goes once its pages do: each
// page holds its own reference.
static void dropContexts(void) {
  NSSet *live = liveFolders();
  for (NSString *folder in contexts.allKeys)
    if (![live containsObject:folder]) {
      releaseRef(contexts[folder].pointerValue);
      [contexts removeObjectForKey:folder];
      [ready removeObject:folder];
    }
}
// Of the folders a list has as gone, those still there: they go when
// Chromium next starts.
NSArray<NSString *> *foldersLeft(NSDictionary *list) {
  NSString *error = nil;
  NSString *root = chromiumRoot(&error);
  NSMutableArray *left = [NSMutableArray array];
  for (NSString *folder in root && [list isKindOfClass:NSDictionary.class] ? plainFolders(list[@"gone"]) : @[])
    if ([NSFileManager.defaultManager fileExistsAtPath:[root stringByAppendingPathComponent:folder]])
      [left addObject:folder];
  return left;
}

void setProfiles(NSDictionary *list) {
  if (![list isKindOfClass:NSDictionary.class])
    return;
  NSMutableDictionary *profiles = builtIn().mutableCopy;
  NSArray *rows = list[@"profiles"];
  for (NSDictionary *row in [rows isKindOfClass:NSArray.class] ? rows : @[]) {
    if (![row isKindOfClass:NSDictionary.class])
      continue;
    NSString *id = row[@"id"], *name = row[@"name"], *folder = row[@"folder"];
    // Default's folder is the window's to give, as it changes when its
    // data is cleared; Private has none.
    if ([id isKindOfClass:NSString.class] && id.length && ![id isEqual:@"private"] &&
        [name isKindOfClass:NSString.class] && plainFolder(folder))
      profiles[id] = @{@"name" : name, @"folder" : folder};
  }
  known = profiles.copy;
  NSString *chosen = list[@"default"];
  defaultProfile = [chosen isKindOfClass:NSString.class] && known[chosen] ? chosen : @"default";
  NSMutableDictionary *terminals = [NSMutableDictionary dictionary];
  NSDictionary *given = list[@"terminals"];
  if ([given isKindOfClass:NSDictionary.class])
    for (NSString *key in given)
      if ([given[key] isKindOfClass:NSString.class] && key.intValue > 0)
        terminals[@(key.intValue)] = given[key];
  byTerminal = terminals.copy;
  gone = plainFolders(list[@"gone"]);
  dropContexts();
}

// "@NAME" or "@NAME/ID": the name, and the id, which is Default's where none
// is said.
NSString *computerOf(NSString *profile) {
  if (![profile hasPrefix:@"@"])
    return @"";
  NSString *rest = [profile substringFromIndex:1];
  NSRange end = [rest rangeOfString:@"/"];
  return end.location == NSNotFound ? rest : [rest substringToIndex:end.location];
}
static NSString *idThere(NSString *profile) {
  NSRange end = [profile rangeOfString:@"/"];
  return end.location == NSNotFound ? @"default" : [profile substringFromIndex:end.location + 1];
}
BOOL keepsNothing(NSString *profile) {
  return [profile hasPrefix:@"@"] ? [idThere(profile) isEqual:@"private"] : [profile isEqual:@"private"];
}
static NSString *folderOf(NSString *profile) {
  if (![profile hasPrefix:@"@"])
    return (known ?: builtIn())[profile][@"folder"];
  NSDictionary *computer = computers[computerOf(profile)];
  NSString *id = idThere(profile);
  return [id isEqual:@"default"] ? computer[@"folder"] : computer[@"profiles"][id];
}

// What a computer's browser goes by: every connection to its door, those to
// a loopback too, which Chromium would make itself otherwise; and no call
// of a page past the door, as WebRTC finds its own ways by UDP.
static NSString *doorWords(int door) {
  return [NSString stringWithFormat:@"{\"mode\":\"fixed_servers\",\"server\":\"socks5://127.0.0.1:%d\","
                                    @"\"bypass_list\":\"<-loopback>\"}", door];
}
static NSString *const callWords = @"\"disable_non_proxied_udp\"";

static BOOL prefer(cef_request_context_t *context, NSString *name, NSString *json) {
  cef_string_t key = cefString(name), words = cefString(json), error = {0};
  cef_value_t *value = parseJSON(&words, JSON_PARSER_RFC);
  BOOL set = value && context->base.set_preference(&context->base, &key, value, &error);
  free(key.str);
  free(words.str);
  if (error.dtor)
    error.dtor(error.str);
  return set;
}
static BOOL setDoor(cef_request_context_t *context, NSDictionary *computer) {
  return prefer(context, @"proxy", doorWords([computer[@"door"] intValue])) &&
         prefer(context, @"webrtc.ip_handling_policy", callWords);
}

// Told once Chromium has opened a folder: only from then on does it have
// pages there, and take what it is told.
static struct {
  cef_request_context_handler_t value;
} opened;
static void openedAdd(cef_base_ref_counted_t *b) {}
static int openedNever(cef_base_ref_counted_t *b) { return 0; }
static int openedAlways(cef_base_ref_counted_t *b) { return 1; }
static void folderOpened(cef_request_context_handler_t *self, cef_request_context_t *context) {
  cef_string_userfree_t path = context->get_cache_path(context);
  NSString *folder = path ? [[NSString alloc] initWithCharacters:path->str length:path->length] : @"";
  if (path)
    freeText(path);
  // Chromium offers no site as an app of its own: it would open in a window
  // Moonship does not have, and no list here would show it. A profile that is
  // open already reads this as it is opened the next time.
  prefer(context, @"profile.web_app.install_by_user_enabled", @"false");
  releaseRef(context);
  if (!folder.length) {
    openedInMemory++;
    return;
  }
  if (!ready)
    ready = [NSMutableSet set];
  [ready addObject:folder.lastPathComponent];
}

// {"computers":[{"name", "folder", "door", "profiles":[{"id", "folder"}]}],
// "gone":[folder]}: all of them, each time one changes. A door of none has
// no browser.
void setComputers(NSDictionary *list) {
  if (![list isKindOfClass:NSDictionary.class])
    return;
  NSMutableDictionary *given = [NSMutableDictionary dictionary];
  NSArray *rows = list[@"computers"];
  for (NSDictionary *row in [rows isKindOfClass:NSArray.class] ? rows : @[]) {
    if (![row isKindOfClass:NSDictionary.class])
      continue;
    NSString *name = row[@"name"], *folder = row[@"folder"];
    double door = pageNumber(row[@"door"]);
    NSMutableDictionary *profiles = [NSMutableDictionary dictionary];
    NSArray *own = row[@"profiles"];
    for (NSDictionary *one in [own isKindOfClass:NSArray.class] ? own : @[])
      if ([one isKindOfClass:NSDictionary.class] && [one[@"id"] isKindOfClass:NSString.class] &&
          [one[@"id"] length] && plainFolder(one[@"folder"]))
        profiles[one[@"id"]] = one[@"folder"];
    if ([name isKindOfClass:NSString.class] && name.length && plainFolder(folder) && door >= 1 && door <= 65535)
      given[name] = @{@"folder" : folder, @"door" : @((int)door), @"profiles" : profiles};
  }
  computers = given.copy;
  goneOfComputers = plainFolders(list[@"gone"]);
  dropContexts();
  for (NSString *name in given) {
    for (NSString *folder in foldersOf(given[name]))
      if ([ready containsObject:folder])
        setDoor(contexts[folder].pointerValue, given[name]);
    if (privates[name])
      setDoor(privates[name].pointerValue, given[name]);
  }
}

NSString *profileOffered(NSString *name) {
  if (![name hasPrefix:@"@"])
    return profileNamed(name);
  return computers[computerOf(name)] && (keepsNothing(name) || plainFolder(folderOf(name))) ? name : nil;
}

NSString *folderPath(NSString *profile) {
  NSString *error = nil, *folder = keepsNothing(profile) ? nil : folderOf(profile);
  NSString *root = plainFolder(folder) ? chromiumRoot(&error) : nil;
  return root ? [root stringByAppendingPathComponent:folder] : @"";
}

// The folders of profiles deleted or cleared, before Chromium starts,
// when nothing has them open: each is renamed aside at once, which a
// folder of a gigabyte takes no longer than an empty one, and removed on
// a queue of its own. What a run left aside goes too.
void forgetFolders(void) {
  NSString *error = nil;
  NSString *root = chromiumRoot(&error);
  if (!root)
    return;
  NSFileManager *files = NSFileManager.defaultManager;
  NSSet *live = liveFolders();
  for (NSString *folder in [gone ?: @[] arrayByAddingObjectsFromArray:goneOfComputers ?: @[]]) {
    if ([live containsObject:folder])
      continue;
    NSString *aside = [root stringByAppendingPathComponent:
        [@".gone-" stringByAppendingString:NSUUID.UUID.UUIDString]];
    rename([root stringByAppendingPathComponent:folder].fileSystemRepresentation,
           aside.fileSystemRepresentation);
  }
  dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^{
    for (NSString *name in [files contentsOfDirectoryAtPath:root error:nil])
      if ([name hasPrefix:@".gone-"])
        [files removeItemAtPath:[root stringByAppendingPathComponent:name] error:nil];
  });
}

// The profiles, for `browser profiles`: the default first.
NSArray<NSDictionary *> *profileRows(void) {
  if (!known)
    known = builtIn();
  NSMutableArray *rows = [NSMutableArray array];
  NSArray *ids = [known.allKeys sortedArrayUsingComparator:^NSComparisonResult(NSString *a, NSString *b) {
    if ([a isEqual:defaultProfile] != [b isEqual:defaultProfile])
      return [a isEqual:defaultProfile] ? NSOrderedAscending : NSOrderedDescending;
    return [known[a][@"name"] localizedCaseInsensitiveCompare:known[b][@"name"]];
  }];
  for (NSString *id in ids)
    [rows addObject:@{
      @"id" : id,
      @"name" : known[id][@"name"],
      @"default" : @([id isEqual:defaultProfile])
    }];
  return rows;
}

// A profile by its name or id, as an agent may write either.
NSString *profileNamed(NSString *name) {
  if (!known)
    known = builtIn();
  if (known[name])
    return name;
  for (NSString *id in known)
    if ([known[id][@"name"] caseInsensitiveCompare:name] == NSOrderedSame)
      return id;
  return nil;
}

// The profile a page opened for Terminal `terminal` goes in: the one asked
// for, or its project's, or the default.
NSString *profileFor(unsigned terminal, NSString *asked, NSString **error) {
  if (asked.length) {
    NSString *id = profileNamed(asked);
    if (!id)
      *error = [NSString stringWithFormat:@"No browser profile is called %@. See moonship browser profiles.", asked];
    return id;
  }
  NSString *project = byTerminal[@(terminal)];
  return project && known[project] ? project : defaultProfile;
}

// A new reference to the request context of `profile`, made at its first
// page. None where the profile is not known.
cef_request_context_t *contextFor(NSString *profile) {
  if (!createContext)
    return NULL;
  cef_request_context_settings_t settings = {.size = sizeof(settings), .persist_session_cookies = 1};
  if (!opened.value.on_request_context_initialized) {
    opened.value.base = (cef_base_ref_counted_t){sizeof(opened.value), openedAdd, openedNever, openedNever, openedAlways};
    opened.value.on_request_context_initialized = folderOpened;
  }
  NSString *name = computerOf(profile);
  NSDictionary *computer = computers[name];
  if (keepsNothing(profile)) {
    if (name.length && !computer)
      return NULL;
    cef_request_context_t *context = privates[name].pointerValue;
    if (!context) {
      NSUInteger before = openedInMemory;
      context = createContext(&settings, &opened.value);
      if (!context)
        return NULL;
      // Of another computer no page goes out before it has that one's door.
      if (computer) {
        workUntil(^{
          return (BOOL)(openedInMemory > before);
        });
        if (openedInMemory == before || !setDoor(context, computer)) {
          releaseRef(context);
          return NULL;
        }
      }
      if (!privates)
        privates = [NSMutableDictionary dictionary];
      privates[name] = [NSValue valueWithPointer:context];
    }
    context->base.base.add_ref(&context->base.base);
    return context;
  }
  NSString *folder = folderOf(profile);
  if (!plainFolder(folder))
    return NULL;
  if (!contexts)
    contexts = [NSMutableDictionary dictionary];
  cef_request_context_t *context = contexts[folder].pointerValue;
  if (!context) {
    NSString *error = nil;
    NSString *root = chromiumRoot(&error);
    if (!root)
      return NULL;
    settings.cache_path = cefString([root stringByAppendingPathComponent:folder]);
    context = createContext(&settings, &opened.value);
    free(settings.cache_path.str);
    if (!context)
      return NULL;
    contexts[folder] = [NSValue valueWithPointer:context];
  }
  if (![ready containsObject:folder])
    workUntil(^{
      return [ready containsObject:folder];
    });
  // The folder still has the door of the last run. No page goes out by
  // another way than the one of today.
  if (computer && !([ready containsObject:folder] && setDoor(context, computer)))
    return NULL;
  context->base.base.add_ref(&context->base.base);
  return context;
}

// Private's jar goes with its last page, that of each computer by itself.
void pageGone(Page *page) {
  NSString *name = computerOf(page.profile);
  if (!keepsNothing(page.profile) || !privates[name])
    return;
  for (Page *p in openPages())
    if (p != page && p->host && [p.profile isEqual:page.profile])
      return;
  releaseRef(privates[name].pointerValue);
  [privates removeObjectForKey:name];
}

void tellState(Page *page) {
  if (page.statePending)
    return;
  page.statePending = YES;
  // Errors may come by the hundred: the window hears at most four times a
  // second.
  dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 250 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
    page.statePending = NO;
    if (page->host)
      notifyWindow(page, PageState);
  });
}

int askWhereToSave(struct _cef_download_handler_t *self, cef_browser_t *browser,
                   struct _cef_download_item_t *item, const cef_string_t *suggested,
                   struct _cef_before_download_callback_t *callback) {
  releaseRef(browser);
  releaseRef(item);
  // Under test nothing is saved: the callback goes unrun, which cancels.
  if (!browserTesting()) {
    cef_string_t none = {0};
    callback->cont(callback, &none, 1);
  }
  releaseRef(callback);
  return 1;
}

// Cookies brought into a profile: those of the chosen sites already there
// go first, then each is written, then the profile's store is flushed. One
// at a time; the window hears when it ended.
static struct {
  cef_cookie_visitor_t visitor;
  _Atomic int visitorRefs;
  cef_set_cookie_callback_t written;
  _Atomic int writtenRefs;
} import;
static BOOL importing, writing;
static NSUInteger generation, pending, imported, failed, removed;
static NSSet<NSString *> *importHosts;
static NSArray<NSDictionary *> *importCookiesList;
static cef_cookie_manager_t *importManager;
static NSString *importError;

static _Atomic int *visitorCount(cef_base_ref_counted_t *b) { return &import.visitorRefs; }
static _Atomic int *writtenCount(cef_base_ref_counted_t *b) { return &import.writtenRefs; }
static void visitorAdd(cef_base_ref_counted_t *b) { atomic_fetch_add(visitorCount(b), 1); }
static void writtenAdd(cef_base_ref_counted_t *b) { atomic_fetch_add(writtenCount(b), 1); }
static int visitorOne(cef_base_ref_counted_t *b) { return atomic_load(visitorCount(b)) == 1; }
static int writtenOne(cef_base_ref_counted_t *b) { return atomic_load(writtenCount(b)) == 1; }
static int visitorAny(cef_base_ref_counted_t *b) { return atomic_load(visitorCount(b)) > 0; }
static int writtenAny(cef_base_ref_counted_t *b) { return atomic_load(writtenCount(b)) > 0; }
static void writeAll(NSUInteger asked);
static void finishImport(NSString *error);

// The visitor's last reference gone: every cookie was seen.
static int visitorDrop(cef_base_ref_counted_t *b) {
  if (atomic_fetch_sub(visitorCount(b), 1) != 1)
    return 0;
  NSUInteger asked = generation;
  dispatch_async(dispatch_get_main_queue(), ^{
    writeAll(asked);
  });
  return 1;
}
static int writtenDrop(cef_base_ref_counted_t *b) { return atomic_fetch_sub(writtenCount(b), 1) == 1; }

// A cookie the profile has goes where the import brings one of its host:
// the window names each host the reader took, by the reader's own rule of
// what belongs to a ticked site, and nothing is matched by its end here.
static BOOL replaced(NSString *domain) {
  NSString *host = domain.lowercaseString;
  while ([host hasPrefix:@"."])
    host = [host substringFromIndex:1];
  return [importHosts containsObject:host];
}

static int visitCookie(cef_cookie_visitor_t *self, const cef_cookie_t *cookie, int count,
                       int total, int *deleteCookie) {
  if (replaced(cefText(&cookie->domain))) {
    *deleteCookie = 1;
    removed++;
  }
  return 1;
}

static void cookieWritten(cef_set_cookie_callback_t *self, int success) {
  dispatch_async(dispatch_get_main_queue(), ^{
    if (!importing)
      return;
    if (success)
      imported++;
    else
      failed++;
    if (pending)
      pending--;
    if (!pending)
      finishImport(nil);
  });
}

static void writeAll(NSUInteger asked) {
  if (!importing || writing || asked != generation)
    return;
  writing = YES;
  pending = importCookiesList.count;
  if (!pending) {
    finishImport(nil);
    return;
  }
  for (NSDictionary *c in importCookiesList) {
    cef_cookie_t cookie = {.size = sizeof(cookie)};
    cookie.name = cefString(c[@"name"]);
    cookie.value = cefString(c[@"value"]);
    cookie.domain = cefString(c[@"domain"]);
    cookie.path = cefString(c[@"path"]);
    cookie.secure = pageNumber(c[@"secure"]) != 0;
    cookie.httponly = pageNumber(c[@"httponly"]) != 0;
    long long expires = (long long)MAX(0, MIN(pageNumber(c[@"expires"]), 253402300799.0));
    if (expires > 0) {
      cookie.has_expires = 1;
      cookie.expires.val = (expires + 11644473600LL) * 1000000LL;
    }
    cookie.same_site = (cef_cookie_same_site_t)MAX(0, MIN(pageNumber(c[@"samesite"]), 3));
    cookie.priority = CEF_COOKIE_PRIORITY_MEDIUM;
    cef_string_t url = cefString(c[@"url"]);
    import.written.base.add_ref(&import.written.base);
    int asked = importManager->set_cookie(importManager, &url, &cookie, &import.written);
    free(url.str);
    free(cookie.name.str);
    free(cookie.value.str);
    free(cookie.domain.str);
    free(cookie.path.str);
    // A cookie Chromium refused at once hears no answer.
    if (!asked) {
      failed++;
      pending--;
    }
  }
  if (!pending)
    finishImport(nil);
}

static void finishImport(NSString *error) {
  if (!importing)
    return;
  importing = NO;
  generation++;
  importError = error;
  if (importManager) {
    importManager->flush_store(importManager, NULL);
    releaseRef(importManager);
    importManager = NULL;
  }
  importCookiesList = nil;
  notifyWindow(nil, PageImported);
}

// {"profile": id, "sites": [site], "replace": [host], "cookies": [{url,
// name, value, domain, path, secure, httponly, expires, samesite}]}: the
// domain empty for a cookie of its host alone, expires in seconds since
// 1970 or 0; the profile's cookies of the hosts of "replace" go first. One
// at a time: whether it began.
BOOL importCookies(NSString *profile, NSData *json) {
  if (importing)
    return NO;
  NSDictionary *asked = [NSJSONSerialization JSONObjectWithData:json options:0 error:nil];
  NSArray *cookies = [asked isKindOfClass:NSDictionary.class] ? asked[@"cookies"] : nil;
  NSArray *hosts = [asked isKindOfClass:NSDictionary.class] ? asked[@"replace"] : nil;
  importing = YES;
  writing = NO;
  imported = failed = removed = 0;
  importError = nil;
  if (![cookies isKindOfClass:NSArray.class] || ![hosts isKindOfClass:NSArray.class]) {
    finishImport(@"The cookies to bring were not readable.");
    return YES;
  }
  NSMutableArray *valid = [NSMutableArray array];
  for (NSDictionary *c in cookies)
    if ([c isKindOfClass:NSDictionary.class] && [c[@"name"] isKindOfClass:NSString.class] &&
        [c[@"value"] isKindOfClass:NSString.class] && [c[@"domain"] isKindOfClass:NSString.class] &&
        [c[@"path"] isKindOfClass:NSString.class] && webURL(c[@"url"]))
      [valid addObject:c];
    else
      failed++;
  importCookiesList = valid;
  NSMutableSet *named = [NSMutableSet set];
  for (id host in hosts)
    if ([host isKindOfClass:NSString.class] && [host length])
      [named addObject:[host lowercaseString]];
  importHosts = named.copy;
  cef_request_context_t *context = contextFor(profile);
  importManager = context ? context->get_cookie_manager(context, NULL) : NULL;
  releaseRef(context);
  if (!importManager) {
    finishImport(@"The profile's cookies could not be reached.");
    return YES;
  }
  if (!import.visitor.visit) {
    import.visitor.base = (cef_base_ref_counted_t){sizeof(import.visitor), visitorAdd, visitorDrop, visitorOne, visitorAny};
    import.visitor.visit = visitCookie;
    import.written.base = (cef_base_ref_counted_t){sizeof(import.written), writtenAdd, writtenDrop, writtenOne, writtenAny};
    import.written.on_complete = cookieWritten;
    import.writtenRefs = 1;
  }
  NSUInteger asked2 = generation;
  import.visitorRefs = 1;
  if (!importManager->visit_all_cookies(importManager, &import.visitor))
    writeAll(asked2);
  // Chromium answers each cookie; should it not, the import ends with what
  // was counted.
  dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 60 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{
    if (importing && generation == asked2)
      finishImport(@"Chromium did not answer for every cookie.");
  });
  return YES;
}

NSString *importResult(void) {
  NSMutableDictionary *result = [@{@"imported" : @(imported), @"failed" : @(failed), @"replaced" : @(removed)} mutableCopy];
  if (importError)
    result[@"error"] = importError;
  return [[NSString alloc] initWithData:jsonData(result) encoding:NSUTF8StringEncoding];
}
