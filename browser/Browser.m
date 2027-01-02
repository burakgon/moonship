// Chrome style is only available on macOS when CEF owns its window.
// Attach a frameless child to the Moonship window for each page shown,
// where the window lays it out: a tab, or beside a Terminal. The Metal
// view, its PTY and scrollback stay intact.
#import "Capture.h"
#include "Zone.h"
#include "include/cef_application_mac.h"
#include "include/cef_id_mappers.h"
#include "include/capi/views/cef_browser_view_delegate_capi.h"
#include "include/capi/views/cef_window_delegate_capi.h"
#include "include/capi/views/cef_box_layout_capi.h"
#include "include/capi/cef_request_context_capi.h"
#include "include/capi/cef_load_handler_capi.h"
#include "include/capi/cef_download_handler_capi.h"
#include <Carbon/Carbon.h>
#import <QuartzCore/QuartzCore.h>
#include <dlfcn.h>
#include <signal.h>
#include <stdatomic.h>
#include <sys/socket.h>
#include <arpa/inet.h>
#include <unistd.h>

// The windows that show pages, each by its view, the main one's first: a
// page no window asked for, or whose window closed, is its.
static NSMutableArray<NSView *> *homes;
static void (*notifyPane)(void *, unsigned, unsigned);
static BOOL testing, isolatedProfile, started, quitting;
// The window a tab is dragged in, if any.
static __weak NSView *dragging;
// What each window drew over its pages, as x, y, width, height and round in
// points from its top left, and the windows with a menu open. A page is a
// window of its own above them, which would hide both.
static NSMapTable<NSView *, NSArray<NSArray<NSNumber *> *> *> *drawnOver;
static NSHashTable<NSView *> *menuOpen;
// The window's view that took a press through a page, until the button is let
// go, and the one the pointer is on through a page.
static __weak NSView *pressedThrough, *hoveredThrough;
static NSMutableArray<Page *> *pages;
static Page *selected;
static NSTimeInterval activated;
static NSUInteger shows;
// The card's colour, as ARGB, and whether the theme is dark: a page's
// toolbar is of the card it lies in.
static cef_color_t cardColor;
static BOOL cardDark;

static NSView *homeIn(NSWindow *window) {
  for (NSView *home in homes)
    if (window && home.window == window)
      return home;
  return nil;
}
static BOOL browserFirstMouse(NSWindow *parent, NSTimeInterval timestamp) {
  if (!parent || parent.attachedSheet || NSApp.modalWindow ||
      (!testing && (!NSApp.active || timestamp <= activated)))
    return NO;
  for (Page *p in pages)
    if (p.nativeWindow.parentWindow == parent)
      return YES;
  return NO;
}

BOOL browserTesting(void) { return testing; }
static int nextNumber;
// Addresses of pages closed lately, the last first to come back, in the
// window that had the page.
static NSMutableArray<NSMutableDictionary *> *closed;
// The one of `computer`'s browser: empty for this one's own.
static NSMutableDictionary *lastClosed(NSView *home, NSString *computer) {
  for (NSMutableDictionary *entry in closed.reverseObjectEnumerator)
    if (entry[@"home"] == home && [computerOf(entry[@"profile"]) isEqual:computer])
      return entry;
  return nil;
}
static int liveWindows;
// The windows that are Chromium's own, by the numbers of their browsers: of
// Developer Tools, of a page's source, and what else it opens by itself. No
// page of ours is in them. They go with the App: it cannot end with one open.
static NSMutableDictionary<NSNumber *, NSValue *> *ownWindows;
static void *library;

#define API(name) static __typeof__(&name) fn_##name
API(cef_do_message_loop_work);
API(cef_id_for_command_id_name);
API(cef_shutdown);
API(cef_browser_view_create);
API(cef_window_create_top_level);
API(cef_string_userfree_utf16_free);
API(cef_string_list_size);
API(cef_string_list_value);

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
HANDLER(cef_client_t, ownClient);
HANDLER(cef_life_span_handler_t, ownLife);
HANDLER(cef_load_handler_t, ownLoads);
HANDLER(cef_display_handler_t, display);
HANDLER(cef_request_handler_t, navigation);
HANDLER(cef_command_handler_t, commands);
HANDLER(cef_dev_tools_message_observer_t, observer);
HANDLER(cef_window_delegate_t, windows);
HANDLER(cef_browser_view_delegate_t, views);
HANDLER(cef_load_handler_t, loads);
HANDLER(cef_download_handler_t, downloads);
HANDLER(cef_download_image_callback_t, icons);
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
static cef_command_handler_t *getCommands(cef_client_t *c) { RETURN_HANDLER(commands); }
static cef_request_handler_t *getNavigation(cef_client_t *c) { RETURN_HANDLER(navigation); }
static cef_load_handler_t *getLoads(cef_client_t *c) { RETURN_HANDLER(loads); }
static cef_download_handler_t *getDownloads(cef_client_t *c) { RETURN_HANDLER(downloads); }
static cef_client_t *getOwnClient(cef_browser_process_handler_t *p) { RETURN_HANDLER(ownClient); }
static cef_life_span_handler_t *getOwnLife(cef_client_t *c) { RETURN_HANDLER(ownLife); }
static cef_load_handler_t *getOwnLoads(cef_client_t *c) { RETURN_HANDLER(ownLoads); }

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

static void detach(Page *page);
static void present(Page *page);
static void roundCorners(Page *page);
static void tell(Page *page, PageNews news);
static void fitBrowser(void);
static void checkTermination(void);
static void closeOwn(cef_browser_t *browser);
static void assistPump(void);
static void finishBrowserInput(void);
static Page *newPage(NSView *home, unsigned opener, NSString *url, NSString *origin,
                     NSString *profile, NSString **error);
static Page *attachView(cef_browser_view_t *view, NSView *home, unsigned opener, NSString *origin,
                        NSString *profile, BOOL popup);

// A page right after the one it comes from: the window decides where.
static Page *openAfter(Page *source, NSString *url) {
  if (quitting || !source->host)
    return nil;
  NSString *error = nil;
  NSString *origin = [NSString stringWithFormat:@"page %d", source.number];
  Page *page = newPage(source.home, source.opener, url, origin, source.profile, &error);
  if (!page)
    browserNotice(source, error);
  return page;
}

static void chromeCommand(Page *page, const char *name) {
  if (!page || !page->host)
    return;
  int command = fn_cef_id_for_command_id_name(name);
  if (command > 0 && page->host->can_execute_chrome_command(page->host, command))
    page->host->execute_chrome_command(page->host, command, CEF_WOD_CURRENT_TAB);
}

// Resolve the native omnibox inside this window. Never search the DOM,
// popups, or another application's accessibility tree.
static id locationField(id node, BOOL inToolbar, unsigned depth) {
  if (!depth || ![node respondsToSelector:@selector(accessibilityRole)])
    return nil;
  NSString *role = [node accessibilityRole];
  if (inToolbar && [role isEqual:NSAccessibilityTextFieldRole])
    return node;
  if ([role isEqual:NSAccessibilityToolbarRole])
    inToolbar = YES;
  else if (![role isEqual:NSAccessibilityGroupRole] && ![role isEqual:NSAccessibilityUnknownRole])
    return nil;
  if ([node respondsToSelector:@selector(accessibilityChildren)])
    for (id child in [node accessibilityChildren]) {
      id field = locationField(child, inToolbar, depth - 1);
      if (field)
        return field;
    }
  return nil;
}

static NSString *browserKey(NSEvent *event) {
  NSString *key = event.charactersIgnoringModifiers.lowercaseString;
  if (!(event.modifierFlags & NSEventModifierFlagCommand))
    return key;
  // Prefer the translated symbol. The US equals key is minus on
  // Turkish Q PC. Use physical keys only for non-ASCII shortcuts.
  if (key.length != 1 || [key characterAtIndex:0] <= 127)
    return key;
  switch (event.keyCode) {
    case kVK_ANSI_LeftBracket: return @"[";
    case kVK_ANSI_RightBracket: return @"]";
    case kVK_ANSI_A: return @"a";
    case kVK_ANSI_B: return @"b";
    case kVK_ANSI_C: return @"c";
    case kVK_ANSI_F: return @"f";
    case kVK_ANSI_G: return @"g";
    case kVK_ANSI_I: return @"i";
    case kVK_ANSI_K: return @"k";
    case kVK_ANSI_L: return @"l";
    case kVK_ANSI_M: return @"m";
    case kVK_ANSI_R: return @"r";
    case kVK_ANSI_T: return @"t";
    case kVK_ANSI_W: return @"w";
    default: return key;
  }
}

// A Chrome menu is a popup-level child of the browser. An outside press
// dismisses it through a local event monitor. Remember the owner before
// dispatch, while the menu is still present. Never intercept its items,
// submenus, address suggestions or a sheet.
static NSWindow *outsideMenuPress(NSEvent *event) {
  NSWindow *owner = NSApp.keyWindow;
  NSWindow *parent = owner.parentWindow;
  if (testing || !homeIn(parent) || !owner.childWindows.count ||
      (event.window != parent && event.window != owner) ||
      !browserFirstMouse(parent, event.timestamp))
    return nil;
  for (NSWindow *child in owner.childWindows)
    if (child.visible && child.level == NSPopUpMenuWindowLevel)
      return owner;
  return nil;
}

// The window's own keys, typed in a page: tabs, Search and its menus. The
// menu bar has them, so a page needs no numbers of its own.
static BOOL windowShortcut(NSEvent *event, NSEventModifierFlags flags, NSString *key) {
  NSEventModifierFlags command = NSEventModifierFlagCommand, shift = NSEventModifierFlagShift;
  NSEventModifierFlags option = NSEventModifierFlagOption, control = NSEventModifierFlagControl;
  if (event.keyCode == kVK_Tab)
    return flags == control || flags == (control | shift);
  if (flags == command)
    return (key.length == 1 && key.intValue >= 1 && key.intValue <= 9) ||
           [@[ @"p", @"n", @"j", @"," ] containsObject:key];
  if (flags == (command | shift))
    return [@[ @"p", @"b", @"t", @"[", @"]" ] containsObject:key] || event.keyCode == kVK_Return;
  if (flags == (command | option))
    return event.keyCode >= kVK_LeftArrow && event.keyCode <= kVK_UpArrow;
  return NO;
}

// The window's menu item a key stands for, found by what its key types and
// the modifiers held: a capital letter holds Shift.
static NSMenuItem *menuItemFor(NSMenu *menu, NSString *key, NSEventModifierFlags flags) {
  NSEventModifierFlags held = NSEventModifierFlagCommand | NSEventModifierFlagShift |
                              NSEventModifierFlagControl | NSEventModifierFlagOption;
  for (NSMenuItem *item in menu.itemArray) {
    if (item.submenu) {
      NSMenuItem *found = menuItemFor(item.submenu, key, flags);
      if (found)
        return found;
      continue;
    }
    NSString *equivalent = item.keyEquivalent, *lower = equivalent.lowercaseString;
    NSEventModifierFlags mask = item.keyEquivalentModifierMask & held;
    if (![lower isEqual:equivalent])
      mask |= NSEventModifierFlagShift;
    if (equivalent.length && [lower isEqual:key] && mask == flags && item.enabled && item.action)
      return item;
  }
  return nil;
}

