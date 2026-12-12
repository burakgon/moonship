// Chrome style is only available on macOS when CEF owns its window.
// Attach a frameless child to the Moonship window. Its bounds stay inside
// the terminal area. The Metal view, its PTY and scrollback stay intact.
#import "Page.h"
#include "include/cef_application_mac.h"
#include "include/cef_id_mappers.h"
#include "include/capi/views/cef_browser_view_delegate_capi.h"
#include "include/capi/views/cef_window_delegate_capi.h"
#include "include/capi/views/cef_box_layout_capi.h"
#include <dlfcn.h>
#include <stdatomic.h>
#include <sys/socket.h>
#include <arpa/inet.h>
#include <unistd.h>

static __weak NSView *terminal;
static void (*reserveWidth)(void *, double);
static BOOL testing, started, quitting, expanded;
static NSMutableArray<Page *> *pages;
static Page *selected;
static __weak Page *lastSelected;
static const CGFloat stripHeight = 36;
static int nextNumber;
static int liveWindows;
static void *library;

#define API(name) static __typeof__(&name) fn_##name
API(cef_do_message_loop_work);
API(cef_id_for_command_id_name);
API(cef_shutdown);
API(cef_browser_view_create);
API(cef_window_create_top_level);
API(cef_request_context_create_context);
API(cef_string_userfree_utf16_free);

// CEF passes one reference for each ref-counted argument to a callback.
// Likewise, give it a reference when passing a structure back across the ABI.
static void retainCEF(void *p) {
  cef_base_ref_counted_t *base = p;
  if (base)
    base->add_ref(base);
}
static void releaseCEF(void *p) {
  cef_base_ref_counted_t *base = p;
  if (base)
    base->release(base);
}

// Each handler is shared across pages, anchored for the lifetime of the App.
#define HANDLER(type, name)                                                                        \
  static struct {                                                                                  \
    type value;                                                                                    \
    _Atomic int count;                                                                             \
  } name
HANDLER(cef_app_t, application);
HANDLER(cef_browser_process_handler_t, pump);
HANDLER(cef_client_t, client);
HANDLER(cef_life_span_handler_t, life);
HANDLER(cef_display_handler_t, display);
HANDLER(cef_request_handler_t, navigation);
HANDLER(cef_dev_tools_message_observer_t, observer);
HANDLER(cef_window_delegate_t, windows);
HANDLER(cef_browser_view_delegate_t, views);
static _Atomic int *refs(cef_base_ref_counted_t *b) { return (_Atomic int *)((char *)b + b->size); }
static void add(cef_base_ref_counted_t *b) { atomic_fetch_add(refs(b), 1); }
static int drop(cef_base_ref_counted_t *b) { return atomic_fetch_sub(refs(b), 1) == 1; }
static int one(cef_base_ref_counted_t *b) { return atomic_load(refs(b)) == 1; }
static int any(cef_base_ref_counted_t *b) { return atomic_load(refs(b)) > 0; }
#define INIT(n)                                                                                    \
  do {                                                                                             \
    n.count = 1;                                                                                   \
    *(cef_base_ref_counted_t *)&n.value =                                                          \
        (cef_base_ref_counted_t){sizeof(n.value), add, drop, one, any};                            \
  } while (0)
#define RETURN_HANDLER(n)                                                                          \
  do {                                                                                             \
    retainCEF(&n.value);                                                                           \
    return &n.value;                                                                               \
  } while (0)
static cef_browser_process_handler_t *getPump(cef_app_t *app) { RETURN_HANDLER(pump); }
static cef_life_span_handler_t *getLife(cef_client_t *c) { RETURN_HANDLER(life); }
static cef_display_handler_t *getDisplay(cef_client_t *c) { RETURN_HANDLER(display); }
static cef_request_handler_t *getNavigation(cef_client_t *c) { RETURN_HANDLER(navigation); }

static cef_string_t string(NSString *s) {
  size_t n = s.length;
  unichar *buf = calloc(n + 1, sizeof(unichar));
  if (!buf)
    abort();
  [s getCharacters:buf range:NSMakeRange(0, n)];
  return (cef_string_t){(char16_t *)buf, n, NULL};
}
static NSString *text(const cef_string_t *s) {
  return s && s->length ? [NSString stringWithCharacters:(unichar *)s->str length:s->length] : @"";
}

static Page *pageFor(cef_browser_t *b) {
  int identifier = b->get_identifier(b);
  for (Page *page in pages)
    if (page->browser && page->browser->get_identifier(page->browser) == identifier)
      return page;
  return nil;
}
static NSWindow *native(cef_window_t *window) {
  NSView *view = (__bridge NSView *)window->get_window_handle(window);
  return view.window;
}
static Page *pageIn(cef_window_t *window) {
  NSWindow *w = native(window);
  for (Page *page in pages)
    if (w && page.nativeWindow == w)
      return page;
  return nil;
}

static void updateTabs(void);
static void hideBrowser(void);
static void fitBrowser(void);
static void checkTermination(void);
static void assistPump(void);
static Page *newPage(unsigned owner, NSString *url, NSString **error);
static Page *attachView(cef_browser_view_t *view, unsigned owner, BOOL popup);
static void switchPage(NSInteger delta);

