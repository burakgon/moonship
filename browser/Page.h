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

@interface Page : NSObject {
@public
  cef_browser_t *browser;
  cef_browser_host_t *host;
  cef_registration_t *observer;
  cef_window_t *window;
  cef_rect_t toolbar;
  cef_rect_t content;
}
@property(nonatomic) unsigned owner; // zero for a page opened by the user
@property(nonatomic) int number;
@property(nonatomic, copy) NSString *title, *address;
@property(nonatomic, weak) NSWindow *nativeWindow;
@property(nonatomic, strong) NSPopUpButton *tabs;
@property(nonatomic, strong) NSButton *takeControl;
@property(nonatomic) BOOL paused;
@property(nonatomic, strong) NSMutableArray *console, *network;
@property(nonatomic, copy) Completion pending;
@property(nonatomic) int serial;
@property(nonatomic, copy) Response response;
@property(nonatomic) NSUInteger generation;
- (void)newTab:(id)sender;
- (void)activate:(BOOL)focus;
- (void)requestClose;
- (void)inspect;
- (void)toggleControl;
@end

@interface Page (Control)
- (void)startObserving;
- (void)cancel:(NSString *)reason;
- (void)received:(NSDictionary *)result error:(NSString *)error;
- (void)observe:(NSString *)event info:(NSDictionary *)info;
- (void)run:(NSArray<NSString *> *)arguments reply:(Response)reply;
@end

BOOL webURL(NSString *url);
NSData *jsonData(id value);
void agentRequest(unsigned owner, NSArray<NSString *> *args, Response reply);
