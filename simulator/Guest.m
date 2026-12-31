// The part of moonship-simulator that runs inside a simulator (docs/adr/0090).
// `simctl spawn` begins it there. To the simulated system it is a touch
// screen for each display, a keyboard and the buttons at the side, as a real
// device has them, so nothing has to be said to any app. One line on its
// standard input is one event:
//
//   screen SCREEN               a display that touches will come for
//   touch SCREEN FINGER PHASE X Y [FINGER PHASE X Y]…   0 down, 1 moved, 2 up,
//                               3 down as it comes in over the edge;
//                               0..1 from the top left; one number more at
//                               the end: so many milliseconds ago
//   key USAGE DOWN              one key of a keyboard, by its number in USB HID
//   text WORDS                  any text, whatever the keyboard is set to
//   press PAGE USAGE DOWN       a button
//   hinge DEGREES               how far a foldable is open
//   pose 1..4                   how a foldable is held
//   set NAME VALUE              one of the settings below
//   get                         says all of them
//
// It answers in lines of JSON, and ends with its standard input.
//
// What the system takes for a device, what a foldable is sent, how its hinge is
// heard and the names of the settings are adapted from serve-sim, Copyright 2026
// Evan Bacon, Apache License 2.0. Changed for Moonship: see NOTICES.txt beside
// this.
#import <Foundation/Foundation.h>
#import <dlfcn.h>
#import <mach/mach_time.h>
#import <notify.h>
#import <objc/message.h>
#import <objc/runtime.h>

#define SEND(type, ...) ((type(*)(id, SEL, ##__VA_ARGS__))objc_msgSend)
#define FINGERS 10

typedef CFTypeRef Event;
static Event (*keyboardEvent)(CFAllocatorRef, uint64_t, uint32_t, uint32_t, Boolean, uint32_t);
static Event (*unicodeEvent)(CFAllocatorRef, uint64_t, const UniChar *, CFIndex, uint32_t, double,
                             uint32_t);
static Event (*handEvent)(CFAllocatorRef, uint64_t, uint32_t, uint32_t, uint32_t, uint32_t,
                          uint32_t, double, double, double, double, double, Boolean, Boolean,
                          uint32_t);
static Event (*fingerEvent)(CFAllocatorRef, uint64_t, uint32_t, uint32_t, uint32_t, double, double,
                            double, double, double, Boolean, Boolean, uint32_t);
static Event (*vendorEvent)(CFAllocatorRef, uint64_t, uint32_t, uint32_t, uint32_t, const void *,
                            CFIndex, uint32_t);
static void (*appendEvent)(Event, Event, uint32_t);
static void (*setInteger)(Event, uint32_t, CFIndex);

static void say(NSDictionary *told) {
  NSData *line = [NSJSONSerialization dataWithJSONObject:told options:0 error:nil];
  fwrite(line.bytes, 1, line.length, stdout);
  fputc('\n', stdout);
  fflush(stdout);
}

// What the simulated system asks of a device.
@interface Part : NSObject
@property(nonatomic, strong) NSDictionary *properties;
@property(nonatomic, strong) id service;
@end

@implementation Part
- (id)propertyForKey:(NSString *)key forService:(id)service {
  return self.properties[key];
}
- (BOOL)setProperty:(id)value forKey:(NSString *)key forService:(id)service {
  return YES;
}
- (id)copyEventMatching:(id)matching forService:(id)service {
  return nil;
}
- (BOOL)setOutputEvent:(id)event forService:(id)service {
  return YES;
}
- (void)notification:(uint32_t)type withProperty:(id)property forService:(id)service {
}

+ (instancetype)page:(uint32_t)page usage:(uint32_t)usage with:(NSDictionary *)more {
  Class kind = NSClassFromString(@"HIDVirtualEventService");
  if (!kind)
    return nil;
  Part *part = [Part new];
  NSMutableDictionary *told = [@{
    @"PrimaryUsagePage" : @(page),
    @"PrimaryUsage" : @(usage),
    @"DeviceUsagePairs" : @[ @{@"DeviceUsagePage" : @(page), @"DeviceUsage" : @(usage)} ],
    @"Transport" : @"Virtual",
    @"Product" : @"Moonship",
    @"Built-In" : @NO,
    @"VendorID" : @0,
    @"ProductID" : @0,
    @"VersionNumber" : @0,
    @"ReportInterval" : @8000
  } mutableCopy];
  [told addEntriesFromDictionary:more];
  part.properties = told;
  part.service = [[kind alloc] init];
  SEND(void, id)(part.service, sel_registerName("setDelegate:"), part);
  SEND(void, id)
  (part.service, sel_registerName("setDispatchQueue:"),
   dispatch_queue_create("moonship.part", DISPATCH_QUEUE_SERIAL));
  SEND(void)(part.service, sel_registerName("activate"));
  return SEND(uint64_t)(part.service, sel_registerName("serviceID")) ? part : nil;
}

