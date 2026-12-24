// A capture has one owner, one outstanding frame and no idle timer.
// User drafts stay local until an explicit, revision-specific share.
#import "Capture.h"
#include <dlfcn.h>

static id<MoonshipVideo> newMovie(void) {
  static Class movie;
  static dispatch_once_t once;
  dispatch_once(&once, ^{
    NSString *file = [NSBundle.mainBundle.privateFrameworksPath
        stringByAppendingPathComponent:@"MoonshipVideo.dylib"];
    if (file && dlopen(file.fileSystemRepresentation, RTLD_LOCAL | RTLD_NOW))
      movie = NSClassFromString(@"PageMovie");
  });
  return [movie new];
}
static NSTimeInterval now(void) { return NSProcessInfo.processInfo.systemUptime; }

@interface Capture ()
@property(nonatomic) BOOL recording, busy, byAgent, stopping;
@property(nonatomic) int ticket;
@property(nonatomic) NSUInteger generation;
@property(nonatomic) NSInteger seconds;
@property(nonatomic) NSTimeInterval start, end, frameTime;
@property(nonatomic, strong) id<MoonshipVideo> encoder;
@property(nonatomic, strong) dispatch_queue_t work;
@property(nonatomic, strong) Review *review;
@property(nonatomic, strong) NSDictionary *feedback;
@property(nonatomic, strong) NSData *attachment, *agentClip;
@property(nonatomic) unsigned clipOwner;
@property(nonatomic, copy) Response waiting;
@property(nonatomic, copy) NSString *failure, *address;
@end

@implementation Capture
+ (instancetype)forPage:(Page *)page {
  if (!page.capture) {
    page.capture = [Capture new];
    page.capture.page = page;
    page.capture.work =
        dispatch_queue_create("com.bgnresearch.moonship.capture", DISPATCH_QUEUE_SERIAL);
  }
  return page.capture;
}
- (BOOL)draft {
  return self.review != nil;
}
- (BOOL)reviewing {
  return self.review.visible;
}

