// The native browser adapter is loaded only by Moonship's graphical App.
// Every Page and CEF call lives on the AppKit main thread.
#import <AppKit/AppKit.h>
#include "include/capi/cef_app_capi.h"
#include "include/capi/cef_client_capi.h"
#include "include/capi/cef_browser_capi.h"
#include "include/capi/views/cef_browser_view_capi.h"
#include "include/capi/views/cef_window_capi.h"
#include "include/capi/cef_request_context_capi.h"
#import "Values.h"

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
  PageReconcile,
  // Its profile, sound, mute or count of errors changed, or whether something
  // was typed in it: asked by `state`.
  PageState,
  // Elements were pointed at, or pointing ended: asked by `elements`.
  PageElements,
  // Cookies brought into a profile were written: told with page 0, asked
  // by `cookies-result`.
  PageImported,
  // ⌘W was typed in it: the window closes it as its tab's cross does.
  PageClose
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
// The pictures that its site names for its tab, the one Chromium is asked for
// among them, and what came of it: width, height and pixels.
@property(nonatomic, copy) NSArray<NSString *> *icons;
@property(nonatomic) NSUInteger iconAsked;
@property(nonatomic, copy) NSString *icon;
@property(nonatomic, weak) NSWindow *nativeWindow;
// The view of the window that has it, and where that one shows it, in
// points from its top left, with the card's bottom corners it reaches.
@property(nonatomic, weak) NSView *home;
@property(nonatomic) BOOL placed;
@property(nonatomic) NSRect frame;
@property(nonatomic) unsigned corners;
// The Terminal it was opened from, how it came, and when it was last shown.
@property(nonatomic) unsigned opener, operatorID, lastAgent;
@property(nonatomic, copy) NSString *origin, *size;
// What it was told of its medium last, as Chromium's own command has it: the
// person's choice of a light or a dark system is in it, beside what an agent
// asked for. Whether it tells what it sees of that; the sessions that say it
// after Developer Tools, and whether one more is on its way; and until when
// those tools take it away as they come, and whether it is asked just now.
// Whether a press on its button waits for what it sees, and one more after it.
// How often it was told of its medium.
@property(nonatomic, copy) NSDictionary *medium;
@property(nonatomic) BOOL looksOut, joining, asking;
@property(nonatomic) BOOL switching, switchAgain;
@property(nonatomic) NSUInteger words;
@property(nonatomic, strong) NSMutableArray<NSString *> *lookSessions;
@property(nonatomic) CFTimeInterval toolsUntil;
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
// Not 0 while an agent's commands keep the page drawn though it is not seen:
// another number with each of them.
@property(nonatomic) NSUInteger awake;
// What the page had counted of presses and keys before the one it is given
// undrawn: that is told as done if the page counted it.
@property(nonatomic, strong) NSArray *undrawn;
@property(nonatomic, strong) Capture *capture;
// The profile it was opened in: "default", "private", a profile's id, or
// "@NAME" in the browser of the computer of that name.
@property(nonatomic, copy) NSString *profile;
// Whether something was typed in it since it loaded, which only a page of
// another computer tells; whether its last load failed; and whether it goes
// on in another window, so that it closes here for good.
@property(nonatomic) BOOL typed, unloaded, elsewhere;
// Whether a frame of it plays sound now, by the execution context that
// said so; its errors since it last loaded; the elements pointed at.
@property(nonatomic, strong) NSMutableDictionary<NSNumber *, NSNumber *> *sounding;
@property(nonatomic, strong) NSMutableArray<NSDictionary *> *errors;
@property(nonatomic) NSUInteger errorCount;
@property(nonatomic, strong) NSMutableArray<NSDictionary *> *elements;
@property(nonatomic) BOOL pickingMany, statePending;
// Elements pressed but left out: their answer was too large or unread.
@property(nonatomic) NSUInteger elementsDropped;
// The window's own calls of DevTools methods, by id, waiting for answers,
// and the most bytes each answer may have where it has a limit.
@property(nonatomic, strong) NSMutableDictionary<NSNumber *, Completion> *calls;
@property(nonatomic, strong) NSMutableDictionary<NSNumber *, NSNumber *> *callLimits;
// The page closed: what it was asked of is answered, and nothing more is.
@property(nonatomic) BOOL gone;
// While pointing: the guard's script for new documents, as Chromium names
// it, and the frames of other processes the page holds, each by the
// session Chromium attached for it.
@property(nonatomic, copy) NSString *guardIdentifier;
@property(nonatomic, strong) NSMutableDictionary<NSString *, NSString *> *outsideFrames;
// Frames of another process held at their start while pointing, until
// their cover is on: Chromium starts them when they are let go.
@property(nonatomic, strong) NSMutableSet<NSString *> *heldFrames;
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
// What it is told of the system instead of how Moonship looks: "light" or
// "dark", nil for nothing.
- (NSString *)look;
- (void)showLook:(NSString *)look;
- (void)switchLook;
- (void)watchLook;
- (void)startObserving;
- (void)cancel:(NSString *)reason;
- (void)received:(NSDictionary *)result error:(NSString *)error;
- (void)observe:(NSString *)event info:(NSDictionary *)info;
- (void)run:(NSArray<NSString *> *)arguments reply:(Response)reply;
- (void)pickElements;
- (void)answered:(int)serial result:(NSDictionary *)result error:(NSString *)error;
- (NSUInteger)limitOf:(int)serial;
// Answers each call still waiting with `why`, as when the page closes.
- (void)answerAll:(NSString *)why;
- (void)forgetElement:(int)number;
- (void)forgetPictures;
- (void)loadStarted;
- (NSDictionary *)state;
- (void)clearElements;
- (void)discardElements;
@end