// What is cut out of a page: what its window drew over it, in points from
// the page's own top left.
static NSArray<NSArray<NSNumber *> *> *cutsOf(Page *page) {
  NSMutableArray *cuts = [NSMutableArray array];
  NSRect whole = NSMakeRect(0, 0, NSWidth(page.frame), NSHeight(page.frame));
  for (NSArray<NSNumber *> *over in page.home ? [drawnOver objectForKey:page.home] : nil) {
    NSRect r = NSMakeRect(over[0].doubleValue - NSMinX(page.frame), over[1].doubleValue - NSMinY(page.frame),
                          over[2].doubleValue, over[3].doubleValue);
    if (NSIntersectsRect(whole, r))
      [cuts addObject:@[ @(NSMinX(r)), @(NSMinY(r)), @(NSWidth(r)), @(NSHeight(r)), over[4] ]];
  }
  return cuts;
}
// Gives the window's view what the pointer did in a page's window.
static void passThrough(NSEvent *event, NSView *home) {
  BOOL moved = event.type == NSEventTypeMouseMoved;
  NSPoint screen = [event.window convertPointToScreen:event.locationInWindow];
  NSEvent *passed = [NSEvent mouseEventWithType:event.type
                                       location:[home.window convertPointFromScreen:screen]
                                  modifierFlags:event.modifierFlags
                                      timestamp:event.timestamp
                                   windowNumber:home.window.windowNumber
                                        context:nil
                                    eventNumber:0
                                     clickCount:moved ? 0 : event.clickCount
                                       pressure:moved ? 0 : event.pressure];
  switch (event.type) {
    case NSEventTypeLeftMouseDown: [home mouseDown:passed]; break;
    case NSEventTypeLeftMouseUp: [home mouseUp:passed]; break;
    case NSEventTypeLeftMouseDragged: [home mouseDragged:passed]; break;
    case NSEventTypeRightMouseDown: [home rightMouseDown:passed]; break;
    case NSEventTypeRightMouseUp: [home rightMouseUp:passed]; break;
    case NSEventTypeRightMouseDragged: [home rightMouseDragged:passed]; break;
    case NSEventTypeOtherMouseDown: [home otherMouseDown:passed]; break;
    case NSEventTypeOtherMouseUp: [home otherMouseUp:passed]; break;
    case NSEventTypeOtherMouseDragged: [home otherMouseDragged:passed]; break;
    default: [home mouseMoved:passed]; break;
  }
}
// Whether what the pointer did in a page's window was for what our window
// drew over it there, and went to that.
static BOOL tookThrough(NSEvent *event) {
  BOOL down = NO, up = NO, dragged = NO, moved = NO;
  switch (event.type) {
    case NSEventTypeLeftMouseDown:
    case NSEventTypeRightMouseDown:
    case NSEventTypeOtherMouseDown: down = YES; break;
    case NSEventTypeLeftMouseUp:
    case NSEventTypeRightMouseUp:
    case NSEventTypeOtherMouseUp: up = YES; break;
    case NSEventTypeLeftMouseDragged:
    case NSEventTypeRightMouseDragged:
    case NSEventTypeOtherMouseDragged: dragged = YES; break;
    case NSEventTypeMouseMoved: moved = YES; break;
    default: return NO;
  }
  NSView *pressed = pressedThrough, *hovered = hoveredThrough;
  if (pressed && event.window && (up || dragged)) {
    if (up)
      pressedThrough = nil;
    passThrough(event, pressed);
    return YES;
  }
  if (!(down || moved) || !event.window || (!drawnOver.count && !hovered))
    return NO;
  Page *page = nil;
  for (Page *p in pages)
    if (p.nativeWindow == event.window)
      page = p;
  BOOL over = NO;
  if (page.home.window) {
    NSPoint at = event.locationInWindow;
    at.y = NSHeight(event.window.frame) - at.y;
    for (NSArray<NSNumber *> *cut in cutsOf(page))
      over |= NSPointInRect(at, NSMakeRect(cut[0].doubleValue, cut[1].doubleValue, cut[2].doubleValue,
                                           cut[3].doubleValue));
  }
  // The pointer went on from there: the window hears where it is now.
  if (moved && hovered && !(over && page.home == hovered)) {
    hoveredThrough = nil;
    if (hovered.window)
      passThrough(event, hovered);
  }
  if (!over)
    return NO;
  if (down)
    pressedThrough = page.home;
  else
    hoveredThrough = page.home;
  passThrough(event, page.home);
  return YES;
}

// A page's context menu is an AppKit NSMenu. Its tracking loop
// consumes events before sendEvent: until the closing animation ends.
static __weak NSMenu *contextMenu;

@interface MoonshipApplication : NSApplication <CefAppProtocol>
@property(getter=isHandlingSendEvent) BOOL handlingSendEvent;
@end

