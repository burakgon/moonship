// moonship-simulator, the one program of Moonship that reaches into what
// Apple keeps to its own simulators (docs/adr/0090). It knows their list,
// gives a window their screen as a layer, encodes it for whoever is further
// away, turns them, and reads what is on the screen. The pictures of an
// Android emulator, which that writes into a file, it shows in the same way.
//
// `moonship devices keep` begins it and asks it on its standard input, one
// line at a time: a JSON object, or for what comes with every picture a few
// words. It answers on its standard output in frames, each a length of four
// bytes, one byte that says what it is, and that: 1 a JSON object, 2 a
// picture. It ends with its standard input.
//
// How a display is found and heard, how a device is turned and how its screen
// is read in words are adapted from serve-sim, Copyright 2026 Evan Bacon,
// Apache License 2.0, which has the last two from idb, Copyright (c) Meta
// Platforms, Inc. and affiliates, MIT License. Changed for Moonship: see
// NOTICES.txt beside this.
#import <AppKit/AppKit.h>
#import <CoreMedia/CoreMedia.h>
#import <IOSurface/IOSurface.h>
#import <ImageIO/ImageIO.h>
#import <QuartzCore/QuartzCore.h>
#import <VideoToolbox/VideoToolbox.h>
#import <Accelerate/Accelerate.h>
#import <dlfcn.h>
#import <libproc.h>
#import <mach/mach.h>
#import <mach-o/getsect.h>
#import <mach-o/ldsyms.h>
#import <objc/message.h>
#import <sys/mman.h>
#import <sys/stat.h>

// Apple's own names, declared here as they are used.
@interface NSObject (CoreSimulator)
+ (id)sharedServiceContextForDeveloperDir:(NSString *)folder error:(NSError **)error;
- (id)defaultDeviceSetWithError:(NSError **)error;
- (uint64_t)registerNotificationHandlerOnQueue:(dispatch_queue_t)queue
                                       handler:(void (^)(NSDictionary *))handler;
- (id)io;
- (void)updateIOPorts;
- (id)descriptor;
- (id)portIdentifier;
- (id)screenProperties;
- (uint32_t)uiOrientation;
- (NSString *)uniqueId;
- (NSUInteger)screenType;
- (IOSurfaceRef)framebufferSurface;
- (void)registerScreenCallbacksWithUUID:(NSUUID *)uuid
                          callbackQueue:(dispatch_queue_t)queue
                          frameCallback:(void (^)(void))frame
                surfacesChangedCallback:(void (^)(void))surfaces
              propertiesChangedCallback:(void (^)(void))properties;
- (void)unregisterScreenCallbacksWithUUID:(NSUUID *)uuid;
- (mach_port_t)lookup:(NSString *)name error:(NSError **)error;
- (void)simulateMemoryWarning;
- (BOOL)setHardwareKeyboardEnabled:(BOOL)enabled keyboardType:(uint8_t)type error:(NSError **)error;
- (void)sendAccessibilityRequestAsync:(id)request
                      completionQueue:(dispatch_queue_t)queue
                    completionHandler:(void (^)(id))handler;
@end
@interface NSObject (Translator)
+ (id)sharedInstance;
+ (id)emptyResponse;
- (id)frontmostApplicationWithDisplayId:(uint32_t)display bridgeDelegateToken:(NSString *)token;
- (id)objectAtPoint:(CGPoint)point displayId:(uint32_t)display bridgeDelegateToken:(NSString *)token;
- (id)macPlatformElementFromTranslation:(id)translation;
@end
@interface CAContext : NSObject
+ (instancetype)contextWithCGSConnection:(uint32_t)connection options:(NSDictionary *)options;
@property(readonly) uint32_t contextId;
@property(strong) CALayer *layer;
- (void)invalidate;
@end
@interface CALayer (Contents)
- (void)setContentsChanged;
@end
extern uint32_t CGSMainConnectionID(void);

static dispatch_queue_t work, out; // All that is known, and what is written.
static id devices;                 // The simulators of this login.
static NSMutableDictionary<NSString *, id> *shown;

static void frame(uint8_t kind, NSData *body) {
  dispatch_async(out, ^{
    uint32_t length = htonl((uint32_t)body.length);
    if (fwrite(&length, 4, 1, stdout) != 1 || fwrite(&kind, 1, 1, stdout) != 1 ||
        fwrite(body.bytes, 1, body.length, stdout) != body.length || fflush(stdout))
      _exit(0); // Nobody is there any more.
  });
}
static void say(NSDictionary *told) {
  NSData *body = [NSJSONSerialization dataWithJSONObject:told options:0 error:nil];
  if (body)
    frame(1, body);
}
static void answer(NSDictionary *asked, NSDictionary *told) {
  if (!asked[@"ask"])
    return;
  NSMutableDictionary *whole = [NSMutableDictionary dictionaryWithDictionary:told ?: @{}];
  whole[@"answer"] = asked[@"ask"];
  say(whole);
}
static void failed(NSDictionary *asked, NSString *why) { answer(asked, @{@"failed" : why}); }

static NSNumber *truth(BOOL it) { return it ? @YES : @NO; }
static double seconds(void) { return CACurrentMediaTime(); }

static id device(NSString *udid) {
  for (id each in [devices valueForKey:@"devices"])
    if ([[[each valueForKey:@"UDID"] UUIDString] isEqual:udid])
      return each;
  return nil;
}

// One display of a device: Apple's own, or one that an emulator's pictures go
// into.
@interface Display : NSObject {
@public
  IOSurfaceRef surface;
  uint32_t seed;
  double corners[4]; // From the top left, clockwise, in its own pixels.
  double points;     // How many of them are one point.
}
@property(nonatomic, strong) id descriptor;
@property(nonatomic, strong) NSUUID *heard;
@property(nonatomic, copy) NSString *number;
@property(nonatomic) uint32_t orientation;
@end
@implementation Display
- (void)take:(IOSurfaceRef)next {
  if (next)
    CFRetain(next);
  if (surface)
    CFRelease(surface);
  surface = next;
}
- (void)dealloc {
  if (surface)
    CFRelease(surface);
}
- (int)turn {
  // Quarters clockwise until its picture stands upright.
  switch (self.orientation) {
  case 2:
    return 2;
  case 3:
    return 1;
  case 4:
    return 3;
  default:
    return 0;
  }
}
- (BOOL)isLit {
  // A foldable's other display stays there, all black.
  if (!surface || IOSurfaceLock(surface, kIOSurfaceLockReadOnly, NULL))
    return NO;
  size_t w = IOSurfaceGetWidth(surface), h = IOSurfaceGetHeight(surface),
         row = IOSurfaceGetBytesPerRow(surface);
  const uint8_t *bytes = IOSurfaceGetBaseAddress(surface);
  BOOL lit = NO;
  for (size_t y = h / 48; y < h && !lit; y += h / 24)
    for (size_t x = w / 48; x < w && !lit; x += w / 24) {
      const uint8_t *at = bytes + y * row + x * 4;
      lit = at[0] + at[1] + at[2] > 24;
    }
  IOSurfaceUnlock(surface, kIOSurfaceLockReadOnly, NULL);
  return lit;
}
@end