static void chromeCommand(Page *page, const char *name) {
  if (!page || !page->host)
    return;
  int command = fn_cef_id_for_command_id_name(name);
  if (command > 0 && page->host->can_execute_chrome_command(page->host, command))
    page->host->execute_chrome_command(page->host, command, CEF_WOD_CURRENT_TAB);
}

@interface MoonshipApplication : NSApplication <CefAppProtocol>
@property(getter=isHandlingSendEvent) BOOL handlingSendEvent;
@end

@implementation MoonshipApplication
- (void)sendEvent:(NSEvent *)event {
  BOOL old = self.handlingSendEvent;
  self.handlingSendEvent = YES;
  @try {
    // These shortcuts would otherwise target the Terminal behind the page.
    if (selected && event.window == selected.nativeWindow && event.type == NSEventTypeKeyDown) {
      NSEventModifierFlags flags =
          event.modifierFlags & (NSEventModifierFlagCommand | NSEventModifierFlagShift |
                                 NSEventModifierFlagControl | NSEventModifierFlagOption);
      NSString *key = event.charactersIgnoringModifiers.lowercaseString;
      if (flags == NSEventModifierFlagCommand) {
        if ([key isEqual:@"l"]) {
          chromeCommand(selected, "IDC_FOCUS_LOCATION");
          return;
        }
        if ([key isEqual:@"f"]) {
          chromeCommand(selected, "IDC_FIND");
          return;
        }
        if ([key isEqual:@"g"]) {
          chromeCommand(selected, "IDC_FIND_NEXT");
          return;
        }
        if ([key isEqual:@"="] || [key isEqual:@"+"]) {
          chromeCommand(selected, "IDC_ZOOM_PLUS");
          return;
        }
        if ([key isEqual:@"-"]) {
          chromeCommand(selected, "IDC_ZOOM_MINUS");
          return;
        }
        if ([key isEqual:@"0"]) {
          chromeCommand(selected, "IDC_ZOOM_NORMAL");
          return;
        }
        if ([key isEqual:@"a"]) {
          [NSApp sendAction:@selector(selectAll:) to:nil from:self];
          return;
        }
        if ([key isEqual:@"w"]) {
          [selected requestClose];
          return;
        }
        if ([key isEqual:@"t"]) {
          [selected newTab:nil];
          return;
        }
        if ([key isEqual:@"r"]) {
          selected->browser->reload(selected->browser);
          return;
        }
        if ([key isEqual:@"["]) {
          selected->browser->go_back(selected->browser);
          return;
        }
        if ([key isEqual:@"]"]) {
          selected->browser->go_forward(selected->browser);
          return;
        }
      }
      if (flags == (NSEventModifierFlagCommand | NSEventModifierFlagShift)) {
        if ([key isEqual:@"b"]) {
          hideBrowser();
          return;
        }
        if ([key isEqual:@"g"]) {
          chromeCommand(selected, "IDC_FIND_PREVIOUS");
          return;
        }
        if ([key isEqual:@"r"]) {
          chromeCommand(selected, "IDC_RELOAD_BYPASSING_CACHE");
          return;
        }
        if ([key isEqual:@"+"]) {
          chromeCommand(selected, "IDC_ZOOM_PLUS");
          return;
        }
      }
      if (flags == (NSEventModifierFlagCommand | NSEventModifierFlagOption) && [key isEqual:@"i"]) {
        [selected inspect];
        return;
      }
      if (event.keyCode == 48 &&
          (flags == NSEventModifierFlagControl ||
           flags == (NSEventModifierFlagControl | NSEventModifierFlagShift))) {
        switchPage((flags & NSEventModifierFlagShift) ? -1 : 1);
        return;
      }
    }
    [super sendEvent:event];
  } @finally {
    self.handlingSendEvent = old;
  }
}
- (void)terminate:(id)sender {
  if (!started) {
    [super terminate:sender];
    return;
  }
  if (quitting)
    return;
  quitting = YES;
  assistPump();
  for (Page *page in pages.copy) {
    [page cancel:@"Moonship is closing"];
    if (page->host)
      page->host->close_browser(page->host, 1);
  }
  checkTermination();
}
@end

static void checkTermination(void) {
  if (!quitting || liveWindows || pages.count)
    return;
  dispatch_async(dispatch_get_main_queue(), ^{
    if (!started || liveWindows || pages.count)
      return;
    started = NO;
    fn_cef_shutdown();
    [NSApp terminate:nil];
  });
}