@implementation MoonshipApplication
- (NSEvent *)nextEventMatchingMask:(NSEventMask)mask
                         untilDate:(NSDate *)date
                            inMode:(NSRunLoopMode)mode
                           dequeue:(BOOL)dequeue {
  NSEvent *event = [super nextEventMatchingMask:mask untilDate:date inMode:mode dequeue:dequeue];
  // Let AppKit consume the dismissal itself. End tracking immediately
  // so the next click reaches its target. Leave submenus to AppKit.
  if (dequeue && [mode isEqual:NSEventTrackingRunLoopMode] && contextMenu) {
    NSWindow *key = NSApp.keyWindow, *parent = homeIn(key) ? key : key.parentWindow;
    BOOL outside = event.type == NSEventTypeLeftMouseDown && event.window &&
                   (homeIn(event.window) || event.window == key);
    BOOL escape = event.type == NSEventTypeKeyDown && event.keyCode == kVK_Escape &&
                  !contextMenu.highlightedItem.submenu &&
                  !(event.modifierFlags & (NSEventModifierFlagCommand | NSEventModifierFlagControl |
                                           NSEventModifierFlagOption | NSEventModifierFlagShift));
    if ((outside || escape) && browserFirstMouse(parent, event.timestamp))
      [contextMenu cancelTrackingWithoutAnimation];
  }
  return event;
}
- (void)sendEvent:(NSEvent *)event {
  // Only explicit --control gestures belong to a private test window.
  // Physical mouse motion may otherwise interrupt a scripted drag.
  if (testing && event.type == NSEventTypeMouseMoved && homeIn(event.window))
    return;
  if (tookThrough(event))
    return;
  BOOL press = event.type == NSEventTypeLeftMouseDown || event.type == NSEventTypeRightMouseDown ||
               event.type == NSEventTypeOtherMouseDown;
  BOOL release = event.type == NSEventTypeLeftMouseUp || event.type == NSEventTypeRightMouseUp ||
                 event.type == NSEventTypeOtherMouseUp;
  BOOL input = started && (press || release || event.type == NSEventTypeKeyDown ||
                           event.type == NSEventTypeKeyUp);
  BOOL browserInput = input && (!homeIn(event.window) || !homeIn(NSApp.keyWindow));
  BOOL old = self.handlingSendEvent;
  self.handlingSendEvent = YES;
  @try {
    if (event.type == NSEventTypeKeyDown || press) {
      for (Page *p in pages) {
        if (event.window && p.nativeWindow == event.window) {
          selected = p;
          if (press)
            tell(p, PagePressed);
          break;
        }
      }
    }
    // These shortcuts would otherwise target the Terminal behind the page,
    // or Chromium's own tabs, which a page does not have.
    if (selected && event.window == selected.nativeWindow && event.type == NSEventTypeKeyDown) {
      NSEventModifierFlags flags =
          event.modifierFlags & (NSEventModifierFlagCommand | NSEventModifierFlagShift |
                                 NSEventModifierFlagControl | NSEventModifierFlagOption);
      NSString *key = browserKey(event);
      // The Terminal's Clear Scrollback and Copy Mode must not swallow web shortcuts.
      if ((flags == NSEventModifierFlagCommand && [key isEqual:@"k"]) ||
          (flags == (NSEventModifierFlagCommand | NSEventModifierFlagShift) && [key isEqual:@"c"])) {
        [event.window sendEvent:event];
        return;
      }
      if (!flags && event.keyCode == 53 && selected.picking) {
        [selected stopPicking];
        return;
      }
      NSMenuItem *item = windowShortcut(event, flags, key) ? menuItemFor(NSApp.mainMenu, key, flags) : nil;
      if (item) {
        [NSApp sendAction:item.action to:item.target from:item];
        return;
      }
      if (flags == NSEventModifierFlagCommand) {
        if ([key isEqual:@"l"]) {
          [selected focusLocation];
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
          tell(selected, PageClose);
          return;
        }
        if ([key isEqual:@"t"]) {
          tell(selected, PageNew);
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
        if ([key isEqual:@"m"]) {
          [selected perform:@"annotate"];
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
        if ([key isEqual:@"+"] || [key isEqual:@"="]) {
          chromeCommand(selected, "IDC_ZOOM_PLUS");
          return;
        }
      }
      if (flags == (NSEventModifierFlagCommand | NSEventModifierFlagOption) && [key isEqual:@"i"]) {
        [selected inspect];
        return;
      }
    }
    NSWindow *owner = press && started ? outsideMenuPress(event) : nil;
    NSWindow *parent = owner.parentWindow;
    [super sendEvent:event];
    // Chromium can keep mouse capture and an overlapping omnibox popup
    // throughout the menu fade, swallowing the next click. Let Chrome
    // consume the dismissal first. Resigning key ends capture immediately.
    // Restore the browser only if it was the destination of this press.
    if (owner && owner.keyWindow && owner.parentWindow == parent && NSApp.active &&
        !parent.attachedSheet && !NSApp.modalWindow) {
      [parent makeKeyWindow];
      if (event.window == owner && parent.keyWindow && owner.parentWindow == parent)
        [owner makeKeyWindow];
    }
    // A cancelled drag, dismissed menu or control that did not select a
    // new pane can leave the parent key while Chromium is still selected.
    NSView *home = homeIn(event.window);
    if (!testing && (press || event.type == NSEventTypeLeftMouseUp || event.type == NSEventTypeRightMouseUp) &&
        home && !NSEvent.pressedMouseButtons && home.window.keyWindow &&
        home.window.firstResponder == home && !home.window.attachedSheet && NSApp.active) {
      for (Page *p in pages)
        if (p.home == home && p.nativeWindow.parentWindow)
          tell(p, PageReconcile);
    }
  } @finally {
    self.handlingSendEvent = old;
    if (browserInput)
      finishBrowserInput();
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
  for (NSValue *browser in ownWindows.allValues)
    closeOwn(browser.pointerValue);
  for (Page *page in pages.copy) {
    [page cancel:@"Moonship is closing"];
    if (page->host)
      page->host->close_browser(page->host, 1);
  }
  checkTermination();
}
@end

static void checkTermination(void) {
  if (!quitting || liveWindows || pages.count || ownWindows.count)
    return;
  dispatch_async(dispatch_get_main_queue(), ^{
    if (!started || liveWindows || pages.count || ownWindows.count)
      return;
    started = NO;
    forgetElementFolder();
    fn_cef_shutdown();
    [NSApp terminate:nil];
  });
}

// Integrate with AppKit's run loop. Coalesce redundant deadlines, keeping
// earlier work. There is no periodic timer on a terminal at rest.
static uint64_t ticket;
static dispatch_time_t deadline;
static BOOL working, runAgain;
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
        runAgain = YES;
        return;
      }
      working = YES;
      uint64_t from = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
      @try {
        fn_cef_do_message_loop_work();
      } @finally {
        working = NO;
        // Chromium stops after ten milliseconds. It does not say that it left
        // some work, and until that is done it asks for no other call: no page
        // would load any further.
        if (runAgain || clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - from >= 10 * NSEC_PER_MSEC) {
          runAgain = NO;
          schedule(NULL, 0);
        }
      }
    });
  });
}
// Chromium's own work here and now until `done`, for what takes it a few
// milliseconds and has to be over before the next step. From inside of that
// work it cannot go on, and it is not waited for.
void workUntil(BOOL (^done)(void)) {
  uint64_t end = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) + 3 * NSEC_PER_SEC;
  while (started && !working && !done() && clock_gettime_nsec_np(CLOCK_UPTIME_RAW) < end) {
    working = YES;
    @try {
      fn_cef_do_message_loop_work();
    } @finally {
      working = NO;
    }
    if (!done())
      usleep(1000);
  }
  runAgain = NO;
  schedule(NULL, 0);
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
    if (p.response || p.capture.busy)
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
// A menu can start closing without scheduling another CEF wakeup. Its
// animation and capture release span several turns of the external pump.
// Share the existing timer, coalesce bursts and let it stop at rest.
static void finishBrowserInput(void) {
  if (!started || quitting || !pages.count)
    return;
  remaining = MAX(remaining, 12);
  if (assisting)
    schedule(NULL, 0);
  else
    pumpStep();
}
void assistCapture(void) {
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
static void closeOwn(cef_browser_t *browser) {
  cef_browser_host_t *host = browser->get_host(browser);
  if (host)
    host->close_browser(host, 1);
  releaseCEF(host);
}
static void ownCreated(cef_life_span_handler_t *self, cef_browser_t *browser) {
  if (!ownWindows)
    ownWindows = [NSMutableDictionary dictionary];
  ownWindows[@(browser->get_identifier(browser))] = [NSValue valueWithPointer:browser];
  if (quitting)
    closeOwn(browser);
}
static void ownClosed(cef_life_span_handler_t *self, cef_browser_t *browser) {
  NSNumber *number = @(browser->get_identifier(browser));
  releaseCEF(ownWindows[number].pointerValue);
  [ownWindows removeObjectForKey:number];
  releaseCEF(browser);
  checkTermination();
}
// Developer Tools of a page are there. A moment later they have said what they
// say as they come, and from then on a person chooses in them.
static void ownLoaded(cef_load_handler_t *self, cef_browser_t *browser, cef_frame_t *frame, int status) {
  cef_string_userfree_t raw = frame->is_main(frame) ? frame->get_url(frame) : NULL;
  if ([text(raw) hasPrefix:@"devtools://"]) {
    cef_browser_host_t *host = browser->get_host(browser);
    int of = host ? host->get_opener_identifier(host) : 0;
    releaseCEF(host);
    for (Page *p in pages)
      if (of && p->browser && p->browser->get_identifier(p->browser) == of)
        p.toolsUntil = MIN(p.toolsUntil, CACurrentMediaTime() + 3);
  }
  if (raw)
    fn_cef_string_userfree_utf16_free(raw);
  releaseCEF(frame);
  releaseCEF(browser);
}
// Developer Tools open, whoever asked for them. They change nothing here but
// what the page was told of light and dark (`watchLook`).
static void beforeTools(cef_life_span_handler_t *self, cef_browser_t *browser, cef_window_info_t *info,
                        cef_client_t **out, cef_browser_settings_t *settings,
                        cef_dictionary_value_t **extra, int *useDefault) {
  Page *page = pageFor(browser);
  releaseCEF(browser);
  if (*out != &ownClient.value) {
    releaseCEF(*out);
    retainCEF(&ownClient.value);
    *out = &ownClient.value;
  }
  page.toolsUntil = CACurrentMediaTime() + 10;
  dispatch_async(dispatch_get_main_queue(), ^{
    [page watchLook];
  });
}
// No page opens another as Moonship quits: nothing would close it.
static int beforePopup(cef_life_span_handler_t *self, cef_browser_t *browser, cef_frame_t *frame,
                       int number, const cef_string_t *url, const cef_string_t *name,
                       cef_window_open_disposition_t where, int gesture,
                       const cef_popup_features_t *features, cef_window_info_t *info, cef_client_t **out,
                       cef_browser_settings_t *settings, cef_dictionary_value_t **extra, int *silent) {
  releaseCEF(browser);
  releaseCEF(frame);
  return quitting;
}
static void beforeClose(cef_life_span_handler_t *self, cef_browser_t *browser) {
  Page *page = pageFor(browser);
  if (!page) {
    ownClosed(NULL, browser);
    return;
  }
  releaseCEF(browser);
  // A private page leaves nothing behind, not even its address. One that
  // goes on in another window has not closed.
  if (!quitting && !page.elsewhere && page.address.length <= 8192 && webURL(page.address) &&
      !keepsNothing(page.profile)) {
    if (!closed)
      closed = [NSMutableArray array];
    if (closed.count >= 10)
      [closed removeObjectAtIndex:0];
    [closed addObject:[@{
      @"number" : @(page.number),
      @"address" : page.address,
      @"profile" : page.profile ?: @"default",
      @"look" : page.look ?: @"",
      @"home" : page.home ?: (id)NSNull.null
    } mutableCopy]];
  }
  [page.capture revoke];
  detach(page);
  [page cancel:@"The page closed"];
  // What the window asked of it is answered, and nothing more is asked.
  page.gone = YES;
  [page answerAll:@"closed"];
  [pages removeObject:page];
  pageGone(page);
  [page forgetPictures];
  if (selected == page)
    selected = nil;
  releaseCEF(page->observer);
  page->observer = NULL;
  releaseCEF(page->host);
  page->host = NULL;
  releaseCEF(page->browser);
  page->browser = NULL;
  releaseCEF(page->window);
  page->window = NULL;
  if (!quitting)
    tell(page, PageClosed);
  checkTermination();
}
static void titleChanged(cef_display_handler_t *self, cef_browser_t *browser,
                         const cef_string_t *title) {
  Page *page = pageFor(browser);
  releaseCEF(browser);
  NSString *value = text(title);
  page.title = [value substringToIndex:MIN(value.length, 100)];
  tell(page, PageTitle);
}
static void addressChanged(cef_display_handler_t *self, cef_browser_t *browser, cef_frame_t *frame,
                           const cef_string_t *url) {
  if (frame->is_main(frame)) {
    Page *page = pageFor(browser);
    page.picked = nil;
    page.address = text(url);
    if (!webDocument(page.address)) {
      [page.console removeAllObjects];
      [page.network removeAllObjects];
      if (page.response)
        [page cancel:@"Page changed to a Chromium or extension screen"];
    }
    // A page without a title goes by its address.
    tell(page, PageTitle);
  }
  releaseCEF(frame);
  releaseCEF(browser);
}

// The picture that a site has for the tabs of its pages: the first of a few it
// names that Chromium can read, twice as large as a tab shows it.
enum { kIcon = 32, kIcons = 4 };
static void askIcon(Page *page) {
  if (!page->host || page.iconAsked >= page.icons.count)
    return;
  cef_string_t url = string(page.icons[page.iconAsked]);
  retainCEF(&icons.value);
  page->host->download_image(page->host, &url, 1, kIcon, 0, &icons.value);
  free(url.str);
}
static void setIcon(Page *page, NSString *icon) {
  if ([page.icon ?: @"" isEqual:icon])
    return;
  page.icon = icon;
  tell(page, PageTitle);
}
static void iconsNamed(cef_display_handler_t *self, cef_browser_t *browser,
                       cef_string_list_t urls) {
  Page *page = pageFor(browser);
  releaseCEF(browser);
  if (!page)
    return;
  NSMutableArray<NSString *> *named = [NSMutableArray array];
  for (size_t i = 0; i < fn_cef_string_list_size(urls) && named.count < kIcons; i++) {
    cef_string_t url = {0};
    if (fn_cef_string_list_value(urls, i, &url) && url.length)
      [named addObject:text(&url)];
    if (url.dtor)
      url.dtor(url.str);
  }
  if ([named isEqual:page.icons])
    return;
  page.icons = named;
  page.iconAsked = 0;
  if (named.count)
    askIcon(page);
  else
    setIcon(page, @"");
}
static void iconCame(cef_download_image_callback_t *self, const cef_string_t *url, int status,
                     cef_image_t *image) {
  NSString *from = text(url), *icon = @"";
  int width = 0, height = 0;
  cef_binary_value_t *pixels =
      image && !image->is_empty(image)
          ? image->get_as_bitmap(image, 2, CEF_COLOR_TYPE_RGBA_8888, CEF_ALPHA_TYPE_PREMULTIPLIED,
                                 &width, &height)
          : NULL;
  NSMutableData *raw = [NSMutableData dataWithLength:pixels ? pixels->get_size(pixels) : 0];
  if (width > 0 && height > 0 && width <= 4 * kIcon && height <= 4 * kIcon &&
      raw.length == (size_t)width * height * 4 &&
      pixels->get_data(pixels, raw.mutableBytes, raw.length, 0) == raw.length)
    icon = [NSString
        stringWithFormat:@"%d %d %@", width, height, [raw base64EncodedStringWithOptions:0]];
  releaseCEF(pixels);
  releaseCEF(image);
  // Every page that waits for this one has it, or asks for its next.
  for (Page *page in pages.copy) {
    if (page.iconAsked >= page.icons.count || ![page.icons[page.iconAsked] isEqual:from])
      continue;
    page.iconAsked = icon.length ? page.icons.count : page.iconAsked + 1;
    if (page.iconAsked < page.icons.count)
      askIcon(page);
    else
      setIcon(page, icon);
  }
}

// A page that loads anew starts with no errors and no sound.
static void loadStarted(cef_load_handler_t *self, cef_browser_t *browser, cef_frame_t *frame,
                        cef_transition_type_t transition) {
  if (frame->is_main(frame))
    [pageFor(browser) loadStarted];
  releaseCEF(frame);
  releaseCEF(browser);
}
static void loadFailed(cef_load_handler_t *self, cef_browser_t *browser, cef_frame_t *frame,
                       cef_errorcode_t code, const cef_string_t *why, const cef_string_t *url) {
  if (frame->is_main(frame) && code != ERR_ABORTED)
    pageFor(browser).unloaded = YES;
  releaseCEF(frame);
  releaseCEF(browser);
}

static NSDictionary<NSNumber *, NSString *> *menuURLs;
static NSSet<NSNumber *> *hiddenCommands;
static BOOL menuDestination(NSString *url) {
  return [url hasPrefix:@"chrome://"] && [menuURLs.allValues containsObject:url];
}
// The pages the window wrote and had us show: no other file opens here, and
// to an agent these are none it may work with.
static NSMutableSet<NSString *> *writtenPages;

static int beforeBrowse(cef_request_handler_t *self, cef_browser_t *browser, cef_frame_t *frame,
                        cef_request_t *request, int gesture, int redirect) {
  Page *page = pageFor(browser);
  BOOL deny = NO;
  if (frame->is_main(frame)) {
    cef_string_userfree_t raw = request->get_url(request);
    NSString *url = text(raw);
    // A page may not turn a web link into a local file or command.
    BOOL internal = [url hasPrefix:@"chrome://"] || [url hasPrefix:@"chrome-extension://"];
    BOOL fromChrome = [page.address hasPrefix:@"chrome://"];
    deny = !(webURL(url) || [url isEqual:@"about:blank"] || [url hasPrefix:@"blob:"] ||
             [writtenPages containsObject:url] ||
             (internal && (gesture || fromChrome || (redirect && [page.address hasPrefix:@"chrome-extension://"]))) ||
             ([url isEqual:page.address] && menuDestination(url)));
    if (raw)
      fn_cef_string_userfree_utf16_free(raw);
  }
  releaseCEF(frame);
  releaseCEF(request);
  releaseCEF(browser);
  return deny;
}
// A link pressed with ⌘, with ⇧ or with the wheel, and what the page's menu
// opens in a new tab or window: a tab right after the page, told what that one
// is told of light and dark. Chrome would open a window of its own for it.
static int openFromTab(cef_request_handler_t *self, cef_browser_t *browser, cef_frame_t *frame,
                       const cef_string_t *target, cef_window_open_disposition_t where, int gesture) {
  Page *source = pageFor(browser);
  NSString *url = text(target);
  releaseCEF(frame);
  releaseCEF(browser);
  if (!source || (where != CEF_WOD_NEW_FOREGROUND_TAB && where != CEF_WOD_NEW_BACKGROUND_TAB &&
                  where != CEF_WOD_NEW_POPUP && where != CEF_WOD_NEW_WINDOW))
    return 0;
  if (!gesture)
    return 1;
  if (!webURL(url) && !menuDestination(url))
    return 0;
  // Unwind the press and Chrome's menu before another page is in front.
  dispatch_async(dispatch_get_main_queue(), ^{
    Page *page = openAfter(source, url);
    if (source.look)
      [page showLook:source.look];
  });
  return 1;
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

// The words of an answer's error, where it has them.
static NSString *failure(NSDictionary *value) {
  return pageLine(value[@"message"], 500) ?: @"Chromium command failed";
}

static void methodResult(cef_dev_tools_message_observer_t *self, cef_browser_t *browser, int serial,
                         int success, const void *bytes, size_t length) {
  Page *page = pageFor(browser);
  releaseCEF(browser);
  guarded(page, ^{
    if (serial > 500000000 && serial == page.capture.ticket) {
      NSString *frame = success && length <= 32 * 1024 * 1024
                            ? pageText(dictionary(bytes, length)[@"data"], NSUIntegerMax)
                            : nil;
      dispatch_async(dispatch_get_main_queue(), ^{
        guarded(page, ^{
          if (serial == page.capture.ticket)
            [page.capture receive:frame];
        }, nil);
      });
      return;
    }
    if (serial > 1100000000 && serial < 1200000000) {
      // Over its limit, an answer is not even parsed.
      if (length > [page limitOf:serial]) {
        [page answered:serial result:nil error:@"too large"];
        return;
      }
      NSDictionary *value = dictionary(bytes, length);
      [page answered:serial
              result:success ? value : nil
               error:success && value ? nil : failure(value)];
      return;
    }
    if (!page.pending || serial != page.serial)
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
    [page received:value error:success ? nil : failure(value)];
  }, nil);
}

static void devToolsEvent(cef_dev_tools_message_observer_t *self, cef_browser_t *browser,
                          const cef_string_t *method, const void *bytes, size_t length) {
  Page *page = pageFor(browser);
  releaseCEF(browser);
  NSString *event = text(method);
  // A frame held at its start is let go whatever the page shows now.
  if (!page || !page->host || length > 256 * 1024 ||
      (!webDocument(page.address) && ![event isEqual:@"Target.attachedToTarget"]))
    return;
  if (![event isEqual:@"Overlay.inspectNodeRequested"] &&
      ![event isEqual:@"Overlay.inspectModeCanceled"] &&
      ![event isEqual:@"Runtime.consoleAPICalled"] && ![event isEqual:@"Runtime.exceptionThrown"] &&
      ![event isEqual:@"Network.responseReceived"] && ![event isEqual:@"Network.loadingFailed"] &&
      ![event isEqual:@"Runtime.bindingCalled"] && ![event isEqual:@"Target.attachedToTarget"] &&
      ![event isEqual:@"Target.detachedFromTarget"] &&
      ![event isEqual:@"Runtime.executionContextDestroyed"] &&
      ![event isEqual:@"Runtime.executionContextsCleared"] && ![event isEqual:@"Log.entryAdded"])
    return;
  guarded(page, ^{
    NSDictionary *info = dictionary(bytes, length);
    if (info)
      [page observe:event info:info];
  }, nil);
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
  if (devTools || !opener || !opener->host) {
    // Chromium has a window of its own for it. That of Developer Tools stays;
    // what a page that went meanwhile had opened closes at once.
    cef_browser_t *made = devTools ? NULL : popup->get_browser(popup);
    if (made) {
      ownCreated(NULL, made);
      if (!quitting)
        closeOwn(made);
    }
    releaseCEF(popup);
    return 0;
  }
  // A tab right after the page it came from: the window decides.
  NSString *origin = [NSString stringWithFormat:@"page %d", opener.number];
  Page *page = attachView(popup, opener.home, opener.opener, origin, opener.profile, YES);
  // It was on its way as Moonship quits: whoever closes the others has been there.
  if (page && quitting)
    page->host->close_browser(page->host, 1);
  // Its page sets out only as this returns, and Chromium keeps back what it is
  // told before that until the page is there. Told after, it knows all of it
  // from its first line on, as any other page does.
  NSString *look = opener.look;
  dispatch_async(dispatch_get_main_queue(), ^{
    if (!page || !page->host)
      return;
    [page startObserving];
    if (look)
      [page showLook:look];
  });
  return page != nil;
}

// The Chrome app menu can create a separate BrowserNativeWidgetWindow.
// It bypasses the popup delegate, tab ownership and CEF shutdown tracking.
// Keep these destinations in managed BrowserViews. Resolve IDs at runtime
// since their numeric values change across Chromium builds.
static void installMenuCommands(void) {
  NSMutableDictionary *urls = [NSMutableDictionary dictionary];
  void (^route)(const char *, NSString *) = ^(const char *name, NSString *url) {
    int command = fn_cef_id_for_command_id_name(name);
    if (command > 0)
      urls[@(command)] = url;
  };
  route("IDC_EXTENSIONS_SUBMENU_VISIT_CHROME_WEB_STORE", @"https://chromewebstore.google.com/");
  route("IDC_FIND_EXTENSIONS", @"https://chromewebstore.google.com/");
  route("IDC_EXTENSIONS_SUBMENU_MANAGE_EXTENSIONS", @"chrome://extensions/");
  route("IDC_MANAGE_EXTENSIONS", @"chrome://extensions/");
  route("IDC_SHOW_DOWNLOADS", @"chrome://downloads/");
  route("IDC_SHOW_HISTORY", @"chrome://history/");
  route("IDC_SHOW_BOOKMARK_MANAGER", @"chrome://bookmarks/");
  route("IDC_OPTIONS", @"chrome://settings/");
  route("IDC_ABOUT", @"chrome://settings/help");
  route("IDC_NEW_TAB", @"about:blank");
  route("IDC_NEW_WINDOW", @"about:blank");
  route("IDC_SHOW_PASSWORD_MANAGER", @"chrome://password-manager/passwords");
  menuURLs = urls.copy;
  hiddenCommands = [NSSet setWithObjects:
      @(fn_cef_id_for_command_id_name("IDC_NEW_INCOGNITO_WINDOW")),
      @(fn_cef_id_for_command_id_name("IDC_NEW_ISOLATED_WINDOW")),
      @(fn_cef_id_for_command_id_name("IDC_MOVE_TAB_TO_NEW_WINDOW")),
      @(fn_cef_id_for_command_id_name("IDC_OPEN_FILE")),
      // A site as an app of its own would be in a window of Chromium's that
      // Moonship has no place for, and nothing here lists them.
      @(fn_cef_id_for_command_id_name("IDC_INSTALL_PWA")),
      @(fn_cef_id_for_command_id_name("IDC_CREATE_SHORTCUT")),
      @(fn_cef_id_for_command_id_name("IDC_OPEN_IN_PWA_WINDOW")), nil];
}
// In the C API a missing predicate returns zero. Keep the normal menu except
// for operations that would leave the managed profile, make an app of a site
// or open a file.
static int allowMenuItem(cef_command_handler_t *self, cef_browser_t *browser, int command) {
  releaseCEF(browser);
  return ![hiddenCommands containsObject:@(command)];
}
static int allowPageIcon(cef_command_handler_t *self, cef_chrome_page_action_icon_type_t icon) {
  return icon != CEF_CPAIT_PWA_INSTALL;
}
// The profile stands in the head over the toolbar, with its name and the
// others to choose from: Chromium's own button for it would be a second one.
static int allowToolbarButton(cef_command_handler_t *self,
                              cef_chrome_toolbar_button_type_t button) {
  return button != CEF_CTBT_AVATAR;
}
static int chromeMenu(cef_command_handler_t *self, cef_browser_t *browser, int command,
                      cef_window_open_disposition_t disposition) {
  NSString *url = menuURLs[@(command)];
  Page *source = url ? pageFor(browser) : nil;
  // A window of Chromium's own opens them in itself.
  BOOL own = ownWindows[@(browser->get_identifier(browser))] != nil;
  releaseCEF(browser);
  if (!url)
    return [hiddenCommands containsObject:@(command)];
  if (!source)
    return !own;
  // Unwind Chrome's menu tracking before switching the key window.
  dispatch_async(dispatch_get_main_queue(), ^{
    openAfter(source, url);
  });
  return 1;
}

// For tests: threads that allocate and free all the while Chromium starts,
// as the App's own do now and then. Without a Chromium they end by themselves.
static atomic_bool allocating;
static void allocateMeanwhile(void) {
  atomic_store(&allocating, true);
  dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 5 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{
    atomic_store(&allocating, false);
  });
  for (unsigned i = 0; i < 6; i++)
    [NSThread detachNewThreadWithBlock:^{
      char *volatile blocks[64] = {0};
      for (unsigned n = i; atomic_load(&allocating); n++) {
        free(blocks[n % 64]);
        blocks[n % 64] = malloc(16 + n * 7 % 1024);
      }
      for (unsigned n = 0; n < 64; n++)
        free(blocks[n]);
    }];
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
  standInForSystemZone();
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
  LOAD(cef_string_userfree_utf16_free);
  LOAD(cef_string_list_size);
  LOAD(cef_string_list_value);
#undef LOAD
  NSString *missing = loadProfileFunctions(library);
  if (missing)
    return missing;

  INIT(application);
  INIT(pump);
  INIT(client);
  INIT(life);
  INIT(ownClient);
  INIT(ownLife);
  INIT(ownLoads);
  INIT(views);
  INIT(windows);
  INIT(observer);
  INIT(display);
  INIT(navigation);
  INIT(commands);
  INIT(loads);
  INIT(downloads);
  INIT(icons);
  installMenuCommands();
  client.value.get_command_handler = getCommands;
  commands.value.on_chrome_command = chromeMenu;
  commands.value.is_chrome_app_menu_item_visible = allowMenuItem;
  commands.value.is_chrome_app_menu_item_enabled = allowMenuItem;
  commands.value.is_chrome_page_action_icon_visible = allowPageIcon;
  commands.value.is_chrome_toolbar_button_visible = allowToolbarButton;
  ownClient.value.get_life_span_handler = getOwnLife;
  ownClient.value.get_load_handler = getOwnLoads;
  ownClient.value.get_command_handler = getCommands;
  ownLife.value.on_after_created = ownCreated;
  ownLife.value.on_before_close = ownClosed;
  ownLoads.value.on_load_end = ownLoaded;
  application.value.get_browser_process_handler = getPump;
  pump.value.on_schedule_message_pump_work = schedule;
  pump.value.get_default_client = getOwnClient;
  client.value.get_life_span_handler = getLife;
  client.value.get_display_handler = getDisplay;
  client.value.get_request_handler = getNavigation;
  client.value.get_load_handler = getLoads;
  client.value.get_download_handler = getDownloads;
  loads.value.on_load_start = loadStarted;
  loads.value.on_load_error = loadFailed;
  downloads.value.on_before_download = askWhereToSave;
  life.value.on_before_popup = beforePopup;
  life.value.on_before_close = beforeClose;
  life.value.on_before_dev_tools_popup = beforeTools;
  display.value.on_title_change = titleChanged;
  display.value.on_address_change = addressChanged;
  display.value.on_favicon_urlchange = iconsNamed;
  icons.value.on_download_image_finished = iconCame;
  navigation.value.on_before_browse = beforeBrowse;
  navigation.value.on_open_urlfrom_tab = openFromTab;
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
  // Both test modes use a private profile and Chromium's test keychain.
  cef_main_args_t argv = {isolatedProfile ? 6 : 4, args};
  NSString *error = nil;
  NSString *root = chromiumRoot(&error);
  if (!root)
    return error;
  forgetFolders();
  forgetDeadElementFolders();
  cef_settings_t options = {.size = sizeof(options),
                            .external_message_pump = 1,
                            .log_severity = LOGSEVERITY_WARNING,
                            .background_color = 0xffffffff};
  options.root_cache_path = string(root);
  // Each profile has a context of its own, the Default one too, in its
  // own folder: the global one has no pages, so that clearing Default's
  // data can give it a fresh folder as any other's.
  options.cache_path = string([root stringByAppendingPathComponent:@"Global"]);
  options.persist_session_cookies = 1;
  options.keychain_service_name = string(@"Moonship Chromium Safe Storage");
  options.keychain_account_name = string(@"Moonship Chromium");
  options.browser_subprocess_path = string([frameworks
      stringByAppendingPathComponent:@"Moonship Helper.app/Contents/MacOS/Moonship Helper"]);
  retainCEF(&application.value);
  // Chromium has nobody hear these any more, and with one of them the App is
  // opened again that the system ends as it opens.
  static const int falls[] = {SIGILL, SIGTRAP, SIGABRT, SIGFPE, SIGBUS, SIGSEGV};
  struct sigaction heard[sizeof falls / sizeof *falls];
  for (size_t i = 0; i < sizeof falls / sizeof *falls; i++)
    sigaction(falls[i], NULL, &heard[i]);
  started = fn_cef_initialize(&argv, &options, &application.value, NULL);
  for (size_t i = 0; i < sizeof falls / sizeof *falls; i++)
    sigaction(falls[i], &heard[i], NULL);
  atomic_store(&allocating, false);
  free(options.root_cache_path.str);
  free(options.cache_path.str);
  free(options.browser_subprocess_path.str);
  free(options.keychain_service_name.str);
  free(options.keychain_account_name.str);
  return started ? nil : @"Chromium initialization failed";
}

static void tell(Page *page, PageNews news) {
  if (!quitting && page.home && page.number)
    notifyPane((__bridge void *)page.home, page.number, news);
}
void notifyWindow(Page *page, PageNews news) {
  NSView *home = page ? page.home : homes.firstObject;
  if (!quitting && home)
    notifyPane((__bridge void *)home, page.number, news);
}
NSArray<Page *> *openPages(void) { return pages ?: @[]; }
BOOL browserIsolated(void) { return isolatedProfile; }
static Page *numbered(NSString *number) {
  for (Page *p in pages)
    if (p.number == number.intValue)
      return p;
  return nil;
}
static void focusTerminal(NSView *home) {
  if (testing)
    return;
  [home.window makeKeyWindow];
  [home.window makeFirstResponder:home];
}
static void detach(Page *page) {
  [page.capture hide];
  if (page.nativeWindow.parentWindow) {
    [page.nativeWindow.parentWindow removeChildWindow:page.nativeWindow];
    if (page->window)
      page->window->hide(page->window);
    finishBrowserInput();
  }
}
// Native child windows normally cover the Metal drag preview. Keep each
// view attached during a drag so its state and mouse tracking survive.
// A menu of the window's has every press while it is open, also one over a
// page: that puts it away.
static void updateDrag(Page *page) {
  BOOL dragged = dragging && dragging == page.home;
  BOOL menu = page.home && [menuOpen containsObject:page.home];
  page.nativeWindow.ignoresMouseEvents = testing || dragged || menu;
  page.nativeWindow.alphaValue = testing ? 0 : dragged ? 0.15 : 1;
}
static void present(Page *page) {
  NSView *home = page.home;
  if (!page.placed || !home.window || !page->host) {
    detach(page);
    return;
  }
  NSRect frame = page.frame;
  // The layout's origin is top left. The Terminal can be either flipped
  // or unflipped. Child windows always take screen coordinates.
  BOOL flipped = home.isFlipped;
  CGFloat height = NSHeight(home.bounds);
  NSRect chrome = NSMakeRect(NSMinX(frame), flipped ? NSMinY(frame) : height - NSMaxY(frame),
                             NSWidth(frame), NSHeight(frame));
  if (NSWidth(frame) < 120 || NSHeight(chrome) < 60) {
    detach(page);
    return;
  }
  NSWindow *child = page.nativeWindow;
  // A titled window has round corners of its own, which would cut the
  // top of Chromium's toolbar under the straight line of the tabs.
  if (child.styleMask & NSWindowStyleMaskTitled)
    child.styleMask = NSWindowStyleMaskBorderless;
  // A transparent test window lets presses fall through where it is not
  // opaque: it keeps its square corners.
  if (!testing)
    roundCorners(page);
  NSRect screen = [home.window convertRectToScreen:[home convertRect:chrome toView:nil]];
  if (!NSEqualRects(child.frame, screen))
    [child setFrame:screen display:YES];
  if (!child.parentWindow) {
    updateDrag(page);
    child.hasShadow = NO;
    [home.window addChildWindow:child ordered:NSWindowAbove];
    [child orderFront:nil];
    page.shown = ++shows;
    assistPump();
  }
  if (page.focusWhenShown && !testing) {
    [child makeKeyWindow];
    page->host->set_focus(page->host, 1);
    if (!page.address.length || [page.address isEqual:@"about:blank"])
      [page focusLocation];
  }
  page.focusWhenShown = NO;
  [page.capture reattach];
  if (page.markWhenShown) {
    dispatch_async(dispatch_get_main_queue(), ^{
      if (page.markWhenShown && page.nativeWindow.parentWindow) {
        page.markWhenShown = NO;
        [page perform:@"annotate"];
      }
    });
  }
}
static void fitBrowser(void) {
  for (Page *page in pages.copy)
    present(page);
}
// For tests: the colour scheme Chromium was asked for.
static NSString *schemeOf(Page *page) {
  cef_request_context_t *context = page && page->host ? page->host->get_request_context(page->host) : NULL;
  if (!context)
    return @"";
  cef_color_variant_t mode = context->get_chrome_color_scheme_mode(context);
  releaseCEF(context);
  return mode == CEF_COLOR_VARIANT_DARK ? @"dark" : mode == CEF_COLOR_VARIANT_LIGHT ? @"light" : @"system";
}
// Chromium light or dark as the theme is, whatever the system's look.
// Chromium takes the new scheme at once but does not always draw a window
// open in it again (seen with CEF 156): each is told its theme changed.
static void applyTheme(Page *page) {
  if (!cardColor || !page->host)
    return;
  cef_request_context_t *context = page->host->get_request_context(page->host);
  if (!context)
    return;
  cef_color_variant_t mode = cardDark ? CEF_COLOR_VARIANT_DARK : CEF_COLOR_VARIANT_LIGHT;
  BOOL changed = context->get_chrome_color_scheme_mode(context) != mode;
  if (changed)
    context->set_chrome_color_scheme(context, mode, 0);
  releaseCEF(context);
  if (changed)
    dispatch_async(dispatch_get_main_queue(), ^{
      for (Page *open in pages)
        if (open->window)
          open->window->theme_changed(open->window);
    });
}
// Each page a window shows: "number,x,y,width,height,corners" in points,
// with the card's bottom corners it reaches: 1 the left, 2 the right. Its
// others go; those of another window stay as they are.
static void applyLayout(NSView *home, NSString *arg) {
  for (Page *page in pages)
    if (page.home == home)
      page.placed = NO;
  for (NSString *part in [arg componentsSeparatedByString:@" "]) {
    unsigned number, round = 0;
    int x, y, w, h;
    if (sscanf(part.UTF8String, "%u,%d,%d,%d,%d,%u", &number, &x, &y, &w, &h, &round) < 5)
      continue;
    for (Page *page in pages)
      if (page.number == (int)number && page.home == home) {
        page.placed = YES;
        page.frame = NSMakeRect(x, y, w, h);
        page.corners = round;
      }
  }
  fitBrowser();
}
// What a window drew over its pages, "over MENU x,y,width,height,round …" in
// points from its top left, and whether a menu of its is open. All of it at
// once: what it does not name is over none any more.
static void applyOver(NSView *home, NSArray<NSString *> *tokens) {
  if (!drawnOver) {
    drawnOver = [NSMapTable weakToStrongObjectsMapTable];
    menuOpen = [NSHashTable weakObjectsHashTable];
  }
  NSMutableArray *overs = [NSMutableArray array];
  for (NSUInteger i = 2; i < tokens.count; i++) {
    double x, y, w, h, round = 0;
    if (sscanf(tokens[i].UTF8String, "%lf,%lf,%lf,%lf,%lf", &x, &y, &w, &h, &round) >= 4 && w > 0 && h > 0)
      [overs addObject:@[ @(x), @(y), @(w), @(h), @(round) ]];
  }
  if (overs.count)
    [drawnOver setObject:overs forKey:home];
  else
    [drawnOver removeObjectForKey:home];
  if (tokens.count > 1 && tokens[1].intValue)
    [menuOpen addObject:home];
  else
    [menuOpen removeObject:home];
  for (Page *page in pages)
    if (page.home == home && page.nativeWindow.parentWindow) {
      updateDrag(page);
      if (!testing)
        roundCorners(page);
    }
}
// A page goes to another window as it is, which shows it with its next
// layout. Chromium's own window only hangs on another one. Until then it is
// out of sight, but not hidden for a second, so that what plays in it plays on.
static void take(Page *page, NSView *home) {
  if (page.home == home)
    return;
  [page.capture hide];
  NSWindow *child = page.nativeWindow;
  if (child.parentWindow) {
    [child.parentWindow removeChildWindow:child];
    child.alphaValue = 0;
    child.ignoresMouseEvents = YES;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC), dispatch_get_main_queue(), ^{
      if (page->window && !page.nativeWindow.parentWindow)
        page->window->hide(page->window);
    });
  }
  page.home = home;
  page.placed = NO;
}
// Rounds the page where it meets the card's corners, as the card is, and cuts
// out of it what its window drew over it.
static void roundCorners(Page *page) {
  NSView *view = page.nativeWindow.contentView;
  unsigned round = page.corners;
  NSArray<NSArray<NSNumber *> *> *cuts = cutsOf(page);
  view.wantsLayer = YES;
  // A flipped layer has its least y at the top.
  BOOL flipped = view.layer.geometryFlipped || view.isFlipped;
  CACornerMask left = flipped ? kCALayerMinXMaxYCorner : kCALayerMinXMinYCorner;
  CACornerMask right = flipped ? kCALayerMaxXMaxYCorner : kCALayerMaxXMinYCorner;
  CACornerMask mask = ((round & 1) ? left : 0) | ((round & 2) ? right : 0);
  BOOL clear = round || cuts.count;
  page.nativeWindow.opaque = !clear;
  page.nativeWindow.backgroundColor = clear ? NSColor.clearColor : NSColor.windowBackgroundColor;
  // At once: a menu is over the page as it opens, and does not come up in it.
  [CATransaction begin];
  [CATransaction setDisableActions:YES];
  view.layer.cornerRadius = round ? 12 : 0;
  view.layer.maskedCorners = mask;
  view.layer.masksToBounds = round != 0;
  if (cuts.count) {
    CGRect whole = CGRectMake(0, 0, NSWidth(page.frame), NSHeight(page.frame));
    CGPathRef left = CGPathCreateWithRect(whole, NULL);
    for (NSArray<NSNumber *> *cut in cuts) {
      CGFloat w = cut[2].doubleValue, h = cut[3].doubleValue, y = cut[1].doubleValue;
      CGFloat r = MAX(0, MIN(cut[4].doubleValue, MIN(w, h) / 2));
      CGRect at = CGRectMake(cut[0].doubleValue, flipped ? y : NSHeight(page.frame) - y - h, w, h);
      CGPathRef hole = CGPathCreateWithRoundedRect(at, r, r, NULL);
      CGPathRef less = CGPathCreateCopyBySubtractingPath(left, hole, false);
      CGPathRelease(hole);
      CGPathRelease(left);
      left = less;
    }
    CAShapeLayer *shape = [view.layer.mask isKindOfClass:CAShapeLayer.class] ? (CAShapeLayer *)view.layer.mask : [CAShapeLayer layer];
    shape.frame = whole;
    shape.path = left;
    CGPathRelease(left);
    if (view.layer.mask != shape)
      view.layer.mask = shape;
  } else if (view.layer.mask) {
    view.layer.mask = nil;
  }
  [CATransaction commit];
}
void updateBrowserActivity(Page *page) {
  page.reportedRecording = page.capture.recording;
  tell(page, PageActivity);
}
void refreshTabs(Page *page) {
  if (page.reportedRecording != page.capture.recording)
    updateBrowserActivity(page);
}