- (void)post:(Event)event {
  if (!event)
    return;
  SEND(BOOL, id)(self.service, sel_registerName("dispatchEvent:"), (__bridge id)event);
  CFRelease(event);
}

- (void)end {
  // One that is only let go ends this program with an error of its own.
  SEND(void)(self.service, sel_registerName("cancel"));
}
@end

typedef struct {
  BOOL down, over;
  double x, y;
} Finger;

@interface Screen : NSObject {
@public
  Finger fingers[FINGERS];
  uint64_t last;
}
@property(nonatomic, strong) Part *part;
@end
@implementation Screen
@end

// A real touch screen marks each touch that came in over its edge
// (kIOHIDDigitizerEventFromEdgeTip): without that a swipe from there is for
// the app alone, and never goes home, to the other apps or to what is above.
enum { OVER_THE_EDGE = 1 << 11 };

static NSMutableDictionary<NSString *, Screen *> *screens;
static Part *keyboard, *buttons, *hinge;

static Screen *screen(NSString *name) {
  Screen *found = screens[name];
  if (!found) {
    // The display's own number, as the system's own touch screen has it: a
    // touch goes where that one is.
    found = [Screen new];
    found.part = [Part page:0xd usage:4 with:@{
      @"Built-In" : @YES,
      @"DisplayIntegrated" : @YES,
      @"displayUUID" : name
    }];
    if (!found.part)
      return nil;
    screens[name] = found;
    usleep(300000); // The system looks for what is new, and hears it then.
  }
  return found;
}

// All fingers that are on the glass go in one event, as from a real screen.
static void touch(NSArray<NSString *> *words) {
  Screen *on = words.count >= 6 ? screen(words[1]) : nil;
  if (!on)
    return;
  uint32_t masks[FINGERS] = {0};
  BOOL in[FINGERS], any = NO;
  for (int i = 0; i < FINGERS; i++)
    in[i] = on->fingers[i].down;
  for (NSUInteger at = 2; at + 3 < words.count; at += 4) {
    int which = words[at].intValue, phase = words[at + 1].intValue;
    if (which < 0 || which >= FINGERS)
      continue;
    Finger *finger = &on->fingers[which];
    if (phase == 0 || phase == 3)
      finger->over = phase == 3;
    else if (!finger->down)
      continue;
    finger->x = MIN(1, MAX(0, words[at + 2].doubleValue));
    finger->y = MIN(1, MAX(0, words[at + 3].doubleValue));
    finger->down = phase != 2;
    masks[which] |= phase == 1 ? 4 : 3; // It moved, or it came or went.
    if (finger->over)
      masks[which] |= OVER_THE_EDGE;
    in[which] = YES;
  }
  uint32_t mask = 0;
  for (int i = 0; i < FINGERS; i++) {
    mask |= masks[i] & 7;
    any |= on->fingers[i].down;
  }
  if (!mask)
    return;
  uint64_t now = mach_absolute_time();
  if ((words.count - 2) % 4 == 1) {
    // As it was done, and not as the line brought it: by these times the
    // system knows how quick a finger is.
    static mach_timebase_info_data_t tick;
    if (!tick.numer)
      mach_timebase_info(&tick);
    now -= (uint64_t)(MIN(500, MAX(0, words.lastObject.doubleValue)) * 1e6 * tick.denom / tick.numer);
  }
  now = on->last = MAX(now, on->last + 1);
  Event hand = handEvent(NULL, now, 3, 0, 0, mask, 0, 0, 0, 0, 0, 0, any, any, 0);
  setInteger(hand, 0xb0019, 1); // It is of the screen itself,
  setInteger(hand, 4, 1);       // and built in.
  for (int i = 0; i < FINGERS; i++) {
    if (!in[i])
      continue;
    Finger finger = on->fingers[i];
    Event one = fingerEvent(NULL, now, i + 1, i + 2, masks[i], finger.x, finger.y, 0, 0, 0,
                            finger.down, finger.down, 0);
    setInteger(one, 0xb0019, 1);
    setInteger(one, 4, 1);
    appendEvent(hand, one, 0);
    CFRelease(one);
  }
  [on.part post:hand];
}