// Integrate with AppKit's run loop. Coalesce redundant deadlines, keeping
// earlier work. There is no periodic timer on a terminal at rest.
static uint64_t ticket;
static dispatch_time_t deadline;
static BOOL working;
static void schedule(cef_browser_process_handler_t *p, int64_t delay) {
  dispatch_time_t due = dispatch_time(DISPATCH_TIME_NOW, MIN(MAX(delay, 0), 60000) * NSEC_PER_MSEC);
  dispatch_async(dispatch_get_main_queue(), ^{
    if (!started || (deadline && deadline <= due))
      return;
    deadline = due;
    uint64_t mine = ++ticket;
    dispatch_after(due, dispatch_get_main_queue(), ^{
      if (!started || ticket != mine)
        return;
      deadline = 0;
      if (working) {
        schedule(NULL, 1);
        return;
      }
      working = YES;
      fn_cef_do_message_loop_work();
      working = NO;
    });
  });
}
// macOS can defer the wakeup of a hidden Chromium window. Bound the
// interval while a command is pending or a window is starting/closing.
static BOOL assisting;
static int remaining;
static void pumpStep(void) {
  assisting = NO;
  if (!started)
    return;
  if (remaining > 0)
    remaining--;
  BOOL needed = remaining > 0 || quitting;
  for (Page *p in pages)
    if (p.response)
      needed = YES;
  schedule(NULL, 0);
  if (needed) {
    assisting = YES;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 25 * NSEC_PER_MSEC), dispatch_get_main_queue(),
                   ^{
                     pumpStep();
                   });
  }
}
static void assistPump(void) {
  remaining = 40;
  if (!assisting)
    pumpStep();
}
static cef_runtime_style_t windowStyle(cef_window_delegate_t *self) {
  return CEF_RUNTIME_STYLE_CHROME;
}
static cef_runtime_style_t viewStyle(cef_browser_view_delegate_t *self) {
  return CEF_RUNTIME_STYLE_CHROME;
}
static cef_chrome_toolbar_type_t toolbarStyle(cef_browser_view_delegate_t *self,
                                              cef_browser_view_t *view) {
  releaseCEF(view);
  return CEF_CTT_NORMAL;
}
static cef_show_state_t hidden(cef_window_delegate_t *self, cef_window_t *window) {
  releaseCEF(window);
  return CEF_SHOW_STATE_HIDDEN;
}
static int frameless(cef_window_delegate_t *self, cef_window_t *window) {
  releaseCEF(window);
  return 1;
}
static int canClose(cef_window_delegate_t *self, cef_window_t *window) {
  Page *page = pageIn(window);
  int ok = !page || !page->host || page->host->try_close_browser(page->host);
  releaseCEF(window);
  return ok;
}
static void destroyed(cef_window_delegate_t *self, cef_window_t *window) {
  liveWindows--;
  releaseCEF(window);
  checkTermination();
}
static void beforeClose(cef_life_span_handler_t *self, cef_browser_t *browser) {
  Page *page = pageFor(browser);
  releaseCEF(browser);
  if (!page)
    return;
  BOOL front = selected == page;
  if (front)
    hideBrowser();
  [page cancel:@"The page closed"];
  [pages removeObject:page];
  if (lastSelected == page)
    lastSelected = nil;
  releaseCEF(page->observer);
  page->observer = NULL;
  releaseCEF(page->host);
  page->host = NULL;
  releaseCEF(page->browser);
  page->browser = NULL;
  releaseCEF(page->window);
  page->window = NULL;
  if (front && !quitting)
    [pages.lastObject activate:NO];
  updateTabs();
  checkTermination();
}
static void titleChanged(cef_display_handler_t *self, cef_browser_t *browser,
                         const cef_string_t *title) {
  Page *page = pageFor(browser);
  releaseCEF(browser);
  NSString *value = text(title);
  page.title = [value substringToIndex:MIN(value.length, 100)];
  updateTabs();
}
static void addressChanged(cef_display_handler_t *self, cef_browser_t *browser, cef_frame_t *frame,
                           const cef_string_t *url) {
  if (frame->is_main(frame)) {
    Page *page = pageFor(browser);
    page.address = text(url);
    updateTabs();
  }
  releaseCEF(frame);
  releaseCEF(browser);
}

static int beforeBrowse(cef_request_handler_t *self, cef_browser_t *browser, cef_frame_t *frame,
                        cef_request_t *request, int gesture, int redirect) {
  Page *page = pageFor(browser);
  BOOL deny = NO;
  if (frame->is_main(frame)) {
    cef_string_userfree_t raw = request->get_url(request);
    NSString *url = text(raw);
    // A page may not turn a web link into a local file or command.
    deny = !(webURL(url) || [url isEqual:@"about:blank"] || [url hasPrefix:@"blob:"] ||
             (!page.owner && gesture && [url hasPrefix:@"chrome://"]));
    if (raw)
      fn_cef_string_userfree_utf16_free(raw);
  }
  releaseCEF(frame);
  releaseCEF(request);
  releaseCEF(browser);
  return deny;
}
// Let Chromium split the envelope. Avoid parsing network data, script
// sources and other traffic that won't be shown by the console or log.
static NSDictionary *dictionary(const void *bytes, size_t length) {
  if (!length)
    return @{};
  NSData *data = [NSData dataWithBytesNoCopy:(void *)bytes length:length freeWhenDone:NO];
  id value = [NSJSONSerialization JSONObjectWithData:data options:0 error:nil];
  return [value isKindOfClass:NSDictionary.class] ? value : nil;
}