static void observePage(Page *page) {
  if (page->host && !page->observer) {
    retainCEF(&observer.value);
    page->observer = page->host->add_dev_tools_message_observer(page->host, &observer.value);
  }
}
@implementation Page
- (BOOL)focusLocation {
  // Chrome reports IDC_FOCUS_LOCATION as enabled in a BrowserView, but
  // the address field lives in a separate toolbar and can keep its old focus.
  id field = locationField(self.nativeWindow.contentView, NO, 12);
  if ([field respondsToSelector:@selector(setAccessibilityFocused:)] &&
      [field respondsToSelector:@selector(accessibilityNumberOfCharacters)] &&
      [field respondsToSelector:@selector(setAccessibilitySelectedTextRange:)]) {
    [field setAccessibilityFocused:YES];
    NSInteger length = [field accessibilityNumberOfCharacters];
    if (length >= 0) {
      [field setAccessibilitySelectedTextRange:NSMakeRange(0, length)];
      return YES;
    }
  }
  chromeCommand(self, "IDC_FOCUS_LOCATION");
  return NO;
}
- (void)ensureObserver {
  observePage(self);
}
// Takes the keys, now if it is shown or once it is.
- (void)focus {
  if (!host)
    return;
  selected = self;
  self.focusWhenShown = YES;
  present(self);
}
- (void)reveal {
  tell(self, PageShow);
}
- (void)requestClose {
  if (host) {
    host->close_browser(host, 0);
    assistPump();
  }
}
- (void)perform:(NSString *)op {
  if (!host)
    return;
  selected = self;
  if ([@[ @"annotate", @"record", @"review", @"pick", @"pick-many", @"tools", @"find" ] containsObject:op] && !testing &&
      !self.nativeWindow.keyWindow && self.nativeWindow.parentWindow &&
      !self.home.window.attachedSheet)
    [self.nativeWindow makeKeyWindow];
  if ([op isEqual:@"annotate"] && !self.nativeWindow.parentWindow) {
    self.markWhenShown = YES;
    tell(self, PageShow);
  } else if ([@[ @"annotate", @"record", @"review", @"discard", @"unshare" ] containsObject:op])
    [[Capture forPage:self] perform:op];
  else if ([op isEqual:@"back"])
    browser->go_back(browser);
  else if ([op isEqual:@"forward"])
    browser->go_forward(browser);
  else if ([op isEqual:@"reload"])
    browser->reload(browser);
  else if ([op isEqual:@"reload-fresh"])
    browser->reload_ignore_cache(browser);
  else if ([op isEqual:@"mute"] || [op isEqual:@"unmute"]) {
    host->set_audio_muted(host, [op isEqual:@"mute"]);
    tellState(self);
  } else if ([op isEqual:@"find"])
    chromeCommand(self, "IDC_FIND");
  else if ([op isEqual:@"pick-many"])
    [self pickElements];
  else if ([op isEqual:@"elements-clear"])
    [self discardElements];
  else if ([op isEqual:@"elements-sent"])
    [self clearElements];
  else if ([op isEqual:@"close"])
    [self requestClose];
  else if ([op isEqual:@"tools"])
    [self inspect];
  else if ([op isEqual:@"phone"] || [op isEqual:@"tablet"] || [op isEqual:@"fit"]) {
    self.size = op;
    if ([op isEqual:@"phone"])
      [self previewWidth:390 height:844];
    else if ([op isEqual:@"tablet"])
      [self previewWidth:768 height:1024];
    else
      [self previewWidth:0 height:0];
  } else if ([op isEqual:@"light"] || [op isEqual:@"dark"])
    [self showLook:op];
  else if ([op isEqual:@"follow"])
    [self showLook:nil];
  else if ([op isEqual:@"switch-look"])
    [self switchLook];
  else if ([op isEqual:@"pick"])
    [self pickElement];
  else if ([op isEqual:@"copy"] && webURL(self.address)) {
    [NSPasteboard.generalPasteboard clearContents];
    [NSPasteboard.generalPasteboard setString:self.address forType:NSPasteboardTypeString];
  } else if ([op isEqual:@"external"] && webURL(self.address)) {
    [NSWorkspace.sharedWorkspace openURL:[NSURL URLWithString:self.address]];
  }
}
- (void)inspect {
  if (!host || testing)
    return;
  cef_window_info_t wi = {.size = sizeof(wi)};
  cef_browser_settings_t bs = {.size = sizeof(bs)};
  host->show_dev_tools(host, &wi, NULL, &bs, NULL);
}
@end

