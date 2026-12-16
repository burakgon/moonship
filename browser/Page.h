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

// What the browser tells the window of a page, by its number. Kept in
// sync with app/window/pages.rs. The window decides where each page goes
// and gives its rectangle in points. Chromium never resizes a Terminal.
typedef NS_ENUM(unsigned, PageNews) {
  PageOpened = 1,
  PageTitle,
  PageClosed,
  PagePressed,
  PageActivity,
  PageShow,
  PageNew,
  PageReconcile
};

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
// The Terminal it was opened from, how it came, and when it was last shown.
@property(nonatomic) unsigned opener, operatorID, lastAgent;
@property(nonatomic, copy) NSString *origin, *size;
@property(nonatomic) NSUInteger shown;
@property(nonatomic) BOOL focusWhenShown, markWhenShown, reportedRecording;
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
- (void)focus;
- (void)reveal;
- (void)requestClose;
- (void)inspect;
- (BOOL)focusLocation;
@end

// --control only: presses, keys and Chromium's own menus, sent through AppKit.
@interface Page (Test)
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
BOOL browserFirstMouse(NSTimeInterval timestamp);
NSColor *browserBackground(void);

// A page's capture or selection changed: the window hears of a recording.
void refreshTabs(Page *page);
void updateBrowserActivity(Page *page);
void assistCapture(void);

BOOL browserTesting(void);
NSData *opaqueScreenshot(NSString *encoded);
void browserNotice(Page *page, NSString *message);