- (void)reset:(NSString *)error {
  self.generation++;
  BOOL reported = _recorder != 0;
  _recorder = 0;
  self.busy = self.recording = self.stopping = self.byAgent = NO;
  self.ticket = 0;
  self.encoder = nil;
  self.failure = error;
  Response waiting = self.waiting;
  self.waiting = nil;
  if (waiting)
    waiting(nil, error ?: @"Recording canceled");
  if (reported)
    updateBrowserActivity(self.page);
  else
    refreshTabs(self.page);
}
- (void)revoke {
  self.feedback = nil;
  self.attachment = self.agentClip = nil;
  [self.review hide];
  self.review = nil;
  [self reset:nil];
}
- (void)hide {
  // A covering palette can outlive the screenshot request. Keep the intent
  // on this draft, separate from a review the user closed deliberately.
  if (self.review.visible)
    self.review.deferred = YES;
  [self.review hide];
  if (self.recording)
    [self stop];
}
- (void)reattach {
  if (self.review.deferred)
    [self.review show];
}
- (void)fail:(NSString *)reason {
  BOOL alert = !self.byAgent && !browserTesting() && self.page.nativeWindow.parentWindow;
  [self reset:reason];
  if (alert) {
    NSAlert *a = [NSAlert new];
    a.messageText = reason;
    [a beginSheetModalForWindow:browserSheetParent(self.page) completionHandler:nil];
  }
}
- (void)present:(NSData *)data {
  Review *review = [[Review alloc] initWithCapture:self data:data video:self.encoder];
  if (!review) {
    [self fail:@"Could not open this capture. Try a smaller viewport."];
    return;
  }
  self.feedback = nil;
  self.attachment = nil;
  self.review = review;
  [self reset:nil];
  [self.review show];
}
- (void)finish {
  if (self.stopping)
    return;
  self.stopping = YES;
  NSUInteger gen = self.generation;
  id<MoonshipVideo> video = self.encoder;
  NSTimeInterval elapsed = MIN(60, self.end - self.start);
  dispatch_async(self.work, ^{
    [video finish:elapsed
             done:^(NSData *movie) {
               dispatch_async(dispatch_get_main_queue(), ^{
                 if (gen != self.generation)
                   return;
                 if (!movie) {
                   [self fail:@"Could not finish the recording. Try a shorter clip."];
                 } else if (!self.byAgent) {
                   [self present:movie];
                 } else {
                   Response waiting = self.waiting;
                   self.waiting = nil;
                   self.clipOwner = self.recorder;
                   self.agentClip = movie; // A failed exclusive file create can be retried.
                   [self reset:nil];
                   if (waiting)
                     waiting(movie, nil);
                 }
               });
             }];
  });
}
- (void)stop {
  if (!self.recording)
    return;
  self.recording = NO;
  self.end = now();
  refreshTabs(self.page);
  // A frame already requested may be the first frame of a short clip.
  if (!self.ticket)
    [self finish];
}
- (void)requestFrame {
  if (self.recording && now() - self.start >= 60) {
    [self stop];
    return;
  }
  Page *p = self.page;
  if (!p || !p->host || !p->observer || !p.nativeWindow.parentWindow) {
    if (self.recording)
      [self stop];
    else
      [self fail:@"Show this tab before capturing it"];
    return;
  }
  static int next = 500000000;
  if (next == 999999999)
    next = 500000000;
  int ticket = ++next;
  self.ticket = ticket;
  self.frameTime = now();
  NSDictionary *params =
      self.encoder
          ? @{@"format" : @"png", @"captureBeyondViewport" : @NO, @"optimizeForSpeed" : @YES}
          : @{@"format" : @"png", @"captureBeyondViewport" : @NO};
  NSData *msg =
      jsonData(@{@"id" : @(ticket), @"method" : @"Page.captureScreenshot", @"params" : params});
  if (!p->host->send_dev_tools_message(p->host, msg.bytes, msg.length)) {
    [self fail:@"Chromium could not capture this page"];
    return;
  }
  assistCapture();
  __weak Capture *weak = self;
  dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 5 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{
    Capture *c = weak;
    if (c.ticket != ticket)
      return;
    // A renderer may disappear during navigation. Preserve frames that
    // already made it to the encoder and ignore the late CDP result.
    if (c.encoder) {
      c.ticket = 0;
      if (c.recording)
        [c stop];
      else
        [c finish];
    } else {
      [c fail:@"Chromium did not return a frame"];
    }
  });
}
- (void)receive:(NSString *)base64 {
  int ticket = self.ticket;
  if (!ticket)
    return;
  NSTimeInterval elapsed = self.frameTime - self.start;
  id<MoonshipVideo> video = self.encoder;
  dispatch_async(self.work, ^{
    @autoreleasepool {
      NSData *data = video ? [[NSData alloc] initWithBase64EncodedString:base64 ?: @"" options:0]
                           : opaqueScreenshot(base64 ?: @"");
      BOOL ok = data.length && data.length <= 32 * 1024 * 1024 &&
                (!video || [video append:data time:elapsed]);
      dispatch_async(dispatch_get_main_queue(), ^{
        if (ticket != self.ticket)
          return;
        self.ticket = 0;
        if (!ok) {
          [self fail:@"Could not capture the page. Try a smaller viewport."];
        } else if (!video) {
          [self present:data];
        } else if (!self.recording) {
          [self finish];
        } else {
          NSInteger seconds = now() - self.start;
          if (seconds != self.seconds) {
            self.seconds = seconds;
            refreshTabs(self.page);
          }
          if (seconds >= 60) {
            [self stop];
            return;
          }
          NSTimeInterval delay = MAX(0.001, 1.0 / 12 - (now() - self.frameTime));
          dispatch_after(dispatch_time(DISPATCH_TIME_NOW, delay * NSEC_PER_SEC),
                         dispatch_get_main_queue(), ^{
                           if (self.encoder == video && self.recording)
                             [self requestFrame];
                         });
        }
      });
    }
  });
}