// Consumes the reference to the BrowserView. Each Chrome-style view has
// its own CEF window. Only the pages the window shows are attached to it.
static Page *attachView(cef_browser_view_t *view, NSView *home, unsigned opener, NSString *origin,
                        NSString *profile, BOOL popup) {
  retainCEF(&windows.value);
  cef_window_t *window = fn_cef_window_create_top_level(&windows.value);
  if (!window) {
    releaseCEF(view);
    return nil;
  }
  liveWindows++;
  cef_panel_t *panel = &window->base;
  cef_size_t size = {1024, 720};
  panel->base.set_size(&panel->base, &size);
  cef_box_layout_settings_t box = {.size = sizeof(box),
                                   .cross_axis_alignment = CEF_AXIS_ALIGNMENT_STRETCH};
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
  page.home = home;
  page.opener = opener;
  page.origin = origin ?: @"";
  page.profile = profile ?: @"default";
  page.size = @"fit";
  // A page opened behind is nobody's current until it is shown.
  page.shown = [page.origin hasPrefix:@"agent-background"] ? 0 : ++shows;
  page.console = [NSMutableArray array];
  page.network = [NSMutableArray array];
  [pages addObject:page];
  applyTheme(page);
  assistPump();
  [page ensureObserver];
  if (!popup)
    [page startObserving];
  releaseCEF(toolbar);
  releaseCEF(view);
  tell(page, PageOpened);
  return page;
}

static Page *newPage(NSView *home, unsigned opener, NSString *url, NSString *origin,
                     NSString *profile, NSString **error) {
  if (quitting) {
    *error = @"Moonship is closing";
    return nil;
  }
  if (!webURL(url) && ![url isEqual:@"about:blank"] && !menuDestination(url) &&
      ![writtenPages containsObject:url]) {
    *error = @"Expected an HTTP or HTTPS URL";
    return nil;
  }
  *error = startChromium();
  if (*error)
    return nil;
  // The reference contextFor gives goes to Chromium with the call.
  cef_request_context_t *context = contextFor(profile);
  if (!context) {
    *error = @"The page's browser profile could not be opened";
    return nil;
  }
  cef_browser_settings_t settings = {.size = sizeof(settings)};
  cef_string_t address = string(url);
  retainCEF(&client.value);
  retainCEF(&views.value);
  cef_browser_view_t *view =
      fn_cef_browser_view_create(&client.value, &address, &settings, NULL, context, &views.value);
  free(address.str);
  Page *page = view ? attachView(view, home, opener, origin, profile, NO) : nil;
  if (page && !page.address.length)
    page.address = url;
  if (!page)
    *error = @"Cannot create a Chrome-style browser page";
  return page;
}