// How large it is to its apps, as it stands upright.
static NSArray<NSNumber *> *upright(Display *it) {
  double w = IOSurfaceGetWidth(it->surface) / MAX(1, it->points), h = IOSurfaceGetHeight(it->surface) / MAX(1, it->points);
  return it.turn % 2 ? @[ @(h), @(w) ] : @[ @(w), @(h) ];
}

@class Shown;

// Somebody who looks at a device: a window, by a layer, or anybody else, by
// pictures one after the other.
@interface Look : NSObject {
@public
  VTCompressionSessionRef encoder;
  VTPixelRotationSessionRef turner;
  CVPixelBufferPoolRef turned;
  size_t width, height; // As it goes out.
  // The number of the last picture that went out, and how many the encoder
  // still has. It leaves some out where it has no bits for them, and nobody
  // is to miss those: only what goes out has a number.
  _Atomic uint64_t went;
  _Atomic int inside;
}
@property(nonatomic) uint32_t watch;
@property(nonatomic, weak) Shown *of;
@property(nonatomic) BOOL encodes;
@property(nonatomic, strong) CAContext *context;
@property(nonatomic, strong) CALayer *layer;
@property(nonatomic) int edge, rate, bits;
@property(nonatomic) uint64_t heard; // The number of the last picture that was seen.
@property(nonatomic) int room;       // How many may be on their way.
@property(nonatomic) BOOL behind, waits, key;
@property(nonatomic) double last;
@property(nonatomic) int calm; // How often a picture that stands was sent again.
@end

@interface Shown : NSObject {
@public
  const uint8_t *map; // An emulator's pictures, as it writes them.
  size_t mapped, width, height;
}
@property(nonatomic, copy) NSString *name;
@property(nonatomic, strong) id simulator;
@property(nonatomic, strong) NSArray<Display *> *displays;
@property(nonatomic, strong) Display *lit;
@property(nonatomic, strong) NSMutableDictionary<NSNumber *, Look *> *looks;
@property(nonatomic, strong) NSMutableArray *spare;
@property(nonatomic) uint64_t round;
@property(nonatomic) BOOL night; // All of its picture is black.
// What its lit display shows. Asked of a device that nobody looks at any more
// it is nothing: a picture that was put off for its time comes after that.
- (IOSurfaceRef)surface;
@end

@implementation Look

- (void)close {
  if (encoder) {
    VTCompressionSessionCompleteFrames(encoder, kCMTimeInvalid);
    VTCompressionSessionInvalidate(encoder);
    CFRelease(encoder);
    encoder = NULL;
  }
  if (turner) {
    VTPixelRotationSessionInvalidate(turner);
    CFRelease(turner);
    turner = NULL;
  }
  if (turned) {
    CVPixelBufferPoolRelease(turned);
    turned = NULL;
  }
}
- (void)dealloc {
  [self close];
  [_context invalidate];
}

// Says what will be seen from now on, and how large: at the beginning, when
// a device is turned, and when a foldable goes over to its other display.
- (void)begin {
  Display *lit = self.of.lit;
  if (!lit || !lit->surface)
    return;
  size_t w = IOSurfaceGetWidth(lit->surface), h = IOSurfaceGetHeight(lit->surface);
  int turn = lit.turn;
  BOOL across = turn % 2;
  double scale = 1;
  NSMutableDictionary *told = [@{
    @"is" : @"screen",
    @"watch" : @(self.watch),
    @"display" : lit.number ?: @"",
    @"quarter" : @(turn), // As the device is held, however its picture goes out.
    @"night" : @(self.of.night),
    @"points" : upright(lit)
  } mutableCopy];
  if (self.encodes) {
    size_t tall = MAX(w, h);
    scale = MIN(1, (double)self.edge / tall);
    size_t uw = across ? h : w, uh = across ? w : h; // Upright.
    width = MAX(16, 2 * (size_t)lround(uw * scale / 2));
    height = MAX(16, 2 * (size_t)lround(uh * scale / 2));
    if (![self open:turn]) {
      say(@{@"is" : @"ended", @"watch" : @(self.watch), @"why" : @"This Mac cannot encode its picture."});
      return;
    }
    told[@"width"] = @(width);
    told[@"height"] = @(height);
    told[@"turn"] = @0;
  } else {
    if (!self.context) {
      self.context = [NSClassFromString(@"CAContext") contextWithCGSConnection:CGSMainConnectionID()
                                                                       options:@{}];
      self.layer = [CALayer layer];
      if (!self.context.contextId) {
        say(@{@"is" : @"ended", @"watch" : @(self.watch), @"why" : @"No screen is attached to this login."});
        return;
      }
    }
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    self.layer.frame = CGRectMake(0, 0, w, h);
    self.layer.contents = (__bridge id)lit->surface;
    self.context.layer = self.layer;
    [CATransaction commit];
    [CATransaction flush];
    told[@"context"] = @(self.context.contextId);
    told[@"width"] = @(w);
    told[@"height"] = @(h);
    told[@"turn"] = @(turn);
  }
  NSMutableArray *corners = [NSMutableArray array];
  for (int i = 0; i < 4; i++)
    [corners addObject:@(round(lit->corners[self.encodes ? (i + 4 - turn) % 4 : i] * scale * 10) / 10)];
  told[@"corners"] = corners;
  say(told);
  [self show];
}

- (BOOL)open:(int)turn {
  [self close];
  // On this chip an encoder that is made for calls. Elsewhere any other.
  for (int fast = 1; fast >= 0 && !encoder; fast--) {
    NSDictionary *wanted = fast ? @{
      (id)kVTVideoEncoderSpecification_EnableLowLatencyRateControl : @YES,
      (id)kVTVideoEncoderSpecification_EnableHardwareAcceleratedVideoEncoder : @YES
    }
                                : nil;
    if (VTCompressionSessionCreate(NULL, (int32_t)width, (int32_t)height, kCMVideoCodecType_H264,
                                   (__bridge CFDictionaryRef)wanted, NULL, NULL, NULL, NULL, &encoder))
      encoder = NULL;
  }
  if (!encoder)
    return NO;
  NSDictionary *properties = @{
    (id)kVTCompressionPropertyKey_RealTime : @YES,
    (id)kVTCompressionPropertyKey_AllowFrameReordering : @NO,
    (id)kVTCompressionPropertyKey_ExpectedFrameRate : @(self.rate),
    (id)kVTCompressionPropertyKey_AverageBitRate : @(self.bits),
    (id)kVTCompressionPropertyKey_MaxFrameDelayCount : @0,
    (id)kVTCompressionPropertyKey_MaxKeyFrameInterval : @(self.rate * 20),
    (id)kVTCompressionPropertyKey_ProfileLevel : (id)kVTProfileLevel_H264_High_AutoLevel,
    (id)kVTCompressionPropertyKey_ColorPrimaries : (id)kCVImageBufferColorPrimaries_ITU_R_709_2,
    (id)kVTCompressionPropertyKey_TransferFunction : (id)kCVImageBufferTransferFunction_ITU_R_709_2,
    (id)kVTCompressionPropertyKey_YCbCrMatrix : (id)kCVImageBufferYCbCrMatrix_ITU_R_709_2
  };
  [properties enumerateKeysAndObjectsUsingBlock:^(id key, id value, BOOL *stop) {
    VTSessionSetProperty(self->encoder, (__bridge CFStringRef)key, (__bridge CFTypeRef)value);
  }];
  VTCompressionSessionPrepareToEncodeFrames(encoder);
  if (turn) {
    CFStringRef by = turn == 1   ? kVTRotation_CW90
                     : turn == 2 ? kVTRotation_180
                                 : kVTRotation_CCW90;
    Display *lit = self.of.lit;
    size_t w = IOSurfaceGetWidth(lit->surface), h = IOSurfaceGetHeight(lit->surface);
    NSDictionary *like = @{
      (id)kCVPixelBufferPixelFormatTypeKey : @(kCVPixelFormatType_32BGRA),
      (id)kCVPixelBufferWidthKey : @(turn % 2 ? h : w),
      (id)kCVPixelBufferHeightKey : @(turn % 2 ? w : h),
      (id)kCVPixelBufferIOSurfacePropertiesKey : @{}
    };
    if (VTPixelRotationSessionCreate(NULL, &turner) ||
        VTSessionSetProperty(turner, kVTPixelRotationPropertyKey_Rotation, by) ||
        CVPixelBufferPoolCreate(NULL, NULL, (__bridge CFDictionaryRef)like, &turned))
      return NO;
  }
  self.key = YES;
  return YES;
}