static void key(uint32_t usage, BOOL down) {
  [keyboard post:keyboardEvent(NULL, mach_absolute_time(), 7, usage, down, 0)];
}

static void type(NSString *text) {
  NSUInteger at = 0;
  while (at < text.length) {
    NSRange part = [text rangeOfComposedCharacterSequencesForRange:NSMakeRange(at, MIN(text.length - at, 256))];
    UniChar units[part.length];
    [text getCharacters:units range:part];
    [keyboard post:unicodeEvent(NULL, mach_absolute_time(), units, part.length * 2, 1, 1.0, 0)];
    at = NSMaxRange(part);
  }
}

// What Apple's own window sends a foldable, a dictionary as OSSerializeBinary
// packs it: a value for its hinge, or a word for how it is held.
static void put(NSMutableData *data, uint32_t count, uint8_t kind) {
  uint8_t bytes[] = {count & 255, (count >> 8) & 255, (count >> 16) & 255, kind};
  [data appendBytes:bytes length:4];
}
static void word(NSMutableData *data, const char *text, BOOL isKey, BOOL last) {
  size_t length = strlen(text) + (isKey ? 1 : 0);
  put(data, (uint32_t)length, (isKey ? 8 : 9) | (last ? 0x80 : 0));
  [data appendBytes:text length:length];
  while (data.length % 4)
    [data appendBytes:"" length:1];
}
static void fold(const char *source, const char *kind, const double *degrees, const char *pose) {
  if (!hinge) {
    hinge = [Part page:0xff61 usage:0x5b with:@{@"Transport" : @"CoreDevice"}];
    usleep(300000);
  }
  NSMutableData *data = [NSMutableData data];
  put(data, 0xd3, 0);
  put(data, 4, 0x81);
  word(data, "provider", YES, NO);
  word(data, "com.apple.Virtualization.VirtualMachines", NO, NO);
  word(data, "source", YES, NO);
  word(data, source, NO, NO);
  word(data, "type", YES, NO);
  word(data, kind, NO, NO);
  word(data, "value", YES, NO);
  if (degrees) {
    put(data, 0x3f, 0x84);
    [data appendBytes:degrees length:sizeof *degrees];
  } else {
    word(data, pose, NO, YES);
  }
  [hinge post:vendorEvent(NULL, mach_absolute_time(), 0xff61, 0x5b, 0, data.bytes, data.length, 0)];
}

// The settings that `simctl ui` does not know. The setters of the system
// itself also tell the apps that are open.
static const struct {
  const char *name, *getter, *setter;
} settings[] = {
    {"motion", "_AXSReduceMotionEnabled", "_AXSSetReduceMotionEnabled"},
    {"transparency", "_AXSEnhanceBackgroundContrastEnabled",
     "_AXSSetEnhanceBackgroundContrastEnabled"},
    {"bold", "_AXSEnhanceTextLegibilityEnabled", "_AXSSetEnhanceTextLegibilityEnabled"},
    {"shapes", "_AXSButtonShapesEnabled", "_AXSSetButtonShapesEnabled"},
    {"voiceover", "_AXSVoiceOverTouchEnabled", "_AXSVoiceOverTouchSetEnabled"},
};
static const char *slow = "com.apple.UIKit.SimulatorSlowMotionAnimationState";

static void set(const char *name, BOOL on) {
  if (!strcmp(name, "slow")) {
    int token;
    if (notify_register_check(slow, &token) == NOTIFY_STATUS_OK) {
      notify_set_state(token, on);
      notify_post(slow);
      notify_cancel(token);
    }
    return;
  }
  void *library = dlopen("/usr/lib/libAccessibility.dylib", RTLD_NOW);
  for (size_t i = 0; library && i < sizeof settings / sizeof *settings; i++) {
    void (*setter)(int) = strcmp(settings[i].name, name) ? NULL : dlsym(library, settings[i].setter);
    if (setter)
      setter(on);
  }
}

static void get(void) {
  NSMutableDictionary *told = [@{@"is" : @"settings"} mutableCopy];
  void *library = dlopen("/usr/lib/libAccessibility.dylib", RTLD_NOW);
  for (size_t i = 0; library && i < sizeof settings / sizeof *settings; i++) {
    int (*getter)(void) = dlsym(library, settings[i].getter);
    if (getter)
      told[@(settings[i].name)] = getter() ? @YES : @NO;
  }
  int token;
  uint64_t state = 0;
  if (notify_register_check(slow, &token) == NOTIFY_STATUS_OK) {
    notify_get_state(token, &state);
    notify_cancel(token);
  }
  told[@"slow"] = state ? @YES : @NO;
  say(told);
}