NSWindow *browserSheetParent(Page *page) {
  return page.home.window;
}
void browserNotice(Page *page, NSString *message) {
  if (!testing) {
    NSAlert *alert = [NSAlert new];
    alert.messageText = message;
    [alert beginSheetModalForWindow:browserSheetParent(page) completionHandler:nil];
  }
}
void guarded(Page *page, void (^work)(void), void (^instead)(void)) {
  @try {
    work();
  } @catch (NSException *exception) {
    if (instead)
      instead();
    // Told once a minute at most: a page may send the same again and again.
    static CFAbsoluteTime told;
    CFAbsoluteTime now = CFAbsoluteTimeGetCurrent();
    if (now - told < 60)
      return;
    told = now;
    dispatch_async(dispatch_get_main_queue(), ^{
      browserNotice(page, @"Moonship left out something a page sent that it could not read.");
    });
  }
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
BOOL webDocument(NSString *url) {
  return [url hasPrefix:@"https://"] || [url hasPrefix:@"http://"] ||
         [url hasPrefix:@"blob:https://"] || [url hasPrefix:@"blob:http://"] ||
         [url isEqual:@"about:blank"];
}
static NSData *line(NSString *s) {
  return [[s stringByAppendingString:@"\n"] dataUsingEncoding:NSUTF8StringEncoding];
}
// Identity comes from the authenticated Terminal, which is a number on a
// computer: the empty name is this one. Names are display data supplied by
// the Sidebar, never a field supplied in a browser request.
static NSMutableDictionary<NSString *, NSDictionary<NSNumber *, NSString *> *> *agentNames;
static void setAgentNames(NSString *computer, NSArray<NSString *> *pairs) {
  NSMutableDictionary *names = [NSMutableDictionary dictionary];
  for (NSString *pair in pairs) {
    NSArray *fields = [pair componentsSeparatedByString:@"="];
    if (fields.count == 2 && [fields[0] intValue] > 0)
      names[@([fields[0] intValue])] = fields[1];
  }
  if (!agentNames)
    agentNames = [NSMutableDictionary dictionary];
  agentNames[computer] = names.count ? names.copy : nil;
}

@interface BrowserAccess : NSObject
@property(nonatomic) unsigned terminal, pending;
@property(nonatomic, weak) Page *page;
@property(nonatomic) NSTimeInterval last;
@property(nonatomic, copy) NSString *operation;
@property(nonatomic) BOOL expiring;
@end

// Keep fast commands in sight for two seconds without telling the window
// of each poll. A long-running wait stays until its reply or cancellation.
static NSMutableArray<BrowserAccess *> *accesses;
@implementation BrowserAccess
- (void)expire {
  self.expiring = NO;
  if (self.pending)
    return;
  NSTimeInterval left = self.last + 2 - NSProcessInfo.processInfo.systemUptime;
  if (left <= 0) {
    [accesses removeObject:self];
    updateBrowserActivity(self.page);
    return;
  }
  self.expiring = YES;
  dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(left * NSEC_PER_SEC)),
                 dispatch_get_main_queue(), ^{ [self expire]; });
}
- (void)finish {
  self.pending--;
  self.last = NSProcessInfo.processInfo.systemUptime;
  if (!self.expiring && !self.pending)
    [self expire];
}
@end

static BrowserAccess *beginAccess(unsigned terminalID, Page *page, NSString *op) {
  page.lastAgent = terminalID;
  BrowserAccess *a = nil;
  for (BrowserAccess *entry in accesses)
    if (entry.page == page && entry.terminal == terminalID) {
      a = entry;
      break;
    }
  BOOL fresh = !a;
  if (!a) {
    a = [BrowserAccess new];
    a.page = page;
    a.terminal = terminalID;
    if (!accesses)
      accesses = [NSMutableArray array];
    [accesses addObject:a];
  }
  a.pending++;
  a.operation = op;
  if (fresh)
    updateBrowserActivity(page);
  return a;
}
// The Terminal that works with a page: one of the page's own computer.
static NSString *actor(Page *page) {
  NSString *name = agentNames[computerOf(page.profile)][@(page.operatorID)] ?: @"Terminal";
  return [NSString stringWithFormat:@"%@ #%u", name, page.operatorID];
}
// An agent has the pages of its own computer's browser and no others: the
// number of any other is no page to it.
static BOOL reaches(NSString *computer, Page *page) {
  return page->host && [computerOf(page.profile) isEqual:computer];
}

// The Terminals working with a page now, the one recording it first.
static NSArray<NSNumber *> *agentActivity(Page *page) {
  NSMutableArray *ids = [NSMutableArray array];
  if (page.capture.recording && page.capture.recorder)
    [ids addObject:@(page.capture.recorder)];
  for (BrowserAccess *a in accesses.reverseObjectEnumerator)
    if (a.page == page && ![ids containsObject:@(a.terminal)])
      [ids addObject:@(a.terminal)];
  return ids;
}

// The page a Terminal means by "current": the one it opened that was shown
// last, or the only page shown, which it may only read.
static Page *currentPage(NSString *computer, unsigned caller) {
  Page *own = nil, *only = nil;
  NSUInteger visible = 0;
  for (Page *p in pages) {
    if (!reaches(computer, p))
      continue;
    if (p.opener == caller && p.shown && (!own || p.shown > own.shown))
      own = p;
    if (p.nativeWindow.parentWindow) {
      visible++;
      only = p;
    }
  }
  return own ?: visible == 1 ? only : nil;
}

static void agentRequest(NSString *computer, unsigned caller, NSArray<NSString *> *args, Response reply) {
  NSString *cmd = args.firstObject;
  if (quitting) {
    reply(nil, @"Moonship is closing");
    return;
  }
  if ([cmd isEqual:@"list"] && args.count == 1) {
    NSMutableArray *rows = [NSMutableArray array];
    Page *active = currentPage(computer, caller);
    for (Page *p in pages) {
      if (!reaches(computer, p))
        continue;
      BOOL shown = p.nativeWindow.parentWindow != nil;
      NSString *profile = @"Default";
      for (NSDictionary *row in profileRows())
        if ([row[@"id"] isEqual:p.profile])
          profile = row[@"name"];
      [rows addObject:@{
        @"page" : @(p.number), @"terminal" : @(p.opener), @"title" : p.title ?: @"",
        @"url" : p.address ?: @"", @"feedback" : @(p.capture.feedback != nil),
        @"recording" : @(p.capture.recording), @"selected" : @(shown),
        @"current" : @(p == active), @"visible" : @(shown), @"profile" : profile,
        // By its id, for the window, which says it by the name that whoever
        // asks knows, and whether it is open to that one.
        @"in" : p.profile
      }];
    }
    reply(jsonData(rows), nil);
    return;
  }
  // The profiles are the person's: another computer's browser is one alone.
  if ([cmd isEqual:@"profiles"] && args.count == 1) {
    reply(jsonData(computer.length ? @[] : profileRows()), nil);
    return;
  }
  // open [--background] [--profile NAME] URL, the options in any order.
  BOOL background = NO, opening = [cmd isEqual:@"open"] && args.count >= 2;
  NSString *asked = nil;
  for (NSUInteger i = 1; opening && i + 1 < args.count; i++) {
    if ([args[i] isEqual:@"--background"] && !background)
      background = YES;
    else if ([args[i] isEqual:@"--profile"] && !asked && i + 2 < args.count)
      asked = args[++i];
    else
      opening = NO;
  }
  if (opening) {
    if (!webURL(args.lastObject)) {
      reply(nil, @"Expected an HTTP or HTTPS URL");
      return;
    }
    // In the browser of the agent's project, behind: never the keys.
    // In the profile the window says, which knows what is open to the agent;
    // for one of another computer in that one's browser.
    NSString *error = nil;
    NSString *profile = computer.length ? profileOffered(asked ?: [@"@" stringByAppendingString:computer]) : profileFor(caller, asked, &error);
    if (profile && ![computerOf(profile) isEqual:computer])
      profile = nil;
    if (!profile && !error)
      error = [NSString stringWithFormat:@"No browser profile is called %@. See moonship browser profiles.", asked];
    if (!profile) {
      reply(nil, error);
      return;
    }
    NSString *origin = [NSString stringWithFormat:background ? @"agent-background %u" : @"agent %u", caller];
    // The main window hears of it, and decides where it goes.
    Page *p = newPage(homes.firstObject, caller, args.lastObject, origin, profile, &error);
    if (!p) {
      reply(nil, error);
      return;
    }
    [beginAccess(caller, p, cmd) finish];
    reply(line([@(p.number) stringValue]), nil);
    return;
  }
  if (args.count < 2) {
    reply(nil, @"See moonship browser help for the command and page id");
    return;
  }
  BOOL useCurrent = [args[1] isEqual:@"current"];
  Page *active = useCurrent ? currentPage(computer, caller) : nil;
  for (Page *p in pages) {
    if (!reaches(computer, p) || (useCurrent ? active != p : ![args[1] isEqual:@(p.number).stringValue]))
      continue;
    if (useCurrent && caller != p.opener &&
        ![@[ @"feedback", @"attachment", @"snapshot", @"text", @"wait", @"wait-text", @"picked",
             @"elements", @"console", @"network", @"screenshot", @"fullpage" ] containsObject:cmd]) {
      reply(nil, @"Use the numeric page id from browser list to act on a page another terminal opened.");
      return;
    }
    NSCharacterSet *bad = [NSCharacterSet characterSetWithCharactersInString:@"abcdefghijklmnopqrstuvwxyz-"].invertedSet;
    NSString *op = cmd.length && cmd.length <= 24 && [cmd rangeOfCharacterFromSet:bad].location == NSNotFound
        ? cmd : @"request";
    BOOL capture = [@[ @"feedback", @"attachment", @"record" ] containsObject:cmd];
    if (!capture && p.response) {
      reply(nil, [NSString stringWithFormat:@"Page is busy with %@. Retry after it finishes.",
                                            actor(p)]);
      return;
    }
    BrowserAccess *access = beginAccess(caller, p, op);
    Response done = ^(NSData *data, NSString *error) {
      [access finish];
      reply(data, error);
    };
    // All terminals can manage all pages. Chrome's internal administration
    // UI and extension pages are not web documents for script or input.
    if (!webDocument(p.address) &&
        !([@[ @"show", @"close", @"back", @"forward", @"stop", @"reload", @"navigate" ]
            containsObject:cmd] || ([cmd isEqual:@"wait"] && args.count == 2)))
      done(nil, @"This command requires a web page. Chromium and extension screens are managed by the user.");
    else if (capture)
      [[Capture forPage:p] agent:args terminal:caller reply:done];
    else {
      p.operatorID = caller;
      [p run:args reply:done];
    }
    assistPump();
    return;
  }
  reply(nil, useCurrent ? @"No unique current page. Use browser list and specify a page id."
                        : @"No such page. Use browser list for open pages.");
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
      // The head and the body in one, through one loop: a write cut short
      // or interrupted goes on, and never leaves the reader a head missing.
      NSMutableData *whole = [NSMutableData dataWithBytes:&code length:1];
      [whole appendBytes:&length length:sizeof(length)];
      if (body)
        [whole appendData:body];
      const uint8_t *bytes = whole.bytes;
      size_t left = whole.length;
      while (left) {
        ssize_t n = write(fd, bytes, left);
        if (n < 0 && errno == EINTR)
          continue;
        if (n <= 0)
          break;
        bytes += n;
        left -= n;
      }
      close(fd);
    }
  });
}

// An agent's command, from Terminal `owner` of `computer`: empty for this
// one. The bytes belong to Rust for the duration of the call only.
void moonship_browser_submit_v2(const char *computer, unsigned owner, const void *input, size_t length, int fd) {
  @autoreleasepool {
    NSString *from = [NSString stringWithUTF8String:computer] ?: @"";
    NSString *request = [[NSString alloc] initWithBytes:input
                                                 length:length
                                               encoding:NSUTF8StringEncoding];
    NSArray *args = [request componentsSeparatedByString:@"\0"];
    dispatch_async(dispatch_get_main_queue(), ^{
      agentRequest(from, owner, args, ^(NSData *data, NSString *error) {
        answer(fd, data, error);
      });
    });
  }
}