// The picture as it is now. Whoever is behind gets the next one instead, and
// never one that was encoded already: the later ones are made of it.
- (void)show {
  if (!self.encodes) {
    IOSurfaceRef surface = [self.of surface];
    if (!self.layer || !surface)
      return;
    [CATransaction begin];
    [CATransaction setDisableActions:YES];
    if ((__bridge IOSurfaceRef)self.layer.contents != surface)
      self.layer.contents = (__bridge id)surface;
    else
      [self.layer setContentsChanged];
    [CATransaction commit];
    [CATransaction flush];
    return;
  }
  if (!encoder)
    return;
  if (went - self.heard + (uint64_t)inside >= (uint64_t)MAX(1, self.room)) {
    self.behind = YES;
    return;
  }
  double now = seconds(), wait = self.last + 0.92 / self.rate - now;
  if (wait > 0) {
    if (!self.waits) {
      self.waits = YES;
      dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(wait * NSEC_PER_SEC)), work, ^{
        self.waits = NO;
        [self show];
      });
    }
    return;
  }
  self.behind = NO;
  self.last = now;
  [self encode];
}

- (void)encode {
  IOSurfaceRef surface = [self.of surface];
  CVPixelBufferRef picture = NULL;
  if (!surface || CVPixelBufferCreateWithIOSurface(NULL, surface, NULL, &picture))
    return;
  if (turner) {
    CVPixelBufferRef upright = NULL;
    if (CVPixelBufferPoolCreatePixelBuffer(NULL, turned, &upright) ||
        VTPixelRotationSessionRotateImage(turner, picture, upright)) {
      CVPixelBufferRelease(upright);
      CVPixelBufferRelease(picture);
      return;
    }
    CVPixelBufferRelease(picture);
    picture = upright;
  }
  uint64_t micros = (uint64_t)(seconds() * 1e6);
  uint32_t watch = self.watch;
  NSDictionary *asked = self.key ? @{(id)kVTEncodeFrameOptionKey_ForceKeyFrame : @YES} : nil;
  self.key = NO;
  inside++;
  OSStatus status = VTCompressionSessionEncodeFrameWithOutputHandler(
      encoder, picture, CMTimeMake((int64_t)micros, 1000000), CMTimeMake(1, self.rate),
      (__bridge CFDictionaryRef)asked, NULL,
      ^(OSStatus status, VTEncodeInfoFlags flags, CMSampleBufferRef sample) {
        uint64_t number = self->went + 1;
        NSData *body = status == noErr && sample ? packed(sample, watch, number, micros) : nil;
        if (body) {
          self->went = number;
          frame(2, body);
        }
        self->inside--;
        if (!body)
          dispatch_async(work, ^{
            [self left:!(flags & kVTEncodeInfo_FrameDropped)];
          });
      });
  CVPixelBufferRelease(picture);
  if (status) {
    inside--;
    [self left:YES];
  }
}

// A picture was left out, and what it showed still has to go out: the next is
// made of the one before. After a fault the encoder is made anew.
- (void)left:(BOOL)fault {
  self.behind = YES;
  if (!fault) {
    [self show];
    return;
  }
  __weak Look *mine = self;
  dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 200 * (int64_t)NSEC_PER_MSEC), work, ^{
    if (mine.behind)
      [mine begin];
  });
}

static void add(NSMutableData *data, uint64_t value, int bytes) {
  for (int shift = 8 * (bytes - 1); shift >= 0; shift -= 8) {
    uint8_t byte = (uint8_t)(value >> shift);
    [data appendBytes:&byte length:1];
  }
}

// As the phones have read a Mac's screen since there is that: its number, its
// time, what a decoder needs first where it begins anew, and the picture.
static NSData *packed(CMSampleBufferRef sample, uint32_t watch, uint64_t number, uint64_t micros) {
  CMFormatDescriptionRef format = CMSampleBufferGetFormatDescription(sample);
  CMBlockBufferRef block = CMSampleBufferGetDataBuffer(sample);
  if (!format || !block)
    return nil;
  CFArrayRef told = CMSampleBufferGetSampleAttachmentsArray(sample, false);
  CFDictionaryRef first = told && CFArrayGetCount(told) ? CFArrayGetValueAtIndex(told, 0) : NULL;
  BOOL whole = !(first && CFDictionaryContainsKey(first, kCMSampleAttachmentKey_NotSync) &&
                 CFBooleanGetValue(CFDictionaryGetValue(first, kCMSampleAttachmentKey_NotSync)));
  NSMutableData *setup = [NSMutableData data];
  size_t sets = 0;
  if (whole)
    CMVideoFormatDescriptionGetH264ParameterSetAtIndex(format, 0, NULL, NULL, &sets, NULL);
  for (size_t i = 0; i < sets; i++) {
    const uint8_t *bytes;
    size_t length;
    if (CMVideoFormatDescriptionGetH264ParameterSetAtIndex(format, i, &bytes, &length, NULL, NULL))
      return nil;
    add(setup, length, 2);
    [setup appendBytes:bytes length:length];
  }
  size_t length = CMBlockBufferGetDataLength(block);
  NSMutableData *body = [NSMutableData dataWithCapacity:length + setup.length + 32];
  add(body, watch, 4);
  add(body, 17 + setup.length + length, 4);
  add(body, number, 8);
  add(body, micros, 8);
  add(body, sets, 1);
  [body appendData:setup];
  NSUInteger at = body.length;
  body.length += length;
  if (CMBlockBufferCopyDataBytes(block, 0, length, (uint8_t *)body.mutableBytes + at))
    return nil;
  return body;
}

// Whoever sees them begins anew, with a picture that needs no other.
- (void)whole {
  self.key = YES;
  self.heard = went;
  [self show];
}

- (void)saw:(uint64_t)number room:(int)room bits:(int)bits edge:(int)edge {
  if (number > self.heard && number <= went)
    self.heard = number;
  self.room = room;
  if (bits != self.bits && encoder) {
    self.bits = bits;
    VTSessionSetProperty(encoder, kVTCompressionPropertyKey_AverageBitRate, (__bridge CFTypeRef) @(bits));
  }
  if (edge != self.edge) {
    self.edge = edge;
    [self begin];
    return;
  }
  if (self.behind)
    [self show];
}
@end