- (NSString *)begin:(BOOL)video agent:(BOOL)agent {
  if (self.busy)
    return @"A capture is already in progress";
  NSWindow *parent = self.page.nativeWindow.parentWindow;
  if (!parent || (!browserTesting() && (NSApp.hidden || parent.miniaturized || !parent.isVisible)))
    return @"Show this tab before recording";
  if (self.review && !agent) {
    [self.review show];
    return nil;
  }
  [self.page ensureObserver];
  if (video) {
    self.encoder = newMovie();
    if (!self.encoder)
      return @"Moonship could not load the video encoder";
  }
  if (!agent) {
    // A new draft and the earlier share are distinct revisions. Keep
    // the old share until we have actually captured its replacement.
    self.address = self.page.address;
  }
  self.failure = nil;
  self.byAgent = agent;
  if (agent)
    self.agentClip = nil;
  self.busy = YES;
  self.recording = video;
  if (video) {
    NSUInteger generation = self.generation;
    __weak Capture *weak = self;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 60 * NSEC_PER_SEC), dispatch_get_main_queue(),
                   ^{
                     if (weak.generation == generation)
                       [weak stop];
                   });
  }
  self.seconds = 0;
  self.start = now();
  [self.page stopPicking];
  refreshTabs(self.page);
  [self requestFrame];
  return self.failure;
}

- (void)perform:(NSString *)op {
  if ([op isEqual:@"discard"]) {
    [self.review hide];
    self.review = nil;
  } else if ([op isEqual:@"unshare"]) {
    self.attachment = nil;
    self.feedback = nil;
    [self.review update];
  } else if ([op isEqual:@"review"]) {
    [self.review show];
  } else if ([op isEqual:@"record"] && self.recording) {
    if (self.byAgent) {
      // Stopping an agent recording from the strip cancels its export.
      [self reset:@"Recording stopped by the user"];
    } else {
      [self stop];
    }
  } else if (!self.busy) {
    NSString *error = [self begin:[op isEqual:@"record"] agent:NO];
    if (error && !self.failure)
      [self fail:error];
  }
  refreshTabs(self.page);
}
- (void)publish:(NSData *)data details:(NSDictionary *)details {
  if (!self.page->host || !self.review || !data.length)
    return;
  NSMutableDictionary *info = [details mutableCopy];
  info[@"id"] = NSUUID.UUID.UUIDString;
  // A URL can repeat the very text the user covered. Preserve the field
  // for clients without retaining the page address in this revision.
  BOOL covered = [self.review hasCover];
  info[@"url"] = covered ? @"" : (self.address ?: @"");
  info[@"page"] = @(self.page.number);
  info[@"bytes"] = @(data.length);
  self.attachment = data;
  self.feedback = [info copy];
  refreshTabs(self.page);
  [self.review update];
}
- (void)agent:(NSArray<NSString *> *)args terminal:(unsigned)caller reply:(Response)reply {
  NSString *op = args.firstObject;
  if (args.count == 2 && [op isEqual:@"feedback"]) {
    reply(jsonData(self.feedback ?: NSNull.null), nil);
    return;
  }
  if (args.count == 3 && [op isEqual:@"attachment"]) {
    if ([args[2] isEqual:self.feedback[@"id"]])
      reply(self.attachment, nil);
    else
      reply(nil, @"No shared attachment with this id on this page");
    return;
  }
  if (args.count == 3 && [op isEqual:@"record"]) {
    if ([args[2] isEqual:@"start"]) {
      NSString *error = [self begin:YES agent:YES];
      if (!error) {
        _recorder = caller;
        refreshTabs(self.page);
      }
      reply(nil, error);
      return;
    }
    if ([args[2] isEqual:@"stop"]) {
      unsigned owner = self.agentClip ? self.clipOwner : self.recorder;
      if (owner && owner != caller) {
        reply(nil, @"Only the recording terminal can export this clip");
      } else if (self.agentClip) {
        reply(self.agentClip, nil);
      } else if (!self.byAgent || self.waiting) {
        reply(nil, self.failure ?: @"No agent recording on this page");
      } else {
        self.waiting = reply;
        [self stop];
      }
      return;
    }
  }
  reply(nil, @"See moonship browser help");
}
- (BOOL)testReview:(NSString *)action {
  return browserTesting() && [self.review testClick:action];
}
- (NSArray *)testChoices {
  return self.review.testChoices ?: @[];
}
- (NSString *)testLook {
  return self.reviewing ? (self.review.testDark ? @"dark" : @"light") : @"";
}
- (double)testScale {
  return self.reviewing ? self.review.testScale : 0;
}
@end