static NSString *actionResult;
static NSString *profileNext;
const char *moonship_browser_action_v2(void *raw, const char *action,
                                       void (*callback)(void *, unsigned, unsigned)) {
  if (!strcmp(action, "install")) {
    MoonshipApplication *app = [MoonshipApplication sharedApplication];
    return [app isKindOfClass:MoonshipApplication.class] ? "installed" : NULL;
  }
  NSView *home = (__bridge NSView *)raw;
  if (!strncmp(action, "first-mouse ", 12))
    return browserFirstMouse(home.window, strtod(action + 12, NULL)) ? "yes" : "no";
  // A window closes, and leaves the pages it had to the main one.
  if (!strcmp(action, "unbind")) {
    [homes removeObject:home];
    if (dragging == home)
      dragging = nil;
    [drawnOver removeObjectForKey:home];
    [menuOpen removeObject:home];
    for (Page *page in pages.copy)
      if (page.home == home)
        take(page, homes.firstObject);
    for (NSMutableDictionary *entry in closed)
      if (entry[@"home"] == home)
        entry[@"home"] = homes.firstObject ?: (id)NSNull.null;
    return "ok";
  }
  // Each window that shows pages, once.
  if (!strncmp(action, "bind", 4)) {
    if ([homes containsObject:home])
      return "bound";
    BOOL first = !homes;
    if (first) {
      homes = [NSMutableArray array];
      notifyPane = callback;
      testing = !strcmp(action, "bind-test");
      isolatedProfile = testing || !strcmp(action, "bind-window-test");
    }
    [homes addObject:home];
    // Native hit tests briefly order the transparent parent on screen.
    // Desktop clicks must pass through to the user's own windows.
    if (testing)
      home.window.ignoresMouseEvents = YES;
    if (!first)
      return "bound";
    pages = [NSMutableArray array];
    nextNumber = (int)arc4random_uniform(900000) + 100000;
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    // AppKit can ask for first mouse just after processing activation.
    [center addObserverForName:NSApplicationDidBecomeActiveNotification object:NSApp queue:nil
                    usingBlock:^(NSNotification *note) {
                      activated = NSProcessInfo.processInfo.systemUptime;
                      finishBrowserInput();
                    }];
    [center addObserverForName:NSApplicationDidResignActiveNotification object:NSApp queue:nil
                    usingBlock:^(NSNotification *note) {
                      finishBrowserInput();
                    }];
    [center addObserverForName:NSMenuDidBeginTrackingNotification object:nil queue:nil
                    usingBlock:^(NSNotification *note) {
                      // Tracking can start after mouse-up. Control-click
                      // also opens a context menu with a left press.
                      NSMenu *menu = note.object;
                      NSWindow *key = NSApp.keyWindow;
                      if (!testing && homeIn(key.parentWindow) &&
                          NSApp.currentEvent.window == key && !menu.supermenu && menu != NSApp.mainMenu)
                        contextMenu = menu;
                    }];
    [center addObserverForName:NSMenuDidEndTrackingNotification object:nil queue:nil
                    usingBlock:^(NSNotification *note) {
                      if (contextMenu == note.object)
                        contextMenu = nil;
                      finishBrowserInput();
                    }];
    for (NSString *event in @[
           NSWindowDidResizeNotification, NSWindowDidChangeScreenNotification,
           NSWindowDidExitFullScreenNotification, NSWindowDidEnterFullScreenNotification
         ]) {
      [center addObserverForName:event
                          object:nil
                           queue:nil
                      usingBlock:^(NSNotification *note) {
                        if (homeIn(note.object))
                          fitBrowser();
                      }];
    }
    // End recordings before the red indicator disappears.
    for (NSString *event in
         @[ NSWindowDidMiniaturizeNotification, NSApplicationDidHideNotification ]) {
      [center addObserverForName:event
                          object:nil
                           queue:nil
                      usingBlock:^(NSNotification *note) {
                        for (Page *p in pages)
                          if (note.object == NSApp || note.object == p.home.window)
                            [p.capture hide];
                      }];
    }
    return "bound";
  }
  NSString *request = [NSString stringWithUTF8String:action];
  if ([request hasPrefix:@"layout"]) {
    applyLayout(home, request);
    return "ok";
  }
  NSArray *tokens = [request componentsSeparatedByString:@" "];
  NSString *op = tokens.firstObject;
  Page *page = tokens.count > 1 ? numbered(tokens[1]) : nil;
  // The card's colour, and whether the theme is dark.
  if ([op isEqual:@"color"] && tokens.count == 5) {
    cardColor = 0xff000000u | (unsigned)[tokens[1] intValue] << 16 | (unsigned)[tokens[2] intValue] << 8 |
                (unsigned)[tokens[3] intValue];
    cardDark = [tokens[4] isEqual:@"dark"];
    for (Page *p in pages)
      applyTheme(p);
    return "ok";
  }
  // Whether it is recorded, then the Terminals working with it.
  if ([op isEqual:@"activity"]) {
    NSMutableArray *words = [NSMutableArray arrayWithObject:page.capture.recording ? @"1" : @"0"];
    for (NSNumber *terminal in agentActivity(page))
      [words addObject:terminal.stringValue];
    actionResult = [words componentsJoinedByString:@" "];
    return actionResult.UTF8String;
  }
  // The agents by their Terminals: "agents ID=NAME …" of this computer,
  // "agents-on COMPUTER ID=NAME …" of another.
  if ([op isEqual:@"agents"] || ([op isEqual:@"agents-on"] && tokens.count > 1)) {
    setAgentNames([op isEqual:@"agents"] ? @"" : tokens[1], tokens);
    return "ok";
  }
  // What this adapter can do, for the window to offer.
  if ([op isEqual:@"features"])
    return "profiles import elements sound errors downloads find computers files";
  if ([op isEqual:@"profiles"]) {
    NSData *json = [[request substringFromIndex:op.length] dataUsingEncoding:NSUTF8StringEncoding];
    NSDictionary *list = [NSJSONSerialization JSONObjectWithData:json options:0 error:nil];
    setProfiles(list);
    actionResult = [foldersLeft(list) componentsJoinedByString:@"\n"];
    return actionResult.UTF8String;
  }
  // The computers whose browsers are used here: their folders and doors.
  if ([op isEqual:@"computers"]) {
    NSData *json = [[request substringFromIndex:op.length] dataUsingEncoding:NSUTF8StringEncoding];
    NSDictionary *list = [NSJSONSerialization JSONObjectWithData:json options:0 error:nil];
    setComputers(list);
    actionResult = [foldersLeft(list) componentsJoinedByString:@"\n"];
    return actionResult.UTF8String;
  }
  if ([op isEqual:@"computer-of"]) {
    actionResult = computerOf(page.profile);
    return actionResult.UTF8String;
  }
  // Where a profile keeps what it has, made or not: nothing for Private.
  if ([op isEqual:@"folder"] && tokens.count == 2) {
    actionResult = folderPath(tokens[1]);
    return actionResult.UTF8String;
  }
  // The profile of the page an agent means: "page-profile COMPUTER TERMINAL
  // PAGE", "-" for this computer. Nothing where that is no page of its
  // computer's.
  if ([op isEqual:@"page-profile"] && tokens.count == 4) {
    NSString *computer = [tokens[1] isEqual:@"-"] ? @"" : tokens[1];
    Page *meant = [tokens[3] isEqual:@"current"] ? currentPage(computer, [tokens[2] intValue]) : numbered(tokens[3]);
    actionResult = meant && reaches(computer, meant) ? meant.profile : @"";
    return actionResult.UTF8String;
  }
  if ([op isEqual:@"typed"])
    return page.typed ? "1" : "";
  // Its computer is there again: what could not be loaded is, once more.
  if ([op isEqual:@"retry"] && tokens.count == 2) {
    for (Page *p in pages.copy)
      if (p.unloaded && reaches(tokens[1], p))
        p->browser->reload(p->browser);
    return "ok";
  }
  if ([op isEqual:@"state"] && page) {
    actionResult = [[NSString alloc] initWithData:jsonData(page.state) encoding:NSUTF8StringEncoding];
    return actionResult.UTF8String;
  }
  if ([op isEqual:@"errors"] && page) {
    actionResult = [[NSString alloc] initWithData:jsonData(page.errors ?: @[]) encoding:NSUTF8StringEncoding];
    return actionResult.UTF8String;
  }
  if ([op isEqual:@"elements"] && page) {
    actionResult = [[NSString alloc] initWithData:jsonData(page.elements ?: @[]) encoding:NSUTF8StringEncoding];
    return actionResult.UTF8String;
  }
  // A note on an element: "note PAGE NUMBER words".
  if ([op isEqual:@"note"] && page && tokens.count >= 3) {
    NSUInteger skip = op.length + [tokens[1] length] + [tokens[2] length] + 3;
    NSString *words = request.length > skip ? [request substringFromIndex:skip] : @"";
    for (NSUInteger i = 0; i < page.elements.count; i++)
      if ([page.elements[i][@"number"] intValue] == [tokens[2] intValue]) {
        NSMutableDictionary *entry = page.elements[i].mutableCopy;
        entry[@"note"] = [words substringToIndex:MIN(words.length, 2000)];
        page.elements[i] = entry;
      }
    return "ok";
  }
  if ([op isEqual:@"forget-element"] && page && tokens.count == 3) {
    [page forgetElement:[tokens[2] intValue]];
    return "ok";
  }
  // Cookies brought from another browser into a profile: "ok" once they are
  // on their way, else why they are not.
  if ([op isEqual:@"cookies"]) {
    NSString *error = startChromium();
    if (error) {
      actionResult = error;
      return actionResult.UTF8String;
    }
    NSData *json = [[request substringFromIndex:op.length] dataUsingEncoding:NSUTF8StringEncoding];
    NSDictionary *asked = [NSJSONSerialization JSONObjectWithData:json options:0 error:nil];
    NSString *profile = [asked isKindOfClass:NSDictionary.class] && [asked[@"profile"] isKindOfClass:NSString.class] ? asked[@"profile"] : @"default";
    if (importCookies(profile, json))
      return "ok";
    actionResult = @"The browser takes the cookies of another profile. Try again in a moment.";
    return actionResult.UTF8String;
  }
  if ([op isEqual:@"cookies-result"]) {
    actionResult = importResult();
    return actionResult.UTF8String;
  }
  if ([op isEqual:@"focus-terminal"]) {
    focusTerminal(home);
    return "ok";
  }
  if ([op isEqual:@"over"]) {
    applyOver(home, tokens);
    return "ok";
  }
  if ([op isEqual:@"drag-on"] || [op isEqual:@"drag-off"]) {
    dragging = [op isEqual:@"drag-on"] ? home : nil;
    for (Page *p in pages)
      updateDrag(p);
    return "ok";
  }
  if ([op isEqual:@"title"]) {
    NSString *title = page.title;
    if (!title.length || [title isEqual:@"about:blank"] || [title isEqual:page.address])
      title = [NSURL URLWithString:page.address ?: @""].host ?: @"New Page";
    actionResult = title;
    return actionResult.UTF8String;
  }
  if ([op isEqual:@"address"]) {
    actionResult = page.address ?: @"";
    return actionResult.UTF8String;
  }
  if ([op isEqual:@"origin"]) {
    actionResult = page.origin ?: @"";
    return actionResult.UTF8String;
  }
  if ([op isEqual:@"icon"]) {
    actionResult = page.icon ?: @"";
    return actionResult.UTF8String;
  }
  // What holds of a page now, for its menu.
  if ([op isEqual:@"menu"] && page) {
    NSMutableArray *words = [NSMutableArray arrayWithObject:page.size ?: @"fit"];
    if (page.look)
      [words addObject:page.look];
    if (webURL(page.address))
      [words addObject:@"web"];
    if (page.picking)
      [words addObject:@"picking"];
    if (page.capture.recording)
      [words addObject:@"recording"];
    if (page.capture.busy)
      [words addObject:@"busy"];
    if (page.capture.draft)
      [words addObject:@"draft"];
    if (page.capture.feedback)
      [words addObject:@"shared"];
    actionResult = [words componentsJoinedByString:@" "];
    return actionResult.UTF8String;
  }
  if ([op isEqual:@"close"] && page) {
    [page requestClose];
    return "ok";
  }
  if ([op isEqual:@"focus"] && page) {
    [page focus];
    return "ok";
  }
  if ([op isEqual:@"perform"] && page && tokens.count == 3) {
    [page perform:tokens[2]];
    return "ok";
  }
  // A page again in another profile, at its address and from its opener:
  // "move PAGE PROFILE" answers the new page's number, and the old one
  // closes at once: the window looked whether something was typed in it. A
  // cleared profile's pages come back so, signed out.
  if ([op isEqual:@"move"] && page && tokens.count == 3) {
    NSString *profile = profileOffered(tokens[2]);
    NSString *error = nil;
    NSString *url = page.address.length ? page.address : @"about:blank";
    // From one computer's browser into another's, no Terminal there has
    // opened it.
    unsigned opener = [computerOf(profile) isEqual:computerOf(page.profile)] ? page.opener : 0;
    Page *p = profile ? newPage(page.home, opener, url, @"", profile, &error) : nil;
    if (!p)
      return NULL;
    if (page.look)
      [p showLook:page.look];
    page.elsewhere = YES;
    // It may have closed by itself while the profile opened.
    if (page->host)
      page->host->close_browser(page->host, 1);
    actionResult = @(p.number).stringValue;
    return actionResult.UTF8String;
  }
  // A page opened from a Terminal: its number. "open-in PROFILE FROM URL"
  // and "new-in PROFILE FROM" open it in a profile; else it is the one of
  // the Terminal's project, or the default. "show" is "open" for a file the
  // window wrote.
  if ([op isEqual:@"open-in"] || [op isEqual:@"show-in"] || [op isEqual:@"new-in"]) {
    if (tokens.count < 3)
      return NULL;
    NSString *profile = tokens[1];
    NSUInteger skip = op.length + profile.length + 2;
    NSString *word = [op substringToIndex:op.length - @"-in".length];
    request = [word stringByAppendingString:[request substringFromIndex:skip - 1]];
    tokens = [request componentsSeparatedByString:@" "];
    op = tokens.firstObject;
    profileNext = profileOffered(profile);
    if (!profileNext)
      return NULL;
  }
  // From its window to this one, as it is: a page, or where one closed
  // lately was, to come back here.
  if ([op isEqual:@"take"] && tokens.count == 2) {
    if (page)
      take(page, home);
    for (NSMutableDictionary *entry in closed)
      if ([entry[@"number"] intValue] == [tokens[1] intValue])
        entry[@"home"] = home;
    return "ok";
  }
  // The page that would open again: the number it had. "closed @NAME" is of
  // that computer's browser.
  if ([op isEqual:@"closed"]) {
    NSString *computer = tokens.count > 1 ? computerOf(tokens[1]) : @"";
    actionResult = [lastClosed(home, computer)[@"number"] stringValue] ?: @"";
    return actionResult.UTF8String;
  }
  // A page that goes on in a window elsewhere closes here at once: its site
  // is not asked, and it does not open again here.
  if ([op isEqual:@"drop"] && page) {
    page.elsewhere = YES;
    page->host->close_browser(page->host, 1);
    assistPump();
    return "ok";
  }
  BOOL file = [op isEqual:@"show"];
  if ([op isEqual:@"open"] || file || [op isEqual:@"new"] || [op isEqual:@"reopen"]) {
    unsigned opener = tokens.count > 1 ? [tokens[1] intValue] : 0;
    NSString *url = @"about:blank", *look = nil;
    NSString *error = nil;
    NSString *profile = profileNext ?: profileFor(opener, nil, &error);
    profileNext = nil;
    if (([op isEqual:@"open"] || file) && tokens.count > 2)
      url = [request substringFromIndex:op.length + [tokens[1] length] + 2];
    if (file && [url hasPrefix:@"file:///"]) {
      if (!writtenPages)
        writtenPages = [NSMutableSet set];
      [writtenPages addObject:url];
    }
    if ([op isEqual:@"reopen"]) {
      NSMutableDictionary *last = lastClosed(home, tokens.count > 2 ? computerOf(tokens[2]) : @"");
      if (!last)
        return NULL;
      url = last[@"address"];
      look = last[@"look"];
      NSString *had = profileOffered(last[@"profile"]);
      [closed removeObjectIdenticalTo:last];
      // A page of another computer never goes out from this one: with its
      // computer gone it does not open.
      if (!had && computerOf(last[@"profile"]).length)
        return NULL;
      profile = had ?: profile;
    }
    Page *p = newPage(home, opener, url, @"", profile, &error);
    if (!p) {
      if (!testing) {
        NSAlert *alert = [NSAlert new];
        alert.messageText = @"Could not open Chromium";
        alert.informativeText = error;
        [alert beginSheetModalForWindow:home.window completionHandler:nil];
      }
      return NULL;
    }
    if (look.length)
      [p showLook:look];
    // A blank page takes the keys in its address once it is shown.
    p.focusWhenShown = [op isEqual:@"new"];
    actionResult = @(p.number).stringValue;
    return actionResult.UTF8String;
  }
  if (!testing)
    return "ok";
  // What follows is the window's and Chromium's state for the tests: asked
  // by "testing-state", or with a click. "state" with a page in front is
  // that page's own, above.
  BOOL clicked = NO;
  if ([op isEqual:@"click-allocate"]) {
    allocateMeanwhile();
  } else if ([op hasPrefix:@"click-"]) {
    clicked = [page testClick:[op substringFromIndex:6]];
    if (!clicked && ![op hasPrefix:@"click-chrome-"])
      return NULL;
  }
  NSDictionary *state = @{
    @"attached" : @(page && page.nativeWindow.parentWindow == home.window &&
                    NSContainsRect(home.window.frame, page.nativeWindow.frame)),
    @"loaded" : @(page && page.title.length && !page->browser->is_loading(page->browser)),
    @"visible" : @(page && page.nativeWindow.isVisible &&
                   page->window->base.base.is_visible(&page->window->base.base)),
    @"pages" : @(pages.count),
    @"address" : page.address ?: @"",
    @"opener" : @(page.opener),
    @"size" : page.size ?: @"",
    @"picking" : @(page.picking),
    @"recording" : @(page.capture.recording),
    @"capturing" : @(page.capture.busy || page.markWhenShown),
    @"draft" : @(page.capture.draft),
    @"reviewing" : @(page.capture.reviewing),
    // What the mark-up window's "…" offers, its look, and how large a pixel
    // of the picture is in it.
    @"choices" : page.capture.testChoices ?: @[],
    @"look" : page.capture.testLook ?: @"",
    @"scale" : @(page.capture.testScale),
    @"feedback" : @(page.capture.feedback != nil),
    @"failure" : page.capture.failure ?: @"",
    @"dragging" : @(dragging != nil),
    // What is cut out of it for what the window drew over it, and whether a
    // menu of the window's has the presses.
    @"cuts" : page ? cutsOf(page) : @[],
    @"menuOpen" : @(home && [menuOpen containsObject:home]),
    @"clicked" : @(clicked),
    @"firstMouse" : @([home acceptsFirstMouse:nil]),
    @"terminalResponder" : @(home.window.firstResponder == home),
    @"ignoresDesktopMouse" : @(home.window.ignoresMouseEvents),
    @"started" : @(started),
    @"page" : @(page.number),
    // The windows that are Chromium's own.
    @"own" : @(ownWindows.count),
    @"activity" : [agentActivity(page) componentsJoinedByString:@" "],
    @"chrome" : @(page && page->host->get_runtime_style(page->host) == CEF_RUNTIME_STYLE_CHROME),
    @"toolbar" : @(page ? page->toolbar.height : 0),
    @"content" : @(page ? page->content.height : 0),
    // Chromium's window without a title's round corners, able to take the
    // keys, and light or dark as asked.
    @"titled" : @((page.nativeWindow.styleMask & NSWindowStyleMaskTitled) != 0),
    @"canKey" : @(page.nativeWindow.canBecomeKeyWindow),
    @"key" : @(page.nativeWindow.isKeyWindow),
    @"scheme" : schemeOf(page)
  };
  actionResult = [[NSString alloc] initWithData:jsonData(state) encoding:NSUTF8StringEncoding];
  return actionResult.UTF8String;
}