@implementation Shown

- (void)dealloc {
  if (map)
    munmap((void *)map, mapped);
}

- (IOSurfaceRef)surface {
  return _lit ? _lit->surface : NULL;
}

static NSArray<NSDictionary *> *panels(id type) {
  // Its displays as Apple's own list of the kinds of devices has them: only
  // there it says how round their corners are.
  NSURL *place = [type valueForKey:@"bundleURL"];
  NSDictionary *whole = [NSDictionary
      dictionaryWithContentsOfURL:[place URLByAppendingPathComponent:@"Contents/Resources/capabilities.plist"]
                            error:nil];
  NSArray *all = whole[@"capabilities"][@"displays"];
  return [all isKindOfClass:NSArray.class] ? all : @[];
}

- (NSString *)find {
  NSError *error = nil;
  id io = [self.simulator io];
  if ([io respondsToSelector:@selector(updateIOPorts)])
    [io updateIOPorts];
  NSArray<NSDictionary *> *known = panels([self.simulator valueForKey:@"deviceType"]);
  NSMutableArray *found = [NSMutableArray array];
  for (id port in [io valueForKey:@"deviceIOPorts"]) {
    if (![[port portIdentifier] isEqual:@"com.apple.framebuffer.display"])
      continue;
    id descriptor = [port descriptor];
    if (![descriptor respondsToSelector:@selector(framebufferSurface)] ||
        ![descriptor respondsToSelector:@selector(registerScreenCallbacksWithUUID:
                                                                     callbackQueue:
                                                                     frameCallback:
                                                           surfacesChangedCallback:
                                                         propertiesChangedCallback:)])
      continue;
    id properties = [descriptor respondsToSelector:@selector(screenProperties)] ? [descriptor screenProperties] : nil;
    if (properties && [properties screenType] != 0)
      continue; // Another screen that would be attached to it.
    IOSurfaceRef surface = [descriptor framebufferSurface];
    if (!surface)
      continue;
    Display *display = [Display new];
    display.descriptor = descriptor;
    display.number = [properties uniqueId];
    display.orientation = [properties uiOrientation];
    [display take:surface];
    display->points = 1;
    size_t w = IOSurfaceGetWidth(surface), h = IOSurfaceGetHeight(surface);
    for (NSDictionary *each in known) {
      if ([each[@"width"] intValue] != (int)w || [each[@"height"] intValue] != (int)h)
        continue;
      double points = display->points = MAX(1, [each[@"scale"] doubleValue]);
      NSArray *names = @[ @"cornerRadiusUL", @"cornerRadiusUR", @"cornerRadiusLR", @"cornerRadiusLL" ];
      for (int i = 0; i < 4; i++)
        display->corners[i] = [each[names[i]] doubleValue] * points;
    }
    [found addObject:display];
  }
  if (!found.count)
    return error.localizedDescription ?: @"Its screen is not there yet.";
  self.displays = found;
  self.lit = found.firstObject;
  if (found.count > 1)
    for (Display *each in found)
      if (each.isLit)
        self.lit = each;
  return nil;
}

- (void)listen {
  __weak Shown *mine = self;
  for (Display *each in self.displays) {
    if (each.heard)
      continue;
    each.heard = [NSUUID UUID];
    __weak Display *display = each;
    [each.descriptor registerScreenCallbacksWithUUID:each.heard
        callbackQueue:work
        frameCallback:^{
          [mine drew:display again:0];
        }
        surfacesChangedCallback:^{
          // Asked for once here: each time is a question to another process.
          Display *it = display;
          IOSurfaceRef now = [it.descriptor framebufferSurface];
          if (!now || now == it->surface)
            return;
          BOOL other = !it->surface || IOSurfaceGetWidth(now) != IOSurfaceGetWidth(it->surface) ||
                       IOSurfaceGetHeight(now) != IOSurfaceGetHeight(it->surface);
          [it take:now];
          if (it == mine.lit && other)
            [mine begin];
          else
            [mine drew:it again:0];
        }
        propertiesChangedCallback:^{
          Display *it = display;
          if (![it.descriptor respondsToSelector:@selector(screenProperties)])
            return;
          uint32_t now = [[it.descriptor screenProperties] uiOrientation];
          if (!now || now == it.orientation)
            return;
          it.orientation = now;
          if (it == mine.lit)
            [mine begin];
        }];
  }
}

- (void)hush {
  for (Display *each in self.displays) {
    if (each.heard && each.descriptor)
      [each.descriptor unregisterScreenCallbacksWithUUID:each.heard];
    each.heard = nil;
  }
}

- (void)begin {
  for (Look *each in self.looks.allValues)
    [each begin];
}

// Whether there is nothing in some of its lines. Of any other picture the
// first one says that it is not so.
static BOOL isBlack(IOSurfaceRef surface) {
  if (IOSurfaceGetBytesPerElement(surface) != 4 || IOSurfaceLock(surface, kIOSurfaceLockReadOnly, NULL))
    return NO;
  size_t w = IOSurfaceGetWidth(surface), h = IOSurfaceGetHeight(surface), line = IOSurfaceGetBytesPerRow(surface);
  const uint8_t *from = IOSurfaceGetBaseAddress(surface);
  BOOL black = YES;
  for (size_t at = 0; black && at < 16; at++) {
    const uint32_t *dots = (const uint32_t *)(const void *)(from + h * (2 * at + 1) / 32 * line);
    for (size_t x = 0; black && x < w; x++)
      black = !(dots[x] & 0xffffff);
  }
  IOSurfaceUnlock(surface, kIOSurfaceLockReadOnly, NULL);
  return black;
}

// It may say that it drew before the picture has changed: then once more a
// moment later, and a last time when all is quiet.
- (void)drew:(Display *)display again:(int)again {
  if (!display || !display->surface || !self.looks.count)
    return;
  uint32_t seed = IOSurfaceGetSeed(display->surface);
  BOOL fresh = seed != display->seed;
  display->seed = seed;
  if (self.displays.count > 1 && display != self.lit && fresh && display.isLit && !self.lit.isLit) {
    self.lit = display;
    [self begin];
  }
  if (display == self.lit && (fresh || !again))
    for (Look *each in self.looks.allValues) {
      each.calm = 0;
      [each show];
    }
  // It has gone black once nothing moves, and is lit with the first picture.
  // Whether it is off is asked by whoever hears this.
  if (self.simulator && display == self.lit && (self.night ? fresh : again >= 5)) {
    BOOL night = isBlack(display->surface);
    if (night != self.night) {
      self.night = night;
      say(@{@"is" : @"night", @"name" : self.name, @"now" : @(night)});
    }
  }
  if (!again)
    self.round++;
  static const int waits[] = {4, 12, 60, 180, 500};
  if (again >= 5)
    return;
  uint64_t round = self.round;
  __weak Shown *mine = self;
  dispatch_after(dispatch_time(DISPATCH_TIME_NOW, waits[again] * (int64_t)NSEC_PER_MSEC), work, ^{
    if (mine.round != round)
      return;
    // Where nothing moves any more its last picture goes twice again: the
    // encoder makes it as sharp as it is then.
    if (again >= 3)
      for (Look *each in mine.looks.allValues)
        if (each.encodes && each.calm++ < 2)
          [each show];
    [mine drew:display again:again + 1];
  });
}