static void methodResult(cef_dev_tools_message_observer_t *self, cef_browser_t *browser, int serial,
                         int success, const void *bytes, size_t length) {
  Page *page = pageFor(browser);
  releaseCEF(browser);
  if (!page.pending || page.paused || serial != page.serial)
    return;
  if (length > 32 * 1024 * 1024) {
    [page cancel:@"Chromium response too large"];
    return;
  }
  NSDictionary *value = dictionary(bytes, length);
  if (!value) {
    [page cancel:@"Malformed Chromium response"];
    return;
  }
  [page received:value error:success ? nil : value[@"message"] ?: @"Chromium command failed"];
}

static void devToolsEvent(cef_dev_tools_message_observer_t *self, cef_browser_t *browser,
                          const cef_string_t *method, const void *bytes, size_t length) {
  Page *page = pageFor(browser);
  releaseCEF(browser);
  if (!page || page.paused || length > 256 * 1024)
    return;
  NSString *event = text(method);
  if (![event isEqual:@"Runtime.consoleAPICalled"] && ![event isEqual:@"Runtime.exceptionThrown"] &&
      ![event isEqual:@"Network.responseReceived"] && ![event isEqual:@"Network.loadingFailed"])
    return;
  NSDictionary *info = dictionary(bytes, length);
  if (info)
    [page observe:event info:info];
}

static cef_browser_view_delegate_t *popupDelegate(cef_browser_view_delegate_t *self,
                                                  cef_browser_view_t *source,
                                                  const cef_browser_settings_t *settings,
                                                  cef_client_t *c, int devTools) {
  releaseCEF(source);
  releaseCEF(c);
  if (devTools)
    return NULL;
  RETURN_HANDLER(views);
}
static int popupCreated(cef_browser_view_delegate_t *self, cef_browser_view_t *source,
                        cef_browser_view_t *popup, int devTools) {
  cef_browser_t *b = source->get_browser(source);
  Page *opener = b ? pageFor(b) : nil;
  releaseCEF(b);
  releaseCEF(source);
  if (!opener || devTools) {
    releaseCEF(popup);
    return 0;
  }
  Page *page = attachView(popup, opener.owner, YES);
  if (!page)
    return 0;
  if (opener.paused)
    [page toggleControl];
  if (selected == opener)
    [page activate:!opener.owner];
  return 1;
}