// Profiles: their request contexts, Private's while it has pages, and
// the cookies brought into one.
void setProfiles(NSDictionary *list);
NSString *profileFor(unsigned terminal, NSString *asked, NSString **error);
NSString *profileNamed(NSString *name);
// The browsers of other computers, whose profiles are "@NAME" and "@NAME/ID"
// apart from the person's: their pages are on that computer's network, not on
// this one's.
void setComputers(NSDictionary *list);
// The computer whose browser a profile is, by its name: empty for this one.
NSString *computerOf(NSString *profile);
// Whether it is Private, of this computer or another.
BOOL keepsNothing(NSString *profile);
// A profile as the window names it: one of another computer's browser too,
// which no agent here may name.
NSString *profileOffered(NSString *name);
// The folder a profile has, there or not yet: empty for Private.
NSString *folderPath(NSString *profile);
NSArray<NSString *> *foldersLeft(NSDictionary *list);
void workUntil(BOOL (^done)(void));
NSArray<NSDictionary *> *profileRows(void);
cef_request_context_t *contextFor(NSString *profile);
void pageGone(Page *page);
BOOL importCookies(NSString *profile, NSData *json);
NSString *importResult(void);
BOOL browserIsolated(void);
NSString *chromiumRoot(NSString **error);
void forgetFolders(void);
// Pages ask where to save what they download, but never under test.
int askWhereToSave(struct _cef_download_handler_t *self, cef_browser_t *browser,
                   struct _cef_download_item_t *item, const cef_string_t *suggested,
                   struct _cef_before_download_callback_t *callback);
void tellState(Page *page);
NSString *loadProfileFunctions(void *library);
NSArray<Page *> *openPages(void);
// The window that has a page, or the main one of what is no page's.
void notifyWindow(Page *page, PageNews news);

BOOL webURL(NSString *url);
BOOL webDocument(NSString *url);
NSWindow *browserSheetParent(Page *page);

// A page's capture or selection changed: the window hears of a recording.
void refreshTabs(Page *page);
void updateBrowserActivity(Page *page);
void assistCapture(void);

BOOL browserTesting(void);
NSData *opaqueScreenshot(NSString *encoded);
void browserNotice(Page *page, NSString *message);
// Runs `work`, which reads what a page or Chromium sent. An exception there
// would end the App: it is dropped, `instead` runs where given, and the
// window is told in words.
void guarded(Page *page, void (^work)(void), void (^instead)(void));
// The pictures of elements: removed with their page, all at quit, and
// those an App that died left at the next start.
void forgetElementFolder(void);
void forgetDeadElementFolders(void);