// The emulator has written the next picture. It goes into a surface that
// nobody is looking at.
- (void)fill {
  if (!map || !width || !height)
    return;
  if (self.spare.count < 3) {
    IOSurfaceRef made = IOSurfaceCreate((__bridge CFDictionaryRef) @{
      (id)kIOSurfaceWidth : @(width),
      (id)kIOSurfaceHeight : @(height),
      (id)kIOSurfaceBytesPerElement : @4,
      (id)kIOSurfacePixelFormat : @(kCVPixelFormatType_32BGRA)
    });
    if (!made)
      return;
    IOSurfaceSetValue(made, CFSTR("IOSurfaceColorSpace"), kCGColorSpaceSRGB);
    [self.spare insertObject:CFBridgingRelease(made) atIndex:0];
  }
  id next = self.spare.firstObject;
  [self.spare removeObjectAtIndex:0];
  [self.spare addObject:next];
  IOSurfaceRef surface = (__bridge IOSurfaceRef)next;
  if (IOSurfaceLock(surface, 0, NULL))
    return;
  vImage_Buffer from = {(void *)map, height, width, width * 4};
  vImage_Buffer to = {IOSurfaceGetBaseAddress(surface), height, width, IOSurfaceGetBytesPerRow(surface)};
  static const uint8_t swapped[4] = {2, 1, 0, 3};
  vImagePermuteChannels_ARGB8888(&from, &to, swapped, kvImageNoFlags);
  IOSurfaceUnlock(surface, 0, NULL);
  Display *display = self.lit;
  BOOL first = !display->surface;
  [display take:surface];
  if (first)
    [self begin];
  [self drew:display again:0];
}

- (CGImageRef)image CF_RETURNS_RETAINED {
  Display *lit = self.lit;
  IOSurfaceRef surface = [self surface];
  if (!surface || IOSurfaceLock(surface, kIOSurfaceLockReadOnly, NULL))
    return NULL;
  size_t w = IOSurfaceGetWidth(surface), h = IOSurfaceGetHeight(surface);
  CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
  CGBitmapInfo kind = kCGBitmapByteOrder32Little | (CGBitmapInfo)kCGImageAlphaNoneSkipFirst;
  CGContextRef from = CGBitmapContextCreate(IOSurfaceGetBaseAddress(surface), w, h, 8,
                                            IOSurfaceGetBytesPerRow(surface), space, kind);
  CGImageRef raw = from ? CGBitmapContextCreateImage(from) : NULL;
  IOSurfaceUnlock(surface, kIOSurfaceLockReadOnly, NULL);
  CGContextRelease(from);
  int turn = lit.turn;
  if (raw && turn) {
    size_t tw = turn % 2 ? h : w, th = turn % 2 ? w : h;
    CGContextRef to = CGBitmapContextCreate(NULL, tw, th, 8, 0, space, kind);
    CGContextTranslateCTM(to, tw / 2.0, th / 2.0);
    CGContextRotateCTM(to, -turn * M_PI_2);
    CGContextDrawImage(to, CGRectMake(-(double)w / 2, -(double)h / 2, w, h), raw);
    CGImageRelease(raw);
    raw = CGBitmapContextCreateImage(to);
    CGContextRelease(to);
  }
  CGColorSpaceRelease(space);
  return raw;
}
@end

// Finds what is shown of a device, or begins with it.
static Shown *showing(NSString *name, NSString **why) {
  Shown *found = shown[name];
  if (found)
    return found;
  id simulator = device(name);
  if (!simulator) {
    *why = @"No such device.";
    return nil;
  }
  found = [Shown new];
  found.name = name;
  found.simulator = simulator;
  found.looks = [NSMutableDictionary dictionary];
  *why = [found find];
  if (*why)
    return nil;
  shown[name] = found;
  return found;
}
static void leave(Shown *it) {
  if (it.looks.count || !it.simulator)
    return;
  [it hush];
  [shown removeObjectForKey:it.name];
}

static void watch(NSDictionary *asked) {
  uint32_t number = [asked[@"watch"] unsignedIntValue];
  NSString *why = nil;
  Shown *it = showing(asked[@"name"], &why);
  if (!it) {
    say(@{@"is" : @"ended", @"watch" : @(number), @"why" : why ?: @"No such device.", @"soon" : @YES});
    return;
  }
  Look *look = it.looks[@(number)] ?: [Look new];
  look.watch = number;
  look.of = it;
  look.encodes = ![asked[@"as"] isEqual:@"layer"];
  look.edge = MIN(4096, MAX(160, [asked[@"edge"] intValue] ?: 1600));
  look.rate = MIN(120, MAX(5, [asked[@"rate"] intValue] ?: 60));
  look.bits = MIN(60000000, MAX(200000, [asked[@"bits"] intValue] ?: 6000000));
  look.room = 1;
  it.looks[@(number)] = look;
  [it listen];
  [look begin];
  // It may stand still, and be off, since before anybody looked.
  [it drew:it.lit again:3];
}

static Look *look(uint32_t number) {
  for (Shown *each in shown.allValues) {
    Look *found = each.looks[@(number)];
    if (found)
      return found;
  }
  return nil;
}

static void unwatch(uint32_t number) {
  for (Shown *each in shown.allValues)
    if (each.looks[@(number)]) {
      each.looks[@(number)].of = nil;
      [each.looks removeObjectForKey:@(number)];
      leave(each);
    }
}

// An emulator's pictures, in a file that it writes them into.
static void mapped(NSDictionary *asked) {
  NSString *name = asked[@"name"];
  size_t w = [asked[@"width"] unsignedIntValue], h = [asked[@"height"] unsignedIntValue];
  Shown *it = shown[name];
  if (!it) {
    it = [Shown new];
    it.name = name;
    it.looks = [NSMutableDictionary dictionary];
    Display *display = [Display new];
    display.orientation = 1;
    display.number = @"";
    it.displays = @[ display ];
    it.lit = display;
    shown[name] = it;
  }
  if (it->map)
    munmap((void *)it->map, it->mapped);
  it->map = NULL;
  int file = open([asked[@"path"] fileSystemRepresentation], O_RDONLY);
  struct stat told;
  if (file >= 0 && !fstat(file, &told) && w && h && (size_t)told.st_size >= w * h * 4) {
    void *at = mmap(NULL, (size_t)told.st_size, PROT_READ, MAP_SHARED, file, 0);
    if (at != MAP_FAILED) {
      it->map = at;
      it->mapped = (size_t)told.st_size;
    }
  }
  if (file >= 0)
    close(file);
  if (it->width != w || it->height != h) {
    it->width = w;
    it->height = h;
    it.spare = [NSMutableArray array];
    [it.lit take:NULL];
  }
  NSArray *corners = asked[@"corners"];
  BOOL other = NO;
  for (int i = 0; i < 4; i++) {
    double corner = i < (int)corners.count ? [corners[i] doubleValue] : 0;
    other |= it.lit->corners[i] != corner;
    it.lit->corners[i] = corner;
  }
  // They come a moment after its first picture, which was told without them.
  if (other && it.lit->surface)
    for (Look *look in it.looks.allValues)
      [look begin];
}