static NSString *startChromium(void) {
  if (started)
    return nil;
  if (library)
    return @"Chromium failed to start. Restart Moonship.";
  NSString *frameworks = NSBundle.mainBundle.privateFrameworksPath;
  NSString *path =
      [frameworks stringByAppendingPathComponent:
                      @"Chromium Embedded Framework.framework/Chromium Embedded Framework"];
  library = dlopen(path.fileSystemRepresentation, RTLD_LOCAL | RTLD_FIRST | RTLD_LAZY);
  if (!library)
    return [NSString stringWithUTF8String:dlerror()];
  API(cef_api_hash);
  API(cef_initialize);
#define LOAD(name)                                                                                 \
  if (!(fn_##name = dlsym(library, #name)))                                                        \
  return @"Missing CEF export " #name
  LOAD(cef_api_hash);
  if (!fn_cef_api_hash(CEF_API_VERSION, 0) ||
      strcmp(fn_cef_api_hash(CEF_API_VERSION, 0), CEF_API_HASH_PLATFORM))
    return @"Incompatible Chromium framework";
  LOAD(cef_initialize);
  LOAD(cef_shutdown);
  LOAD(cef_do_message_loop_work);
  LOAD(cef_id_for_command_id_name);
  LOAD(cef_browser_view_create);
  LOAD(cef_window_create_top_level);
  LOAD(cef_request_context_create_context);
  LOAD(cef_string_userfree_utf16_free);
#undef LOAD

  INIT(application);
  INIT(pump);
  INIT(client);
  INIT(life);
  INIT(views);
  INIT(windows);
  INIT(observer);
  INIT(display);
  INIT(navigation);
  application.value.get_browser_process_handler = getPump;
  pump.value.on_schedule_message_pump_work = schedule;
  client.value.get_life_span_handler = getLife;
  client.value.get_display_handler = getDisplay;
  client.value.get_request_handler = getNavigation;
  life.value.on_before_close = beforeClose;
  display.value.on_title_change = titleChanged;
  display.value.on_address_change = addressChanged;
  navigation.value.on_before_browse = beforeBrowse;
  observer.value.on_dev_tools_method_result = methodResult;
  observer.value.on_dev_tools_event = devToolsEvent;
  windows.value.get_window_runtime_style = windowStyle;
  windows.value.get_initial_show_state = hidden;
  windows.value.is_frameless = frameless;
  windows.value.can_close = canClose;
  windows.value.on_window_destroyed = destroyed;
  views.value.get_browser_runtime_style = viewStyle;
  views.value.get_chrome_toolbar_type = toolbarStyle;
  views.value.get_delegate_for_popup_browser_view = popupDelegate;
  views.value.on_popup_browser_view_created = popupCreated;

  char *args[] = {(char *)NSBundle.mainBundle.executablePath.fileSystemRepresentation,
                  "--no-first-run",
                  "--no-default-browser-check",
                  "--disable-background-networking",
                  "--use-mock-keychain",
                  "--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1",
                  NULL};
  // Only the private test window uses Chromium's test keychain.
  cef_main_args_t argv = {testing ? 6 : 4, args};
  NSString *home = NSProcessInfo.processInfo.environment[@"HOME"];
  if (!home.isAbsolutePath)
    return @"Missing home directory";
  NSString *root = [home stringByAppendingPathComponent:
                             @"Library/Application Support/com.bgnresearch.moonship/Chromium"];
  if (testing) {
    NSString *runtime = NSProcessInfo.processInfo.environment[@"MOONSHIP_RUNTIME_DIR"];
    if (!runtime.isAbsolutePath)
      return @"Tests require a private runtime directory";
    root = [runtime stringByAppendingPathComponent:@"Chromium"];
  }
  cef_settings_t options = {.size = sizeof(options),
                            .external_message_pump = 1,
                            .log_severity = LOGSEVERITY_WARNING,
                            .background_color = 0xffffffff};
  options.root_cache_path = string(root);
  options.cache_path = string([root stringByAppendingPathComponent:@"Default"]);
  options.keychain_service_name = string(@"Moonship Chromium Safe Storage");
  options.keychain_account_name = string(@"Moonship Chromium");
  options.browser_subprocess_path = string([frameworks
      stringByAppendingPathComponent:@"Moonship Helper.app/Contents/MacOS/Moonship Helper"]);
  retainCEF(&application.value);
  started = fn_cef_initialize(&argv, &options, &application.value, NULL);
  free(options.root_cache_path.str);
  free(options.cache_path.str);
  free(options.browser_subprocess_path.str);
  free(options.keychain_service_name.str);
  free(options.keychain_account_name.str);
  return started ? nil : @"Chromium initialization failed";
}

static NSRect panelFrame(void) {
  NSWindow *parent = terminal.window;
  NSRect available = [parent convertRectToScreen:parent.contentLayoutRect];
  // Stay clear of Moonship's draggable title area and traffic lights.
  available.size.height = MAX(100, available.size.height - 32);
  CGFloat wide = NSWidth(available);
  CGFloat width = expanded || wide < 980 ? wide : MAX(520, floor(wide * 0.50));
  available.origin.x += wide - width;
  available.size.width = width;
  return NSInsetRect(available, 4, 4);
}

// Coalesce a tab switch (hide + show) into one terminal resize.
static BOOL layoutPending;
static void layoutTerminal(void) {
  if (layoutPending)
    return;
  layoutPending = YES;
  dispatch_async(dispatch_get_main_queue(), ^{
    layoutPending = NO;
    NSView *view = terminal;
    if (!view || !view.window || quitting)
      return;
    CGFloat width = selected ? NSWidth(panelFrame()) + 8 : 0;
    reserveWidth((__bridge void *)view,
                 width >= NSWidth(view.window.contentLayoutRect) ? 0 : width);
  });
}
static void fitBrowser(void) {
  if (!selected || !terminal.window)
    return;
  NSRect frame = panelFrame();
  [selected.nativeWindow setFrame:frame display:YES];
  layoutTerminal();
}

static void hideBrowser(void) {
  if (!selected)
    return;
  Page *page = selected;
  lastSelected = page;
  selected = nil;
  layoutTerminal();
  if (page.nativeWindow.parentWindow)
    [terminal.window removeChildWindow:page.nativeWindow];
  if (page->window)
    page->window->hide(page->window);
  if (!testing) {
    [terminal.window makeKeyWindow];
    [terminal.window makeFirstResponder:terminal];
  }
}

static void updateTabs(void) {
  if (!selected)
    return;
  NSPopUpButton *tabs = selected.tabs;
  [tabs removeAllItems];
  for (Page *page in pages) {
    NSString *name = page.title.length ? page.title : @"New page";
    // Chrome creates some popups without an omnibox. Show the actual
    // address in the page picker, independent of the document title.
    if (!page->toolbar.height)
      name = page.address.length ? page.address : @"about:blank";
    NSMenuItem *item = [[NSMenuItem alloc] initWithTitle:name action:NULL keyEquivalent:@""];
    item.toolTip = page.address;
    item.tag = page.number;
    [tabs.menu addItem:item];
  }
  [tabs selectItemWithTag:selected.number];
  selected.takeControl.hidden = !selected.owner;
  selected.takeControl.title =
      selected.paused ? @"Return control"
                      : [NSString stringWithFormat:@"Terminal %u · Take control", selected.owner];
}
static void switchPage(NSInteger delta) {
  if (!pages.count)
    return;
  NSInteger i = selected ? [pages indexOfObject:selected] : 0;
  [pages[(i + delta + pages.count) % pages.count] activate:YES];
}

static NSButton *icon(NSString *name, NSString *label, id target, SEL action) {
  NSImage *image = [NSImage imageWithSystemSymbolName:name accessibilityDescription:label];
  NSButton *button = [NSButton buttonWithImage:image target:target action:action];
  button.bordered = NO;
  button.toolTip = label;
  [button.widthAnchor constraintEqualToConstant:25].active = YES;
  return button;
}

@implementation Page
- (void)buildStrip {
  NSView *root = self.nativeWindow.contentView;
  NSStackView *strip = [NSStackView stackViewWithViews:@[]];
  strip.translatesAutoresizingMaskIntoConstraints = NO;
  strip.orientation = NSUserInterfaceLayoutOrientationHorizontal;
  strip.alignment = NSLayoutAttributeCenterY;
  strip.spacing = 5;
  strip.edgeInsets = NSEdgeInsetsMake(3, 8, 3, 8);
  [root addSubview:strip];
  [NSLayoutConstraint activateConstraints:@[
    [strip.leadingAnchor constraintEqualToAnchor:root.leadingAnchor],
    [strip.trailingAnchor constraintEqualToAnchor:root.trailingAnchor],
    [strip.topAnchor constraintEqualToAnchor:root.topAnchor],
    [strip.heightAnchor constraintEqualToConstant:stripHeight]
  ]];
  self.tabs = [[NSPopUpButton alloc] initWithFrame:NSZeroRect pullsDown:NO];
  self.tabs.autoenablesItems = NO;
  self.tabs.target = self;
  self.tabs.action = @selector(pick:);
  self.tabs.toolTip = @"Choose a browser page";
  [self.tabs setContentHuggingPriority:1 forOrientation:NSLayoutConstraintOrientationHorizontal];
  [self.tabs setContentCompressionResistancePriority:1
                                      forOrientation:NSLayoutConstraintOrientationHorizontal];
  [strip addArrangedSubview:self.tabs];
  [strip addArrangedSubview:icon(@"plus", @"New browser page", self, @selector(newTab:))];
  self.takeControl = [NSButton buttonWithTitle:@"Take control" target:self action:@selector(take:)];
  [strip addArrangedSubview:self.takeControl];
  [strip addArrangedSubview:icon(@"chevron.left.forwardslash.chevron.right", @"Developer Tools",
                                 self, @selector(tools:))];
  [strip addArrangedSubview:icon(@"rectangle.expand.vertical", @"Change browser width", self,
                                 @selector(expand:))];
  [strip addArrangedSubview:icon(@"minus", @"Hide browser (⇧⌘B)", self, @selector(hide:))];
  [strip addArrangedSubview:icon(@"xmark", @"Close browser page (⌘W)", self, @selector(closeTab:))];
}
- (void)activate:(BOOL)focus {
  if (selected != self) {
    hideBrowser();
    selected = self;
    updateTabs();
    fitBrowser();
    if (testing) {
      self.nativeWindow.alphaValue = 0;
      self.nativeWindow.ignoresMouseEvents = YES;
    }
    [terminal.window addChildWindow:self.nativeWindow ordered:NSWindowAbove];
    [self.nativeWindow orderFront:nil];
  }
  if (!testing && focus) {
    [self.nativeWindow makeKeyWindow];
    host->set_focus(host, 1);
  }
}
- (void)pick:(NSPopUpButton *)sender {
  for (Page *page in pages)
    if (page.number == sender.selectedTag) {
      [page activate:YES];
      break;
    }
}
- (void)newTab:(id)sender {
  NSString *error;
  Page *page = newPage(0, @"about:blank", &error);
  [page activate:YES];
  if (!testing)
    chromeCommand(page, "IDC_FOCUS_LOCATION");
}
- (void)closeTab:(id)sender {
  [self requestClose];
}
- (void)requestClose {
  if (host) {
    host->close_browser(host, 0);
    assistPump();
  }
}
- (void)hide:(id)sender {
  hideBrowser();
}
- (void)expand:(id)sender {
  expanded = !expanded;
  fitBrowser();
}
- (void)take:(id)sender {
  [self toggleControl];
}
- (void)tools:(id)sender {
  [self inspect];
}
- (void)inspect {
  if (!host || testing)
    return;
  cef_window_info_t wi = {.size = sizeof(wi)};
  cef_browser_settings_t bs = {.size = sizeof(bs)};
  host->show_dev_tools(host, &wi, NULL, &bs, NULL);
}
- (void)toggleControl {
  if (!self.owner)
    return;
  BOOL pause = !self.paused;
  // Pages in one Terminal share a request context. Revoke all of them,
  // including popups, so an adjacent page cannot read a paused profile.
  for (Page *p in pages) {
    if (p.owner != self.owner)
      continue;
    p.paused = pause;
    [p cancel:@"The user has taken control"];
    [p.console removeAllObjects];
    [p.network removeAllObjects];
  }
  updateTabs();
}
@end

// Consumes the reference to the BrowserView. Each Chrome-style view has
// its own CEF window. Only the selected one is attached to the App.
static Page *attachView(cef_browser_view_t *view, unsigned owner, BOOL popup) {
  retainCEF(&windows.value);
  cef_window_t *window = fn_cef_window_create_top_level(&windows.value);
  if (!window) {
    releaseCEF(view);
    return nil;
  }
  liveWindows++;
  cef_panel_t *panel = &window->base;
  NSRect frame = panelFrame();
  cef_size_t size = {(int)NSWidth(frame), (int)NSHeight(frame)};
  panel->base.set_size(&panel->base, &size);
  cef_box_layout_settings_t box = {.size = sizeof(box),
                                   .cross_axis_alignment = CEF_AXIS_ALIGNMENT_STRETCH};
  box.inside_border_insets.top = stripHeight;
  cef_box_layout_t *layout = panel->set_to_box_layout(panel, &box);
  retainCEF(view);
  panel->add_child_view(panel, &view->base);
  retainCEF(view);
  layout->set_flex_for_view(layout, &view->base, 1);
  releaseCEF(layout);
  cef_view_t *toolbar = view->get_chrome_toolbar(view);
  cef_browser_t *browser = view->get_browser(view);
  if ((!toolbar && !popup) || !browser || !native(window) ||
      view->get_runtime_style(view) != CEF_RUNTIME_STYLE_CHROME) {
    releaseCEF(toolbar);
    releaseCEF(browser);
    releaseCEF(view);
    window->close(window);
    releaseCEF(window);
    return nil;
  }
  if (toolbar) {
    retainCEF(toolbar);
    panel->add_child_view_at(panel, toolbar, 0);
    toolbar->set_visible(toolbar, 1);
  }
  panel->layout(panel);
  Page *page = [Page new];
  page->browser = browser;
  page->window = window;
  if (toolbar)
    page->toolbar = toolbar->get_bounds(toolbar);
  page->content = view->base.get_bounds(&view->base);
  page->host = browser->get_host(browser);
  page.nativeWindow = native(window);
  page.number = ++nextNumber;
  page.owner = owner;
  page.console = [NSMutableArray array];
  page.network = [NSMutableArray array];
  [pages addObject:page];
  assistPump();
  [page buildStrip];
  if (owner) {
    retainCEF(&observer.value);
    page->observer = page->host->add_dev_tools_message_observer(page->host, &observer.value);
    [page startObserving];
  }
  releaseCEF(toolbar);
  releaseCEF(view);
  updateTabs();
  return page;
}

static Page *newPage(unsigned owner, NSString *url, NSString **error) {
  if (quitting) {
    *error = @"Moonship is closing";
    return nil;
  }
  if (!webURL(url) && !(owner == 0 && [url isEqual:@"about:blank"])) {
    *error = @"Expected an HTTP or HTTPS URL";
    return nil;
  }
  for (Page *p in pages) {
    if (p.owner == owner && p.paused) {
      *error = @"The user has taken control";
      return nil;
    }
  }
  *error = startChromium();
  if (*error)
    return nil;
  cef_request_context_t *context = NULL;
  if (owner) {
    for (Page *p in pages) {
      if (p.owner == owner && p->host) {
        context = p->host->get_request_context(p->host);
        break;
      }
    }
    if (!context) {
      cef_request_context_settings_t settings = {.size = sizeof(settings)};
      context = fn_cef_request_context_create_context(&settings, NULL);
    }
    if (!context) {
      *error = @"Cannot isolate the page";
      return nil;
    }
  }
  cef_browser_settings_t settings = {.size = sizeof(settings)};
  cef_string_t address = string(url);
  retainCEF(&client.value);
  retainCEF(&views.value);
  cef_browser_view_t *view =
      fn_cef_browser_view_create(&client.value, &address, &settings, NULL, context, &views.value);
  free(address.str);
  Page *page = view ? attachView(view, owner, NO) : nil;
  if (!page)
    *error = @"Cannot create a Chrome-style browser page";
  return page;
}

NSData *jsonData(id value) {
  return [NSJSONSerialization dataWithJSONObject:value
                                         options:NSJSONWritingFragmentsAllowed
                                           error:NULL];
}
BOOL webURL(NSString *url) {
  if (![url isKindOfClass:NSString.class] || url.length > 65536 ||
      [url rangeOfCharacterFromSet:NSCharacterSet.controlCharacterSet].location != NSNotFound)
    return NO;
  NSURLComponents *parts = [NSURLComponents componentsWithString:url];
  return parts.host.length && !parts.user && !parts.password &&
         ([parts.scheme.lowercaseString isEqual:@"http"] ||
          [parts.scheme.lowercaseString isEqual:@"https"]);
}
static NSData *line(NSString *s) {
  return [[s stringByAppendingString:@"\n"] dataUsingEncoding:NSUTF8StringEncoding];
}
void agentRequest(unsigned owner, NSArray<NSString *> *args, Response reply) {
  NSString *cmd = args.firstObject;
  if (quitting) {
    reply(nil, @"Moonship is closing");
    return;
  }
  if ([cmd isEqual:@"list"] && args.count == 1) {
    NSMutableArray *rows = [NSMutableArray array];
    for (Page *p in pages)
      if (p.owner == owner) {
        [rows addObject:@{@"page":@(p.number),@"title":p.paused ? @"" : p.title ?: @"",
                        @"url":p.paused ? @"" : p.address ?: @"",
                        @"selected":@(p==selected),@"paused":@(p.paused)}];
      }
    reply(jsonData(rows), nil);
    return;
  }
  if ([cmd isEqual:@"open"] && args.count == 2) {
    NSString *error = nil;
    Page *p = newPage(owner, args[1], &error);
    if (!p) {
      reply(nil, error);
      return;
    }
    if (!selected || selected.owner == owner)
      [p activate:NO];
    reply(line([@(p.number) stringValue]), nil);
    return;
  }
  if (args.count < 2) {
    reply(nil, @"See moonship browser help for the command and page id");
    return;
  }
  for (Page *p in pages) {
    if (p.owner != owner || ![args[1] isEqual:@(p.number).stringValue])
      continue;
    if (p.paused) {
      reply(nil, @"The user has taken control");
      return;
    }
    [p run:args reply:reply];
    assistPump();
    return;
  }
  reply(nil, @"No such page in this Terminal");
}

// The sole socket writer owns fd. Never block the main thread on a reader.
static void answer(int fd, NSData *data, NSString *error) {
  dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
    @autoreleasepool {
      NSData *body = error ? [error dataUsingEncoding:NSUTF8StringEncoding] : data;
      uint8_t code = error ? 1 : 0;
      int yes = 1;
      setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &yes, sizeof(yes));
      uint32_t length = htonl((uint32_t)body.length);
      if (write(fd, &code, 1) == 1 && write(fd, &length, sizeof(length)) == sizeof(length)) {
        const uint8_t *bytes = body.bytes;
        size_t left = body.length;
        while (left) {
          ssize_t n = write(fd, bytes, left);
          if (n < 0 && errno == EINTR)
            continue;
          if (n <= 0)
            break;
          bytes += n;
          left -= n;
        }
      }
      close(fd);
    }
  });
}