// How far it is open, as its apps are told it: also what others changed.
static void watchHinge(void) {
  dlopen("/System/Library/Frameworks/CoreMotion.framework/CoreMotion", RTLD_NOW);
  Class kind = NSClassFromString(@"CMAngleManager");
  if (!kind || ![kind respondsToSelector:sel_registerName("isAvailable")] ||
      !SEND(BOOL)((id)kind, sel_registerName("isAvailable")))
    return;
  static id manager;
  manager = [kind new];
  if (![manager respondsToSelector:sel_registerName("startAngleUpdatesToQueue:handler:")])
    return;
  NSOperationQueue *queue = [NSOperationQueue new];
  queue.maxConcurrentOperationCount = 1;
  __block int last = -1;
  SEND(void, id, id)
  (manager, sel_registerName("startAngleUpdatesToQueue:handler:"), queue, ^(id sample) {
    int now = (int)lround(SEND(float)(sample, sel_registerName("angleDegrees")));
    if (now == last || now < 0 || now > 180)
      return;
    last = now;
    say(@{@"is" : @"hinge", @"degrees" : @(now)});
  });
}

static void hear(char *line) {
  line[strcspn(line, "\n")] = 0;
  if (!strncmp(line, "text ", 5)) {
    type(@(line + 5) ?: @"");
    return;
  }
  NSArray<NSString *> *words = [@(line) componentsSeparatedByString:@" "];
  NSString *verb = words.firstObject;
  NSUInteger count = words.count;
  if ([verb isEqual:@"touch"]) {
    touch(words);
  } else if ([verb isEqual:@"screen"] && count == 2) {
    screen(words[1]);
  } else if ([verb isEqual:@"key"] && count == 3) {
    key(words[1].intValue, words[2].boolValue);
  } else if ([verb isEqual:@"press"] && count == 4) {
    [buttons post:keyboardEvent(NULL, mach_absolute_time(), words[1].intValue, words[2].intValue,
                                words[3].boolValue, 0)];
  } else if ([verb isEqual:@"hinge"] && count == 2) {
    double degrees = MIN(180, MAX(0, words[1].doubleValue));
    fold("hinge-slider-control", "range", &degrees, NULL);
  } else if ([verb isEqual:@"pose"] && count == 2) {
    static const char *names[] = {"portrait", "pud", "landscape-left", "landscape-right"};
    int pose = words[1].intValue;
    if (pose >= 1 && pose <= 4)
      fold("orientation-picker-control", "enum", NULL, names[pose - 1]);
  } else if ([verb isEqual:@"set"] && count == 3) {
    set(words[1].UTF8String, words[2].boolValue);
    get();
  } else if ([verb isEqual:@"get"]) {
    get();
  }
}

int main(void) {
  @autoreleasepool {
    dlopen("/System/Library/PrivateFrameworks/HID.framework/HID", RTLD_NOW);
    void *io = dlopen("/System/Library/Frameworks/IOKit.framework/IOKit", RTLD_NOW);
    keyboardEvent = dlsym(io, "IOHIDEventCreateKeyboardEvent");
    unicodeEvent = dlsym(io, "IOHIDEventCreateUnicodeEvent");
    handEvent = dlsym(io, "IOHIDEventCreateDigitizerEvent");
    fingerEvent = dlsym(io, "IOHIDEventCreateDigitizerFingerEvent");
    vendorEvent = dlsym(io, "IOHIDEventCreateVendorDefinedEvent");
    appendEvent = dlsym(io, "IOHIDEventAppendEvent");
    setInteger = dlsym(io, "IOHIDEventSetIntegerValue");
    screens = [NSMutableDictionary dictionary];
    if (keyboardEvent && unicodeEvent && handEvent && fingerEvent && vendorEvent && appendEvent &&
        setInteger)
      buttons = [Part page:0xb usage:1 with:@{@"Built-In" : @YES, @"Authenticated" : @YES}];
    keyboard = [Part page:1 usage:6 with:@{}];
    if (!buttons || !keyboard) {
      say(@{@"is" : @"failed", @"why" : @"This version of the system takes no touches from outside."});
      return 1;
    }
    usleep(300000);
    watchHinge();
    say(@{@"is" : @"ready"});
    char *line = NULL;
    size_t room = 0;
    while (getline(&line, &room, stdin) > 0) {
      @autoreleasepool {
        hear(line);
      }
    }
    for (Screen *each in screens.allValues)
      [each.part end];
    [keyboard end];
    [buttons end];
    [hinge end];
    usleep(50000);
    _exit(0);
  }
}