static void list(void) {
  NSMutableArray *all = [NSMutableArray array];
  for (id each in [devices valueForKey:@"devices"]) {
    @try {
      id type = [each valueForKey:@"deviceType"], runtime = [each valueForKey:@"runtime"];
      NSArray<NSDictionary *> *screens = [panels(type)
          filteredArrayUsingPredicate:[NSPredicate predicateWithBlock:^(NSDictionary *one, NSDictionary *b) {
            return [one[@"displayType"] isEqual:@"integrated"];
          }]];
      NSDate *last = [each valueForKey:@"lastUsedAt"];
      NSDictionary *screen = screens.firstObject;
      [all addObject:@{
        @"id" : [[each valueForKey:@"UDID"] UUIDString],
        @"name" : [each valueForKey:@"name"] ?: @"",
        @"state" : [each valueForKey:@"state"],
        @"able" : truth(type && runtime && [[each valueForKey:@"available"] boolValue]),
        @"type" : [each valueForKey:@"deviceTypeIdentifier"] ?: @"",
        @"model" : [type valueForKey:@"name"] ?: @"",
        @"family" : [type valueForKey:@"productFamily"] ?: @"",
        @"runtime" : [each valueForKey:@"runtimeIdentifier"] ?: @"",
        @"system" : [runtime valueForKey:@"name"] ?: @"",
        @"last" : @(last ? (long long)last.timeIntervalSince1970 : 0),
        @"width" : screen[@"width"] ?: @0,
        @"height" : screen[@"height"] ?: @0,
        @"scale" : screen[@"scale"] ?: @1,
        @"folds" : truth(screens.count > 1)
      }];
    } @catch (NSException *thrown) {
      // One that is being made, or taken away, at this moment.
    }
  }
  say(@{@"is" : @"devices", @"devices" : all});
}

static void changed(void) {
  // They come in groups: the list is told once for each.
  static BOOL soon;
  if (soon)
    return;
  soon = YES;
  dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 60 * (int64_t)NSEC_PER_MSEC), work, ^{
    soon = NO;
    for (Shown *each in shown.allValues) {
      if (!each.simulator || [[each.simulator valueForKey:@"state"] intValue] == 3)
        continue;
      if ([[each.simulator valueForKey:@"state"] intValue] == 2)
        continue; // It begins: its screen shows how far it is.
      for (Look *look in each.looks.allValues)
        say(@{@"is" : @"ended", @"watch" : @(look.watch), @"why" : @"It was shut down.", @"off" : @YES});
      [each.looks removeAllObjects];
      leave(each);
    }
    list();
  });
}

// How it is held, as Simulator's own menu says it: 1 upright, 2 on its head,
// 3 and 4 on a side.
static NSString *turn(id simulator, uint32_t to) {
  NSError *error = nil;
  mach_port_t port = [simulator lookup:@"PurpleWorkspacePort" error:&error];
  if (!port)
    return error.localizedDescription ?: @"It cannot be turned now.";
  struct {
    mach_msg_header_t header;
    uint8_t body[108 - sizeof(mach_msg_header_t)];
  } message = {0};
  message.header.msgh_bits = MACH_MSGH_BITS(MACH_MSG_TYPE_COPY_SEND, 0);
  message.header.msgh_size = 108;
  message.header.msgh_remote_port = port;
  message.header.msgh_id = 0x7b;
  uint8_t *whole = (uint8_t *)&message;
  *(uint32_t *)(whole + 0x18) = 50 | 0x20000;
  *(uint32_t *)(whole + 0x48) = 4;
  *(uint32_t *)(whole + 0x4c) = to;
  kern_return_t sent = mach_msg(&message.header, MACH_SEND_MSG | MACH_SEND_TIMEOUT, 108, 0,
                                MACH_PORT_NULL, 1000, MACH_PORT_NULL);
  return sent ? @"It cannot be turned now." : nil;
}

// What is on the screen, in words and places: Apple's own translator asks the
// simulator what a screen reader would.
@interface Reader : NSObject
@property(nonatomic, strong) NSMutableDictionary<NSString *, id> *asked;
@property(nonatomic, strong) id translator;
@property(nonatomic, strong) dispatch_queue_t answers;
@end
@implementation Reader
+ (instancetype)one {
  static Reader *reader;
  static dispatch_once_t once;
  dispatch_once(&once, ^{
    dlopen("/System/Library/PrivateFrameworks/AccessibilityPlatformTranslation.framework/"
           "AccessibilityPlatformTranslation",
           RTLD_NOW);
    id translator = [NSClassFromString(@"AXPTranslator") sharedInstance];
    if (!translator)
      return;
    reader = [Reader new];
    reader.asked = [NSMutableDictionary dictionary];
    reader.answers = dispatch_queue_create("moonship.read", DISPATCH_QUEUE_CONCURRENT);
    reader.translator = translator;
    [translator setValue:reader forKey:@"bridgeTokenDelegate"];
    [translator setValue:@YES forKey:@"supportsDelegateTokens"];
    [translator setValue:@YES forKey:@"accessibilityEnabled"];
  });
  return reader;
}
- (id)accessibilityTranslationDelegateBridgeCallbackWithToken:(NSString *)token {
  return ^id(id request) {
    id simulator;
    @synchronized(self.asked) {
      simulator = self.asked[token];
    }
    id nothing = [NSClassFromString(@"AXPTranslatorResponse") emptyResponse];
    if (!simulator || !request)
      return nothing;
    __block id told = nil;
    dispatch_semaphore_t done = dispatch_semaphore_create(0);
    [simulator sendAccessibilityRequestAsync:request
                             completionQueue:self.answers
                           completionHandler:^(id response) {
                             told = response;
                             dispatch_semaphore_signal(done);
                           }];
    if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 4 * NSEC_PER_SEC)))
      return nothing;
    return told ?: nothing;
  };
}
- (CGRect)accessibilityTranslationConvertPlatformFrameToSystem:(CGRect)rect withToken:(NSString *)token {
  return rect;
}
- (id)accessibilityTranslationRootParentWithToken:(NSString *)token {
  return nil;
}

static NSString *words(id value) {
  if ([value isKindOfClass:NSAttributedString.class])
    value = [value string];
  if ([value isKindOfClass:NSNumber.class])
    value = [value stringValue];
  return [value isKindOfClass:NSString.class] ? value : @"";
}

- (void)read:(id)element
        depth:(int)depth
        token:(NSString *)token
         into:(NSMutableArray *)all
         seen:(NSMutableSet *)seen {
  if (all.count >= 600 || depth > 60)
    return;
  id translation = [element valueForKey:@"translation"];
  [translation setValue:token forKey:@"bridgeDelegateToken"];
  [seen addObject:named(translation)];
  NSAccessibilityElement *it = element;
  CGRect at = it.accessibilityFrame;
  NSString *role = words(it.accessibilityRole), *label = words(it.accessibilityLabel),
           *value = words(it.accessibilityValue), *name = words(it.accessibilityIdentifier);
  if ([role hasPrefix:@"AX"])
    role = [role substringFromIndex:2];
  NSMutableDictionary *told = [@{
    @"role" : role,
    @"x" : @(at.origin.x),
    @"y" : @(at.origin.y),
    @"width" : @(at.size.width),
    @"height" : @(at.size.height),
    @"depth" : @(depth),
    @"same" : named(translation)
  } mutableCopy];
  if (label.length)
    told[@"label"] = label;
  if (value.length)
    told[@"value"] = value;
  if (name.length)
    told[@"id"] = name;
  if (!it.accessibilityEnabled)
    told[@"off"] = @YES;
  [all addObject:told];
  for (id child in it.accessibilityChildren)
    if (![seen containsObject:named([child valueForKey:@"translation"])])
      [self read:child depth:depth + 1 token:token into:all seen:seen];
}

