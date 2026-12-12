// Both the preview and the export draw the same vector paths in image
// coordinates. Resizing the panel never moves a mark relative to the page.
#import "Capture.h"

@interface Markup : NSView
@property(nonatomic, strong) NSImage *image;
@property(nonatomic, strong) NSMutableArray<NSMutableArray<NSValue *> *> *strokes;
@property(nonatomic, strong) NSMutableArray<NSNumber *> *tools;
@property(nonatomic, strong) NSSegmentedControl *tool;
@property(nonatomic, strong) NSButton *undo;
@property(nonatomic) BOOL drawing;
- (NSData *)png;
- (NSArray *)regions;
@end

@implementation Markup
- (BOOL)isFlipped {
  return YES;
}
- (BOOL)acceptsFirstMouse:(NSEvent *)event {
  return YES;
}
- (NSRect)area {
  NSSize size = self.image.size;
  CGFloat scale = MIN(NSWidth(self.bounds) / size.width, NSHeight(self.bounds) / size.height);
  size = NSMakeSize(size.width * scale, size.height * scale);
  return NSMakeRect(NSMidX(self.bounds) - size.width / 2, NSMidY(self.bounds) - size.height / 2,
                    size.width, size.height);
}
- (void)resetCursorRects {
  [self addCursorRect:self.area cursor:NSCursor.crosshairCursor];
}
- (NSPoint)position:(NSEvent *)e {
  NSRect r = self.area;
  NSPoint p = [self convertPoint:e.locationInWindow fromView:nil];
  CGFloat factor = self.image.size.width / NSWidth(r);
  return NSMakePoint(MAX(0, MIN(NSWidth(r), p.x - r.origin.x)) * factor,
                     MAX(0, MIN(NSHeight(r), p.y - r.origin.y)) * factor);
}
- (void)mouseDown:(NSEvent *)e {
  if (!NSPointInRect([self convertPoint:e.locationInWindow fromView:nil], self.area) ||
      self.strokes.count >= 100)
    return;
  self.drawing = YES;
  [self.strokes
      addObject:[NSMutableArray arrayWithObject:[NSValue valueWithPoint:[self position:e]]]];
  [self.tools addObject:@(self.tool.selectedSegment)];
  self.undo.enabled = YES;
  self.needsDisplay = YES;
}
- (void)mouseDragged:(NSEvent *)e {
  if (!self.drawing)
    return;
  NSMutableArray *points = self.strokes.lastObject;
  NSInteger tool = self.tools.lastObject.integerValue;
  NSValue *point = [NSValue valueWithPoint:[self position:e]];
  if (tool == 3)
    points[0] = point;
  else if (tool != 2 && points.count > 1)
    points[1] = point;
  else if (points.count < 4096)
    [points addObject:point];
  self.needsDisplay = YES;
}
- (void)mouseUp:(NSEvent *)e {
  if (!self.drawing)
    return;
  [self mouseDragged:e];
  self.drawing = NO;
  NSPoint a = self.strokes.lastObject.firstObject.pointValue;
  NSPoint b = self.strokes.lastObject.lastObject.pointValue;
  if (self.tools.lastObject.integerValue < 2 && hypot(a.x - b.x, a.y - b.y) < 3)
    self.tools[self.tools.count - 1] = @3; // A click always pins a location.
}
- (void)undoMark:(id)sender {
  self.drawing = NO;
  [self.strokes removeLastObject];
  [self.tools removeLastObject];
  self.undo.enabled = self.strokes.count > 0;
  self.needsDisplay = YES;
}
- (NSArray *)regions {
  NSMutableArray *list = [NSMutableArray array];
  NSInteger pin = 0;
  for (NSUInteger i = 0; i < self.strokes.count; i++) {
    NSArray<NSValue *> *points = self.strokes[i];
    NSPoint a = points.firstObject.pointValue;
    CGFloat x = a.x, y = a.y, right = x, bottom = y;
    for (NSValue *value in points) {
      NSPoint p = value.pointValue;
      x = MIN(x, p.x);
      y = MIN(y, p.y);
      right = MAX(right, p.x);
      bottom = MAX(bottom, p.y);
    }
    int tool = self.tools[i].intValue;
    NSMutableDictionary *entry = [@{
      @"shape" : @[ @"box", @"arrow", @"pen", @"pin" ][tool],
      @"x" : @(x),
      @"y" : @(y),
      @"width" : @(right - x),
      @"height" : @(bottom - y)
    } mutableCopy];
    if (tool == 3)
      entry[@"number"] = @(++pin);
    if (tool == 1) {
      NSPoint tip = points.lastObject.pointValue;
      entry[@"tip"] = @[ @(tip.x), @(tip.y) ];
    }
    [list addObject:entry];
  }
  return list;
}
- (void)paint {
  NSSize size = self.image.size;
  NSRect bounds = NSMakeRect(0, 0, size.width, size.height);
  [NSBezierPath clipRect:bounds];
  [self.image drawInRect:bounds
                fromRect:NSZeroRect
               operation:NSCompositingOperationCopy
                fraction:1
          respectFlipped:YES
                   hints:nil];
  CGFloat unit = MAX(1, MAX(size.width, size.height) / 950);
  NSColor *red = [NSColor colorWithSRGBRed:0.9 green:0.08 blue:0.19 alpha:1];
  NSInteger pin = 0;
  for (NSUInteger i = 0; i < self.strokes.count; i++) {
    NSArray<NSValue *> *points = self.strokes[i];
    NSPoint a = points.firstObject.pointValue, b = points.lastObject.pointValue;
    NSInteger tool = self.tools[i].integerValue;
    NSBezierPath *path = [NSBezierPath bezierPath];
    if (tool == 3) {
      NSRect rect = NSMakeRect(a.x - 12 * unit, a.y - 12 * unit, 24 * unit, 24 * unit);
      path = [NSBezierPath bezierPathWithOvalInRect:rect];
      path.lineWidth = 3 * unit;
      [NSColor.whiteColor setStroke];
      [path stroke];
      [red setFill];
      [path fill];
      NSString *label = [NSString stringWithFormat:@"%ld", ++pin];
      NSDictionary *attrs = @{
        NSFontAttributeName : [NSFont boldSystemFontOfSize:12 * unit],
        NSForegroundColorAttributeName : NSColor.whiteColor
      };
      NSSize s = [label sizeWithAttributes:attrs];
      [label drawAtPoint:NSMakePoint(a.x - s.width / 2, a.y - s.height / 2) withAttributes:attrs];
      continue;
    }
    if (tool == 0) {
      NSRect box = NSMakeRect(MIN(a.x, b.x), MIN(a.y, b.y), fabs(a.x - b.x), fabs(a.y - b.y));
      path = [NSBezierPath bezierPathWithRoundedRect:box xRadius:3 * unit yRadius:3 * unit];
    } else {
      [path moveToPoint:a];
      for (NSValue *value in points)
        [path lineToPoint:value.pointValue];
      if (tool == 1) {
        CGFloat angle = atan2(b.y - a.y, b.x - a.x),
                len = MIN(hypot(b.y - a.y, b.x - a.x) * 0.45, 16 * unit);
        for (int dir = -1; dir <= 1; dir += 2) {
          [path moveToPoint:b];
          [path lineToPoint:NSMakePoint(b.x - len * cos(angle + dir * 0.48),
                                        b.y - len * sin(angle + dir * 0.48))];
        }
      }
    }
    path.lineCapStyle = NSLineCapStyleRound;
    path.lineJoinStyle = NSLineJoinStyleRound;
    path.lineWidth = 5 * unit;
    [[NSColor.whiteColor colorWithAlphaComponent:0.86] setStroke];
    [path stroke];
    path.lineWidth = 3 * unit;
    [red setStroke];
    [path stroke];
  }
}
- (void)drawRect:(NSRect)dirty {
  [NSColor.underPageBackgroundColor setFill];
  NSRectFill(self.bounds);
  NSRect r = self.area;
  NSAffineTransform *t = [NSAffineTransform transform];
  [t translateXBy:r.origin.x yBy:r.origin.y];
  [t scaleBy:NSWidth(r) / self.image.size.width];
  [t concat];
  [self paint];
}
- (NSData *)png {
  NSSize size = self.image.size;
  NSBitmapImageRep *rep = [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL
                                                                  pixelsWide:size.width
                                                                  pixelsHigh:size.height
                                                               bitsPerSample:8
                                                             samplesPerPixel:4
                                                                    hasAlpha:YES
                                                                    isPlanar:NO
                                                              colorSpaceName:NSDeviceRGBColorSpace
                                                                 bytesPerRow:0
                                                                bitsPerPixel:0];
  if (!rep)
    return nil;
  [NSGraphicsContext saveGraphicsState];
  NSGraphicsContext *context = [NSGraphicsContext graphicsContextWithBitmapImageRep:rep];
  NSGraphicsContext.currentContext =
      [NSGraphicsContext graphicsContextWithCGContext:context.CGContext flipped:YES];
  NSAffineTransform *t = [NSAffineTransform transform];
  [t translateXBy:0 yBy:size.height];
  [t scaleXBy:1 yBy:-1];
  [t concat];
  [self paint];
  [NSGraphicsContext restoreGraphicsState];
  return [rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
}
@end

// The main app maps Command-W to Close Terminal. A capture never
// forwards that command to the Terminal behind it.
@interface ReviewPanel : NSPanel
@end
@implementation ReviewPanel
- (BOOL)performKeyEquivalent:(NSEvent *)event {
  NSEventModifierFlags flags =
      event.modifierFlags & (NSEventModifierFlagCommand | NSEventModifierFlagShift |
                             NSEventModifierFlagControl | NSEventModifierFlagOption);
  if ((flags == NSEventModifierFlagCommand &&
       [event.charactersIgnoringModifiers.lowercaseString isEqual:@"w"]) ||
      (flags == 0 && event.keyCode == 53)) {
    [self performClose:nil];
    return YES;
  }
  return [super performKeyEquivalent:event];
}
- (void)cancelOperation:(id)sender {
  [self performClose:nil];
}
@end

@interface Review ()
@property(nonatomic, weak) Capture *capture;
@property(nonatomic, strong) NSPanel *panel;
@property(nonatomic, strong) Markup *canvas;
@property(nonatomic, strong) NSView *preview;
@property(nonatomic, strong) id<MoonshipVideo> video;
@property(nonatomic, strong) NSData *data;
@property(nonatomic, strong) NSTextField *status;
@property(nonatomic, strong) NSTextView *note;
@property(nonatomic, strong) NSButton *share, *prompt, *unshare, *discard;
@end

@implementation Review
- (NSButton *)button:(NSString *)title x:(CGFloat)x y:(CGFloat)y w:(CGFloat)w action:(SEL)selector {
  NSButton *b = [NSButton buttonWithTitle:title target:self action:selector];
  b.frame = NSMakeRect(x, y, w, 32);
  [self.panel.contentView addSubview:b];
  return b;
}
- (instancetype)initWithCapture:(Capture *)capture
                           data:(NSData *)data
                          video:(id<MoonshipVideo>)video {
  if (!(self = [super init]))
    return nil;
  self.capture = capture;
  self.data = data;
  self.video = video;
  self.panel =
      [[ReviewPanel alloc] initWithContentRect:NSMakeRect(0, 0, 820, 606)
                                     styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable |
                                               NSWindowStyleMaskResizable
                                       backing:NSBackingStoreBuffered
                                         defer:NO];
  if (browserTesting()) {
    self.panel.alphaValue = 0;
    self.panel.ignoresMouseEvents = YES;
  }
  self.panel.delegate = self;
  self.panel.releasedWhenClosed = NO;
  self.panel.hidesOnDeactivate = NO;
  self.panel.contentMinSize = NSMakeSize(705, 402);
  self.panel.title = video ? @"Review Recording" : @"Mark Up Screenshot";
  NSView *view = self.panel.contentView;
  CGFloat bottom = capture.page.owner && !capture.page.paused ? 135 : 85;
  NSRect frame = NSMakeRect(0, bottom, 820, (video ? 606 : 559) - bottom);
  NSView *preview;
  if (video) {
    preview = [video preview:frame];
  } else {
    self.canvas = [[Markup alloc] initWithFrame:frame];
    self.canvas.strokes = [NSMutableArray array];
    self.canvas.tools = [NSMutableArray array];
    self.canvas.image = [[NSImage alloc] initWithData:data];
    NSImageRep *rep = self.canvas.image.representations.firstObject;
    self.canvas.image.size = NSMakeSize(rep.pixelsWide, rep.pixelsHigh);
    self.canvas.accessibilityLabel =
        @"Annotation canvas. Click to pin a point or drag to mark a region.";
    preview = self.canvas;
    NSSegmentedControl *tool =
        [NSSegmentedControl segmentedControlWithLabels:@[ @"Box", @"Arrow", @"Pen", @"Pin" ]
                                          trackingMode:NSSegmentSwitchTrackingSelectOne
                                                target:nil
                                                action:nil];
    tool.frame = NSMakeRect(13, 568, 296, 29);
    tool.selectedSegment = 0;
    tool.autoresizingMask = NSViewMinYMargin;
    tool.accessibilityLabel = @"Drawing tool";
    [view addSubview:tool];
    self.canvas.tool = tool;
    NSButton *undo = [self button:@"Undo" x:318 y:566 w:70 action:@selector(undoMark:)];
    undo.target = self.canvas;
    undo.enabled = NO;
    undo.keyEquivalent = @"z";
    undo.autoresizingMask = NSViewMinYMargin;
    self.canvas.undo = undo;
    NSTextField *hint = [NSTextField labelWithString:@"Drag to draw  ·  Click to place a pin"];
    hint.textColor = NSColor.secondaryLabelColor;
    hint.font = [NSFont systemFontOfSize:12];
    hint.alignment = NSTextAlignmentRight;
    hint.frame = NSMakeRect(402, 573, 400, 17);
    hint.autoresizingMask = NSViewMinYMargin | NSViewWidthSizable;
    [view addSubview:hint];
  }
  self.preview = preview;
  preview.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
  [view addSubview:preview];
  self.status = [NSTextField labelWithString:@""];
  self.status.frame = NSMakeRect(18, 104, 784, 19);
  self.status.font = [NSFont systemFontOfSize:12 weight:NSFontWeightMedium];
  self.status.autoresizingMask = NSViewWidthSizable;
  [view addSubview:self.status];
  NSScrollView *scroll = [NSTextView scrollableTextView];
  scroll.frame = NSMakeRect(16, 50, 788, 48);
  scroll.borderType = NSBezelBorder;
  scroll.autoresizingMask = NSViewWidthSizable;
  self.note = (NSTextView *)scroll.documentView;
  self.note.textContainerInset = NSMakeSize(5, 4);
  self.note.richText = NO;
  self.note.font = [NSFont systemFontOfSize:13];
  self.note.allowsUndo = YES;
  self.note.accessibilityLabel = @"Note for the agent";
  [view addSubview:scroll];
  self.discard = [self button:@"Discard" x:12 y:10 w:86 action:@selector(discard:)];
  [self button:@"Save…" x:100 y:10 w:80 action:@selector(save:)].keyEquivalent = @"s";
  if (!video)
    [self button:@"Copy Image" x:182 y:10 w:110 action:@selector(copyImage:)];
  self.unshare = [self button:@"Revoke" x:426 y:10 w:92 action:@selector(revoke:)];
  self.prompt = [self button:@"Copy Request" x:520 y:10 w:126 action:@selector(copyRequest:)];
  self.share = [self button:@"Share with Agent" x:648 y:10 w:160 action:@selector(share:)];
  for (NSButton *button in @[ self.share, self.unshare, self.prompt ])
    button.autoresizingMask = NSViewMinXMargin;
  self.share.bezelColor = NSColor.controlAccentColor;
  self.prompt.toolTip = @"Copy a request for the agent. Nothing is sent to the Terminal.";
  [self update];
  return self;
}
- (void)update {
  Page *page = self.capture.page;
  BOOL shared = self.capture.feedback != nil;
  BOOL available = page.owner && !page.paused;
  self.share.hidden = !available;
  self.share.title = shared ? @"Update Share" : @"Share with Agent";
  self.prompt.hidden = self.unshare.hidden = !shared || !available;
  self.note.enclosingScrollView.hidden = !available;
  NSRect frame = self.preview.frame;
  CGFloat bottom = available ? 135 : 85;
  frame.size.height = NSMaxY(frame) - bottom;
  frame.origin.y = bottom;
  self.preview.frame = frame;
  self.status.stringValue =
      available
          ? [NSString
                stringWithFormat:
                    shared
                        ? @"Shared with Terminal %u  ·  Update to include your latest edits"
                        : @"Private draft  ·  Share the capture and optional note with Terminal %u",
                    page.owner]
          : @"Private capture  ·  Save locally or close this window to keep the draft on this tab";
  self.status.textColor = shared ? NSColor.controlAccentColor : NSColor.secondaryLabelColor;
  self.status.frame =
      NSMakeRect(18, available ? 104 : 63, NSWidth(self.panel.contentView.bounds) - 36, 19);
  self.discard.title = shared ? @"Done" : @"Discard";
  self.discard.toolTip =
      shared ? @"Keep the shared version and close the editor. Revoke removes agent access."
             : @"Delete this draft";
}
- (void)show {
  NSWindow *owner = self.capture.page.nativeWindow;
  if (!owner.parentWindow)
    return;
  [self update];
  if (!self.panel.parentWindow) {
    NSRect bounds = owner.parentWindow.frame;
    NSRect frame = self.panel.frame;
    frame.origin =
        NSMakePoint(NSMidX(bounds) - NSWidth(frame) / 2, NSMidY(bounds) - NSHeight(frame) / 2);
    [self.panel setFrame:[self.panel constrainFrameRect:frame toScreen:owner.screen] display:NO];
    [owner addChildWindow:self.panel ordered:NSWindowAbove];
  }
  if (browserTesting()) {
    [self.panel orderFront:nil];
  } else {
    [self.panel makeKeyAndOrderFront:nil];
  }
}
- (void)hide {
  [self.video pause];
  [self.panel.parentWindow removeChildWindow:self.panel];
  [self.panel orderOut:nil];
}
- (BOOL)windowShouldClose:(NSWindow *)window {
  [self hide];
  return NO;
}
- (void)discard:(id)sender {
  [self.capture perform:@"discard"];
}
- (NSData *)attachment {
  NSData *data = self.canvas.strokes.count ? self.canvas.png : self.data;
  if (!data.length || data.length > 32 * 1024 * 1024) {
    self.status.stringValue = @"Could not export this capture. Try a smaller viewport.";
    return nil;
  }
  return data;
}
- (void)copyImage:(id)sender {
  NSData *data = self.attachment;
  if (!data)
    return;
  [NSPasteboard.generalPasteboard clearContents];
  [NSPasteboard.generalPasteboard setData:data forType:NSPasteboardTypePNG];
  self.status.stringValue = @"Image copied";
}
- (void)copyRequest:(id)sender {
  int page = self.capture.page.number;
  NSString *prompt = [NSString
      stringWithFormat:@"Review my shared %@ and note using `moonship browser feedback %d`, then "
                       @"fetch the attachment with `moonship browser attachment %d %@ "
                       @"./moonship-%@.%@`. Check the live page before making changes.",
                       self.capture.feedback[@"kind"], page, page, self.capture.feedback[@"id"],
                       self.capture.feedback[@"id"], self.capture.feedback[@"kind"]];
  [NSPasteboard.generalPasteboard clearContents];
  [NSPasteboard.generalPasteboard setString:prompt forType:NSPasteboardTypeString];
  self.status.stringValue = @"Request copied  ·  Paste it into your agent conversation";
}
- (void)save:(id)sender {
  NSData *data = self.attachment;
  if (!data)
    return;
  NSSavePanel *save = NSSavePanel.savePanel;
  save.nameFieldStringValue = self.video ? @"Moonship.mp4" : @"Moonship.png";
  [save beginSheetModalForWindow:self.panel
               completionHandler:^(NSModalResponse answer) {
                 if (answer == NSModalResponseOK) {
                   NSError *error;
                   self.status.stringValue = [data writeToURL:save.URL
                                                      options:NSDataWritingAtomic
                                                        error:&error]
                                                 ? @"Capture saved"
                                                 : error.localizedDescription;
                 }
               }];
}
- (void)share:(id)sender {
  if (self.note.string.length > 8192) {
    self.status.stringValue = @"Shorten the note to 8,192 characters or fewer.";
    return;
  }
  NSData *data = self.attachment;
  if (!data)
    return;
  NSMutableDictionary *details =
      [@{@"kind" : self.video ? @"mp4" : @"png", @"note" : self.note.string.copy} mutableCopy];
  if (!self.video) {
    details[@"width"] = @(self.canvas.image.size.width);
    details[@"height"] = @(self.canvas.image.size.height);
    details[@"regions"] = self.canvas.regions;
  }
  [self.capture publish:data details:details];
}
- (void)revoke:(id)sender {
  [self.capture perform:@"unshare"];
}
- (BOOL)testClick:(NSString *)action {
  if (!self.panel.isVisible)
    return NO;
  NSInteger tool = [@[ @"box", @"arrow", @"pen", @"pin" ] indexOfObject:action];
  if (tool != NSNotFound && self.canvas) {
    self.canvas.tool.selectedSegment = tool;
    NSRect area = self.canvas.area;
    for (NSNumber *event in @[
           @(NSEventTypeLeftMouseDown), @(NSEventTypeLeftMouseDragged), @(NSEventTypeLeftMouseUp)
         ]) {
      CGFloat fraction = event.integerValue == NSEventTypeLeftMouseDown ? 0.1 : 0.6;
      NSPoint p = NSMakePoint(area.origin.x + fraction * area.size.width,
                              area.origin.y + fraction * area.size.height);
      NSEvent *e = [NSEvent mouseEventWithType:event.integerValue
                                      location:[self.canvas convertPoint:p toView:nil]
                                 modifierFlags:0
                                     timestamp:NSProcessInfo.processInfo.systemUptime
                                  windowNumber:self.panel.windowNumber
                                       context:nil
                                   eventNumber:2
                                    clickCount:1
                                      pressure:1];
      [self.panel sendEvent:e];
    }
    return YES;
  }
  if ([action isEqual:@"dismiss"] || [action isEqual:@"close"]) {
    BOOL escape = [action isEqual:@"dismiss"];
    NSString *key = escape ? @"\033" : @"w";
    NSEvent *event = [NSEvent keyEventWithType:NSEventTypeKeyDown
                                      location:NSZeroPoint
                                 modifierFlags:escape ? 0 : NSEventModifierFlagCommand
                                     timestamp:NSProcessInfo.processInfo.systemUptime
                                  windowNumber:self.panel.windowNumber
                                       context:nil
                                    characters:key
                   charactersIgnoringModifiers:key
                                     isARepeat:NO
                                       keyCode:escape ? 53 : 13];
    return [self.panel performKeyEquivalent:event] && !self.panel.visible;
  }
  if ([action isEqual:@"undo"] && self.canvas) {
    [self.canvas.undo performClick:nil];
    return YES;
  }
  NSButton *button =
      @{@"share" : self.share, @"discard" : self.discard, @"revoke" : self.unshare}[action];
  if (!button || button.hidden)
    return NO;
  if (button == self.share)
    self.note.string = @"Gönder düğmesini kontrol et 🌙";
  [button performClick:nil];
  return YES;
}
@end