// The bytes belong to Rust for the duration of the call only.
void moonship_browser_submit_v1(unsigned owner, const void *input, size_t length, int fd) {
  @autoreleasepool {
    NSString *request = [[NSString alloc] initWithBytes:input
                                                 length:length
                                               encoding:NSUTF8StringEncoding];
    NSArray *args = [request componentsSeparatedByString:@"\0"];
    dispatch_async(dispatch_get_main_queue(), ^{
      agentRequest(owner, args, ^(NSData *data, NSString *error) {
        answer(fd, data, error);
      });
    });
  }
}

static NSString *actionResult;
const char *moonship_browser_action_v1(void *raw, const char *action,
                                       void (*reserve)(void *, double)) {
  if (!strcmp(action, "install")) {
    MoonshipApplication *app = [MoonshipApplication sharedApplication];
    return [app isKindOfClass:MoonshipApplication.class] ? "installed" : NULL;
  }
  if (!strncmp(action, "bind", 4)) {
    terminal = (__bridge NSView *)raw;
    reserveWidth = reserve;
    testing = !strcmp(action, "bind-test");
    pages = [NSMutableArray array];
    nextNumber = (int)arc4random_uniform(900000) + 100000;
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    for (NSString *event in @[
           NSWindowDidResizeNotification, NSWindowDidChangeScreenNotification,
           NSWindowDidExitFullScreenNotification, NSWindowDidEnterFullScreenNotification
         ]) {
      [center addObserverForName:event
                          object:terminal.window
                           queue:nil
                      usingBlock:^(NSNotification *note) {
                        fitBrowser();
                      }];
    }
    return "bound";
  }
  if (!strcmp(action, "toggle") && selected)
    hideBrowser();
  else if (!strcmp(action, "toggle") && pages.count)
    [(lastSelected ?: pages.lastObject) activate:YES];
  else if (!strcmp(action, "toggle") || !strncmp(action, "open ", 5)) {
    NSString *url =
        !strcmp(action, "toggle") ? @"about:blank" : [NSString stringWithUTF8String:action + 5];
    NSString *error = nil;
    Page *p = newPage(0, url, &error);
    if (!p) {
      if (!testing) {
        NSAlert *alert = [NSAlert new];
        alert.messageText = @"Could not open Chromium";
        alert.informativeText = error;
        [alert beginSheetModalForWindow:terminal.window completionHandler:nil];
      }
      return NULL;
    }
    [p activate:YES];
    if (!testing && [url isEqual:@"about:blank"])
      chromeCommand(p, "IDC_FOCUS_LOCATION");
  } else if (testing) {
    if (!strcmp(action, "take") && !selected.paused)
      [selected toggleControl];
    if (!strcmp(action, "return") && selected.paused)
      [selected toggleControl];
    if (!strcmp(action, "close"))
      [selected requestClose];
    if (!strcmp(action, "next"))
      switchPage(1);
  }
  if (!testing)
    return "ok";
  NSDictionary *state = @{
    @"attached" : @(selected && selected.nativeWindow.parentWindow == terminal.window &&
                    NSContainsRect(terminal.window.frame, selected.nativeWindow.frame)),
    @"loaded" :
        @(selected && selected.title.length && !selected->browser->is_loading(selected->browser)),
    @"visible" : @(selected && selected.nativeWindow.isVisible &&
                   selected->window->base.base.is_visible(&selected->window->base.base)),
    @"pages" : @(pages.count),
    @"started" : @(started),
    @"page" : @(selected.number),
    @"owner" : @(selected.owner),
    @"paused" : @(selected.paused),
    @"chrome" : @(selected &&
                  selected->host->get_runtime_style(selected->host) == CEF_RUNTIME_STYLE_CHROME),
    @"toolbar" : @(selected ? selected->toolbar.height : 0),
    @"content" : @(selected ? selected->content.height : 0)
  };
  actionResult = [[NSString alloc] initWithData:jsonData(state) encoding:NSUTF8StringEncoding];
  return actionResult.UTF8String;
}