static NSString *named(id translation) {
  return [NSString stringWithFormat:@"%@ %@", [translation valueForKey:@"pid"], [translation valueForKey:@"objectID"]];
}

// Whether something small enough to be pressed is known at a place.
static BOOL known(NSArray<NSDictionary *> *all, double x, double y, double most) {
  for (NSDictionary *each in all) {
    double left = [each[@"x"] doubleValue], top = [each[@"y"] doubleValue],
           w = [each[@"width"] doubleValue], h = [each[@"height"] doubleValue];
    if (x >= left && x < left + w && y >= top && y < top + h && w * h < most && (each[@"label"] || each[@"value"]))
      return YES;
  }
  return NO;
}

// What a simulator shows, on a display of so many points.
- (NSArray *)elements:(id)simulator within:(CGSize)size turn:(int)turn folds:(BOOL)folds {
  NSString *token = NSUUID.UUID.UUIDString;
  @synchronized(self.asked) {
    self.asked[token] = simulator;
  }
  @try {
    // A system that was never asked before gets ready for it first.
    id front = nil;
    for (int again = 0; again < 8 && !front; again++) {
      if (again)
        usleep(250000);
      front = [self.translator frontmostApplicationWithDisplayId:0 bridgeDelegateToken:token];
    }
    if (!front)
      return nil;
    [front setValue:token forKey:@"bridgeDelegateToken"];
    id root = [self.translator macPlatformElementFromTranslation:front];
    if (!root)
      return nil;
    // An app says where its things are as one looks at it. The home screen,
    // which turns itself, says it as the display lies in the device.
    char path[4 * MAXPATHLEN] = "";
    proc_pidpath([[front valueForKey:@"pid"] intValue], path, sizeof path);
    BOOL home = strstr(path, "/SpringBoard.app/") != NULL, lying = turn && home;
    if (turn % 2 && !lying)
      size = CGSizeMake(size.height, size.width);
    NSMutableArray *all = [NSMutableArray array];
    NSMutableSet *seen = [NSMutableSet set];
    [self read:root depth:0 token:token into:all seen:seen];
    if (folds && home) {
      // That of a foldable tells what is on its other display as
      // well: what is not found at its own place is not in sight.
      NSIndexSet *here = [all indexesOfObjectsPassingTest:^BOOL(NSDictionary *each, NSUInteger i, BOOL *stop) {
        CGPoint middle = CGPointMake([each[@"x"] doubleValue] + [each[@"width"] doubleValue] / 2,
                                     [each[@"y"] doubleValue] + [each[@"height"] doubleValue] / 2);
        id under = [self.translator objectAtPoint:middle displayId:0 bridgeDelegateToken:token];
        return i == 0 || (under && [named(under) isEqual:each[@"same"]]);
      }];
      [all setArray:[all objectsAtIndexes:here]];
    }
    // A notice that has come lies over the app, which does not know of it.
    for (int i = 0; i < 2; i++) {
      id over = [self.translator objectAtPoint:CGPointMake(size.width / 2, i ? 104 : 72)
                                     displayId:0
                           bridgeDelegateToken:token];
      if (!over || [seen containsObject:named(over)])
        continue;
      [over setValue:token forKey:@"bridgeDelegateToken"];
      id element = [self.translator macPlatformElementFromTranslation:over];
      if (element)
        [self read:element depth:1 token:token into:all seen:seen];
    }
    // Some views say nothing of what they hold. What is under a point says it
    // itself, so the screen is felt where nothing is known yet.
    double until = seconds() + 2;
    int nothing = 0;
    for (double y = 22; y < size.height && seconds() < until && nothing < 24; y += 34)
      for (double x = 22; x < size.width && seconds() < until && nothing < 24; x += 44) {
        if (known(all, x, y, size.width * size.height * 0.12))
          continue;
        id under = [self.translator objectAtPoint:CGPointMake(x, y) displayId:0 bridgeDelegateToken:token];
        nothing = under ? 0 : nothing + 1;
        if (!under || [seen containsObject:named(under)])
          continue;
        [under setValue:token forKey:@"bridgeDelegateToken"];
        id element = [self.translator macPlatformElementFromTranslation:under];
        if (element)
          [self read:element depth:1 token:token into:all seen:seen];
      }
    for (NSMutableDictionary *each in all) {
      [each removeObjectForKey:@"same"];
      if (!lying)
        continue;
      double x = [each[@"x"] doubleValue], y = [each[@"y"] doubleValue], w = [each[@"width"] doubleValue],
             h = [each[@"height"] doubleValue];
      each[@"x"] = @(turn == 1 ? size.height - y - h : turn == 2 ? size.width - x - w : y);
      each[@"y"] = @(turn == 1 ? x : turn == 2 ? size.height - y - h : size.width - x - w);
      each[@"width"] = @(turn % 2 ? h : w);
      each[@"height"] = @(turn % 2 ? w : h);
    }
    return all;
  } @catch (NSException *thrown) {
    return nil;
  } @finally {
    @synchronized(self.asked) {
      [self.asked removeObjectForKey:token];
    }
  }
}
@end

static void picture(NSDictionary *asked) {
  NSString *why = nil;
  Shown *it = showing(asked[@"name"], &why);
  CGImageRef image = [it image];
  if (it)
    leave(it);
  if (!image) {
    failed(asked, why ?: @"It shows nothing yet.");
    return;
  }
  size_t w = CGImageGetWidth(image), h = CGImageGetHeight(image);
  // As large as was asked for, or one pixel for each of its points.
  int edge = [asked[@"points"] boolValue] ? (int)lround(MAX(w, h) / it.lit->points) : [asked[@"edge"] intValue];
  double scale = edge > 0 ? MIN(1, (double)edge / MAX(w, h)) : 1;
  dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
    BOOL jpeg = [asked[@"type"] isEqual:@"jpeg"];
    NSURL *place = [NSURL fileURLWithPath:asked[@"path"]];
    CGImageDestinationRef file = CGImageDestinationCreateWithURL(
        (__bridge CFURLRef)place, jpeg ? CFSTR("public.jpeg") : CFSTR("public.png"), 1, NULL);
    BOOL done = NO;
    if (file) {
      NSMutableDictionary *how = [@{(id)kCGImageDestinationLossyCompressionQuality : @0.8} mutableCopy];
      if (scale < 1)
        how[(id)kCGImageDestinationImageMaxPixelSize] = @(edge);
      CGImageDestinationAddImage(file, image, (__bridge CFDictionaryRef)how);
      done = CGImageDestinationFinalize(file);
      CFRelease(file);
    }
    CGImageRelease(image);
    if (done)
      answer(asked, @{@"width" : @(lround(w * scale)), @"height" : @(lround(h * scale))});
    else
      failed(asked, @"The picture cannot be written there.");
  });
}

