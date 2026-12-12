// The native browser adapter is loaded only by Moonship's graphical App.
// Every Page and CEF call lives on the AppKit main thread.
#import <AppKit/AppKit.h>
#include "include/capi/cef_app_capi.h"
#include "include/capi/cef_client_capi.h"
#include "include/capi/cef_browser_capi.h"
#include "include/capi/views/cef_browser_view_capi.h"
#include "include/capi/views/cef_window_capi.h"

typedef void (^Response)(NSData *data, NSString *error);
typedef void (^Completion)(NSDictionary *result, NSString *error);

// Kept in sync with app/browser_pane.rs. The App decides the final
// rectangle in backing pixels. Chromium never resizes a Terminal.
typedef NS_ENUM(unsigned, PaneAction) {
  PaneShow = 1,
  PaneHide,
  PaneClosed,
  PaneZoom,
  PaneLeft,
  PaneRight,
  PaneAbove,
  PaneBelow,
  PaneReset,
  PaneFocus,
  PaneRegister,
  PaneTitle,
  PaneReturn,
  PaneTab,
  FocusLeft,
  FocusRight,
  FocusAbove,
  FocusBelow,
  PaneReveal,
  PaneAgent,
  PaneActivity,
  PaneReconcile
};
@class Page;
@interface TabStrip : NSView
@property(nonatomic, weak) Page *page;
@end

@class Capture;
@interface Page : NSObject {
@public
  cef_browser_t *browser;
  cef_browser_host_t *host;
  cef_registration_t *observer;
  cef_window_t *window;
  cef_rect_t toolbar;
  cef_rect_t content;
}
@property(nonatomic) int number;
@property(nonatomic, copy) NSString *title, *address;
@property(nonatomic, weak) NSWindow *nativeWindow;
@property(nonatomic) unsigned anchor, operatorID, lastAgent;
@property(nonatomic) BOOL focusWhenShown, zoomed, forgotten, markWhenShown, standalone;
@property(nonatomic) CGFloat stripHeight;
@property(nonatomic) unsigned side;
@property(nonatomic, strong) NSView *strip;
@property(nonatomic, copy) NSString *objectGroup;
@property(nonatomic, strong) NSNumber *picked;
@property(nonatomic) BOOL picking;
@property(nonatomic, strong) NSMutableArray *console, *network;
@property(nonatomic, copy) Completion pending;
@property(nonatomic) int serial;
@property(nonatomic, copy) Response response;
@property(nonatomic) NSUInteger generation;
@property(nonatomic, strong) Capture *capture;
- (void)ensureObserver;
- (void)perform:(NSString *)action;
- (void)newTab:(id)sender;
- (void)activate:(BOOL)focus;
- (void)reveal;
- (void)visitAgent:(unsigned)agent;
- (void)requestClose;
- (void)inspect;
- (BOOL)focusLocation;
@end

@interface Page (Strip)
- (void)drawTabs:(NSArray<Page *> *)tabs;
- (BOOL)testClick:(NSString *)identifier;
@end

@interface Page (Control)
- (void)pickElement;
- (void)stopPicking;
- (void)previewWidth:(int)width height:(int)height;
- (void)startObserving;
- (void)cancel:(NSString *)reason;
- (void)received:(NSDictionary *)result error:(NSString *)error;
- (void)observe:(NSString *)event info:(NSDictionary *)info;
- (void)run:(NSArray<NSString *> *)arguments reply:(Response)reply;
@end

BOOL webURL(NSString *url);
BOOL webDocument(NSString *url);
NSWindow *browserSheetParent(void);
NSData *jsonData(id value);
@interface BrowserActivity : NSObject
@property(nonatomic) unsigned terminal;
@property(nonatomic, copy) NSString *name, *detail;
@end
NSArray<BrowserActivity *> *agentActivity(unsigned anchor, int page);
NSString *lastAgent(Page *page);
BOOL browserFirstMouse(NSTimeInterval timestamp);
NSColor *browserBackground(void);

void refreshTabs(unsigned anchor);
void updateBrowserActivity(unsigned anchor);
void assistCapture(void);

BOOL browserTesting(void);
NSData *opaqueScreenshot(NSString *encoded);
BOOL hasClosedTab(unsigned anchor);
void rememberTab(Page *page);
void forgetTabs(unsigned anchor);
void browserNotice(Page *page, NSString *message);
void manageTabs(unsigned anchor, Page *page, NSString *action, NSArray<Page *> *tabs);
Page *openTab(unsigned anchor, NSString *address);