@implementation Page (Test)
// Test the items Chrome actually exposed, including submenu construction.
// Only inspect our own test app's native menu windows, never page content.
static BOOL pressMenuItem(id node, NSString *label, unsigned depth) {
  if (!depth)
    return NO;
  if ([node respondsToSelector:@selector(accessibilityLabel)] &&
      [[node accessibilityLabel] isEqual:label] &&
      [node respondsToSelector:@selector(accessibilityPerformPress)])
    return [node accessibilityPerformPress];
  if ([node respondsToSelector:@selector(accessibilityChildren)])
    for (id child in [node accessibilityChildren])
      if (pressMenuItem(child, label, depth - 1))
        return YES;
  return NO;
}

// --control only. Send a real mouse press through AppKit hit testing.
- (BOOL)testClick:(NSString *)identifier {
  if ([identifier hasPrefix:@"key-"]) {
    // A physical key can have opposite meanings across keyboard layouts.
    // Send both the key code and translated characters through NSApplication.
    // The window's own keys typed in a page, too: ⌘T, ⌘W, ⌃Tab and ⇧⌘B.
    NSEventModifierFlags command = NSEventModifierFlagCommand, shift = NSEventModifierFlagShift;
    NSDictionary *keys = @{
      @"key-tr-minus" : @[ @24, @"-", @(command) ],
      @"key-tr-plus" : @[ @21, @"+", @(command | shift) ],
      @"key-tr-equal" : @[ @29, @"=", @(command | shift) ],
      @"key-us-equal" : @[ @24, @"=", @(command) ],
      @"key-us-minus" : @[ @27, @"-", @(command) ],
      @"key-reset" : @[ @29, @"0", @(command) ],
      @"key-new" : @[ @17, @"t", @(command) ],
      @"key-close" : @[ @13, @"w", @(command) ],
      @"key-next-tab" : @[ @48, @"\t", @(NSEventModifierFlagControl) ],
      @"key-browser" : @[ @11, @"B", @(command | shift) ],
      @"key-letter" : @[ @6, @"z", @0 ]
    };
    NSArray *key = keys[identifier];
    if (!key || !self.nativeWindow)
      return NO;
    NSEventModifierFlags flags = [key[2] unsignedIntegerValue];
    [NSApp sendEvent:[NSEvent keyEventWithType:NSEventTypeKeyDown
                                      location:NSZeroPoint
                                 modifierFlags:flags
                                     timestamp:NSProcessInfo.processInfo.systemUptime
                                  windowNumber:self.nativeWindow.windowNumber
                                       context:nil
                                    characters:key[1]
                   charactersIgnoringModifiers:key[1]
                                     isARepeat:NO
                                       keyCode:[key[0] unsignedShortValue]]];
    return YES;
  }
  // What an input method does as it writes a word and settles it.
  if ([identifier isEqual:@"compose"]) {
    id<NSTextInputClient> field = (id)self.nativeWindow.firstResponder;
    if (![field conformsToProtocol:@protocol(NSTextInputClient)])
      return NO;
    [field setMarkedText:@"\u306b\u307b" selectedRange:NSMakeRange(2, 0) replacementRange:NSMakeRange(NSNotFound, 0)];
    [field insertText:@"\u65e5\u672c" replacementRange:NSMakeRange(NSNotFound, 0)];
    return YES;
  }
  if ([identifier isEqual:@"location"])
    return [self focusLocation];
  if ([identifier hasPrefix:@"main-"] || [identifier hasPrefix:@"content-"]) {
    NSArray *args = [identifier componentsSeparatedByString:@"-"];
    if (args.count != 3)
      return NO;
    BOOL chrome = [args[0] isEqual:@"content"];
    NSView *root = self.home;
    NSWindow *w = chrome ? self.nativeWindow : root.window;
    if (!w)
      return NO;
    w.alphaValue = 0;
    if (!w.visible)
      [w orderFront:nil];
    CGFloat x = [args[1] doubleValue], y = [args[2] doubleValue];
    NSPoint point = chrome
        ? NSMakePoint(x, NSHeight(w.contentView.bounds) - toolbar.height - y)
        : [root convertPoint:NSMakePoint(x / w.backingScaleFactor, y / w.backingScaleFactor)
                      toView:nil];
    for (NSNumber *kind in @[ @(NSEventTypeLeftMouseDown), @(NSEventTypeLeftMouseUp) ]) {
      NSEvent *event = [NSEvent mouseEventWithType:kind.integerValue
                                          location:point
                                     modifierFlags:0
                                         timestamp:NSProcessInfo.processInfo.systemUptime
                                      windowNumber:w.windowNumber
                                           context:nil
                                       eventNumber:1
                                        clickCount:1
                                          pressure:1];
      [NSApp sendEvent:event];
    }
    return YES;
  }
  if ([identifier hasPrefix:@"review-"])
    return [self.capture testReview:[identifier substringFromIndex:7]];
  if ([identifier hasPrefix:@"chrome-"]) {
    NSString *label = @{
      @"chrome-new-window" : @"New window ⌘N",
      @"chrome-extensions" : @"Extensions",
      @"chrome-manage-extensions" : @"Manage extensions",
      @"chrome-visit-store" : @"Visit Chrome Web Store"
    }[identifier];
    for (NSWindow *w in NSApp.windows)
      if (label && w.visible && w != self.nativeWindow &&
          [NSStringFromClass(w.class) isEqual:@"NativeWidgetMacNSWindow"] &&
          pressMenuItem(w.contentView, label, 10))
        return YES;
    return NO;
  }
  // Chrome 156 in the wide layout. In a narrow pane Chrome may
  // collapse Forward, changing the positions of the other controls.
  NSNumber *offset = @{@"back" : @20, @"forward" : @57, @"reload" : @85}[identifier];
  BOOL menu = [identifier isEqual:@"app-menu"];
  if (offset || menu) {
    NSWindow *w = self.nativeWindow;
    if (!w || (!menu && NSWidth(w.frame) < 800) || !toolbar.height)
      return NO;
    NSPoint p = NSMakePoint(menu ? NSWidth(w.contentView.bounds) - 23 : offset.doubleValue,
                            NSHeight(w.contentView.bounds) - toolbar.height / 2.0);
    for (NSNumber *kind in
         @[ @(NSEventTypeMouseMoved), @(NSEventTypeLeftMouseDown), @(NSEventTypeLeftMouseUp) ]) {
      [NSApp sendEvent:[NSEvent mouseEventWithType:kind.integerValue
                                          location:p
                                     modifierFlags:0
                                         timestamp:NSProcessInfo.processInfo.systemUptime
                                      windowNumber:w.windowNumber
                                           context:nil
                                       eventNumber:2
                                        clickCount:1
                                          pressure:1]];
    }
    return YES;
  }
  return NO;
}
@end