// Where touches go, for whoever sends some and looks at no picture.
static void about(NSDictionary *asked) {
  NSString *why = nil;
  Shown *it = showing(asked[@"name"], &why);
  Display *lit = it.lit;
  if (!lit || !lit->surface) {
    failed(asked, why ?: @"It shows nothing yet.");
    return;
  }
  answer(asked, @{
    @"display" : lit.number ?: @"",
    @"quarter" : @(lit.turn),
    @"points" : upright(lit)
  });
  leave(it);
}

static void elements(NSDictionary *asked) {
  NSString *why = nil;
  Shown *it = showing(asked[@"name"], &why);
  if (!it || !it.simulator) {
    failed(asked, why ?: @"No such device.");
    return;
  }
  Display *lit = it.lit;
  double w = IOSurfaceGetWidth(lit->surface) / lit->points, h = IOSurfaceGetHeight(lit->surface) / lit->points;
  int turn = lit.turn;
  BOOL folds = it.displays.count > 1;
  id simulator = it.simulator;
  leave(it);
  // Beside all else, one after the other: it takes its time.
  static dispatch_queue_t reading;
  if (!reading)
    reading = dispatch_queue_create("moonship.elements", DISPATCH_QUEUE_SERIAL);
  dispatch_async(reading, ^{
    NSArray *all = [Reader.one elements:simulator within:CGSizeMake(w, h) turn:turn folds:folds];
    if (!all) {
      failed(asked, @"It does not say what is on its screen.");
      return;
    }
    answer(asked, @{@"elements" : all, @"width" : @(turn % 2 ? h : w), @"height" : @(turn % 2 ? w : h)});
  });
}

// The part that runs inside a simulator lies within this program, and goes
// into a file for `simctl spawn`.
static void guest(NSDictionary *asked) {
  unsigned long length = 0;
  NSString *which = [asked[@"of"] isEqual:@"watch"] ? @"__watch" : @"__phone";
  const uint8_t *bytes = getsectiondata(&_mh_execute_header, "__GUEST", which.UTF8String, &length);
  NSData *whole = bytes ? [NSData dataWithBytesNoCopy:(void *)bytes length:length freeWhenDone:NO] : nil;
  NSString *path = asked[@"path"];
  if (!whole || ![whole writeToFile:path atomically:YES] || chmod(path.fileSystemRepresentation, 0700))
    failed(asked, @"The part for the simulator cannot be written.");
  else
    answer(asked, @{});
}

static void hear(NSDictionary *asked) {
  NSString *what = asked[@"do"];
  id simulator = asked[@"name"] ? device(asked[@"name"]) : nil;
  if ([what isEqual:@"list"]) {
    list();
  } else if ([what isEqual:@"watch"]) {
    watch(asked);
  } else if ([what isEqual:@"unwatch"]) {
    unwatch([asked[@"watch"] unsignedIntValue]);
  } else if ([what isEqual:@"map"]) {
    mapped(asked);
  } else if ([what isEqual:@"unmap"]) {
    [shown removeObjectForKey:asked[@"name"]];
  } else if ([what isEqual:@"picture"]) {
    picture(asked);
  } else if ([what isEqual:@"about"]) {
    about(asked);
  } else if ([what isEqual:@"guest"]) {
    guest(asked);
  } else if ([what isEqual:@"turn"]) {
    NSString *why = simulator ? turn(simulator, [asked[@"to"] unsignedIntValue]) : @"No such device.";
    why ? failed(asked, why) : answer(asked, @{});
  } else if ([what isEqual:@"memory"]) {
    if ([simulator respondsToSelector:@selector(simulateMemoryWarning)])
      [simulator simulateMemoryWarning];
    answer(asked, @{});
  } else if ([what isEqual:@"keyboard"]) {
    // Without one the system shows its own on the screen.
    NSError *error = nil;
    BOOL done = [simulator respondsToSelector:@selector(setHardwareKeyboardEnabled:keyboardType:error:)] &&
                [simulator setHardwareKeyboardEnabled:[asked[@"on"] boolValue] keyboardType:0 error:&error];
    done ? answer(asked, @{}) : failed(asked, error.localizedDescription ?: @"Its keyboard cannot be changed.");
  } else if ([what isEqual:@"elements"]) {
    elements(asked);
  } else {
    failed(asked, @"This helper does not know that.");
  }
}

static void line(const char *said) {
  @autoreleasepool {
    @try {
      if (*said == '{') {
        NSDictionary *asked = [NSJSONSerialization JSONObjectWithData:[NSData dataWithBytes:said
                                                                                     length:strlen(said)]
                                                              options:0
                                                                error:nil];
        if ([asked isKindOfClass:NSDictionary.class])
          hear(asked);
        return;
      }
      unsigned number;
      unsigned long long seen;
      int room, bits, edge;
      if (sscanf(said, "saw %u %llu %d %d %d", &number, &seen, &room, &bits, &edge) == 5) {
        [look(number) saw:seen room:room bits:bits edge:edge];
      } else if (sscanf(said, "whole %u", &number) == 1) {
        [look(number) whole];
      } else if (!strncmp(said, "drew ", 5)) {
        [(Shown *)shown[@(said + 5)] fill];
      }
    } @catch (NSException *thrown) {
      fprintf(stderr, "moonship-simulator: %s\n", thrown.reason.UTF8String);
    }
  }
}

int main(int count, char **words) {
  @autoreleasepool {
    work = dispatch_queue_create("moonship.devices", DISPATCH_QUEUE_SERIAL);
    out = dispatch_queue_create("moonship.out", DISPATCH_QUEUE_SERIAL);
    shown = [NSMutableDictionary dictionary];
    NSString *folder = count > 1 ? @(words[1]) : @"";
    dispatch_async(work, ^{
      NSString *why = nil;
      if (folder.length) {
        NSError *error = nil;
        dlopen("/Library/Developer/PrivateFrameworks/CoreSimulator.framework/CoreSimulator", RTLD_NOW);
        @try {
          id context = [NSClassFromString(@"SimServiceContext") sharedServiceContextForDeveloperDir:folder
                                                                                              error:&error];
          devices = [context defaultDeviceSetWithError:&error];
          [devices registerNotificationHandlerOnQueue:work
                                              handler:^(NSDictionary *told) {
                                                changed();
                                              }];
        } @catch (NSException *thrown) {
          why = thrown.reason;
        }
        if (!devices)
          why = why ?: error.localizedDescription ?: @"Xcode’s simulators are not there.";
      }
      say(@{
        @"is" : @"hello",
        @"layers" : truth(CGSMainConnectionID() != 0),
        @"simulators" : truth(devices != nil),
        @"why" : why ?: @""
      });
      if (devices)
        list();
    });
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INTERACTIVE, 0), ^{
      char *said = NULL;
      size_t room = 0;
      ssize_t length;
      while ((length = getline(&said, &room, stdin)) > 0) {
        if (said[length - 1] == '\n')
          said[length - 1] = 0;
        char *mine = strdup(said);
        dispatch_async(work, ^{
          line(mine);
          free(mine);
        });
      }
      dispatch_async(work, ^{
        for (Shown *each in shown.allValues)
          [each hush];
        _exit(0);
      });
    });
    // What the simulators and the window server send waits on the main loop.
    CFRunLoopRun();
    dispatch_main();
  }
}
