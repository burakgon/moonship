// Both the preview and the export draw the same vector paths in image
// coordinates. Resizing the panel never moves a mark relative to the page.
#import "Capture.h"
#import "Markup.h"

@interface Markup : NSView
@property(nonatomic, strong) NSImage *image;
@property(nonatomic, strong) NSMutableArray<NSMutableArray<NSValue *> *> *strokes;
@property(nonatomic, strong) NSMutableArray<NSNumber *> *tools;
@property(nonatomic, strong) NSSegmentedControl *tool;
@property(nonatomic, strong) NSButton *undo, *redo;
@property(nonatomic, strong) NSTextField *hint;
@property(nonatomic, weak) Review *review;
// Only this prefix is visible. A new mark discards the redo suffix.
@property(nonatomic) NSUInteger applied, published;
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
- (BOOL)acceptsFirstResponder {
  return YES;
}
- (void)refresh {
  self.undo.enabled = !self.drawing && self.applied > 0;
  self.redo.enabled = !self.drawing && self.applied < self.strokes.count;
  if (self.tool.selectedSegment < 0 || self.tool.selectedSegment >= MarkCount)
    self.tool.selectedSegment = MarkBox;
  self.hint.stringValue = self.applied >= 100 ? @"100 marks · Undo to add more"
                                              : @(markHints[self.tool.selectedSegment]);
  self.needsDisplay = YES;
}
- (void)chooseTool:(id)sender {
  [self.window makeFirstResponder:self];
  [self refresh];
}
- (void)mouseDown:(NSEvent *)e {
  if (!NSPointInRect([self convertPoint:e.locationInWindow fromView:nil], self.area) ||
      self.applied >= 100 || self.tool.selectedSegment < 0 ||
      self.tool.selectedSegment >= MarkCount)
    return;
  [self.window makeFirstResponder:self];
  NSRange future = NSMakeRange(self.applied, self.strokes.count - self.applied);
  if (self.published > self.applied)
    self.published = NSNotFound;
  [self.strokes removeObjectsInRange:future];
  [self.tools removeObjectsInRange:future];
  self.drawing = YES;
  [self.strokes
      addObject:[NSMutableArray arrayWithObject:[NSValue valueWithPoint:[self position:e]]]];
  [self.tools addObject:@(self.tool.selectedSegment)];
  self.applied++;
  [self.review update];
  [self refresh];
}
- (void)mouseDragged:(NSEvent *)e {
  if (!self.drawing)
    return;
  NSMutableArray *points = self.strokes.lastObject;
  NSInteger tool = self.tools.lastObject.integerValue;
  NSValue *point = [NSValue valueWithPoint:[self position:e]];
  if (tool == MarkPin)
    points[0] = point;
  else if (tool != MarkPen && points.count > 1)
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
  NSInteger tool = self.tools.lastObject.integerValue;
  if ((tool == MarkBox || tool == MarkArrow) && hypot(a.x - b.x, a.y - b.y) < 3)
    self.tools[self.applied - 1] = @(MarkPin);
  [self refresh];
}
- (void)interrupt {
  // Keep the final visible geometry, especially a cover, on focus loss.
  self.drawing = NO;
  [self refresh];
}
- (void)undoMark:(id)sender {
  if (!self.drawing && self.applied) {
    self.applied--;
    [self.review update];
    [self chooseTool:nil];
  }
}
- (void)redoMark:(id)sender {
  if (!self.drawing && self.applied < self.strokes.count) {
    self.applied++;
    [self.review update];
    [self chooseTool:nil];
  }
}
- (NSArray *)regions {
  NSMutableArray *list = [NSMutableArray array];
  NSInteger pin = 0;
  for (NSUInteger i = 0; i < self.applied; i++) {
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
    if (tool == MarkCover) {
      NSSize size = self.image.size;
      CoveredArea area = coveredArea(x, y, right, bottom, size.width, size.height);
      x = area.x;
      y = area.y;
      right = x + area.width;
      bottom = y + area.height;
    }
    NSMutableDictionary *entry = [@{
      @"shape" : @(markNames[tool]),
      @"x" : @(x),
      @"y" : @(y),
      @"width" : @(right - x),
      @"height" : @(bottom - y)
    } mutableCopy];
    if (tool == MarkPin)
      entry[@"number"] = @(++pin);
    if (tool == MarkArrow) {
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
  for (NSUInteger i = 0; i < self.applied; i++) {
    NSArray<NSValue *> *points = self.strokes[i];
    NSPoint a = points.firstObject.pointValue, b = points.lastObject.pointValue;
    NSInteger tool = self.tools[i].integerValue;
    if (tool == MarkCover) {
      CoveredArea area = coveredArea(a.x, a.y, b.x, b.y, size.width, size.height);
      [NSColor.blackColor setFill];
      NSRectFill(NSMakeRect(area.x, area.y, area.width, area.height));
      continue;
    }
    NSBezierPath *path = [NSBezierPath bezierPath];
    if (tool == MarkPin) {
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
    if (tool == MarkBox) {
      NSRect box = NSMakeRect(MIN(a.x, b.x), MIN(a.y, b.y), fabs(a.x - b.x), fabs(a.y - b.y));
      path = [NSBezierPath bezierPathWithRoundedRect:box xRadius:3 * unit yRadius:3 * unit];
    } else {
      [path moveToPoint:a];
      for (NSValue *value in points)
        [path lineToPoint:value.pointValue];
      if (tool == MarkArrow) {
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
  NSGraphicsContext *context = [NSGraphicsContext graphicsContextWithBitmapImageRep:rep];
  if (!context.CGContext)
    return nil;
  NSGraphicsContext *flipped = [NSGraphicsContext graphicsContextWithCGContext:context.CGContext
                                                                       flipped:YES];
  if (!flipped)
    return nil;
  [NSGraphicsContext saveGraphicsState];
  NSGraphicsContext.currentContext = flipped;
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
@property(nonatomic, weak) Markup *canvas;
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
  if (self.canvas && ![self.firstResponder isKindOfClass:NSTextView.class] &&
      (flags & ~NSEventModifierFlagShift) == NSEventModifierFlagCommand &&
      [event.charactersIgnoringModifiers.lowercaseString isEqual:@"z"]) {
    if (flags & NSEventModifierFlagShift)
      [self.canvas redoMark:nil];
    else
      [self.canvas undoMark:nil];
    return YES;
  }
  return [super performKeyEquivalent:event];
}
- (void)cancelOperation:(id)sender {
  [self performClose:nil];
}
@end

@interface Review () <NSTextViewDelegate>
@property(nonatomic, weak) Capture *capture;
@property(nonatomic, strong) ReviewPanel *panel;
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
  CGFloat bottom = 135;
  NSRect frame = NSMakeRect(0, bottom, 820, (video ? 606 : 559) - bottom);
  NSView *preview;
  if (video) {
    preview = [video preview:frame];
  } else {
    self.canvas = [[Markup alloc] initWithFrame:frame];
    self.panel.canvas = self.canvas;
    self.canvas.review = self;
    self.canvas.strokes = [NSMutableArray array];
    self.canvas.tools = [NSMutableArray array];
    self.canvas.image = [[NSImage alloc] initWithData:data];
    NSImageRep *rep = self.canvas.image.representations.firstObject;
    if (!rep || rep.pixelsWide <= 0 || rep.pixelsHigh <= 0)
      return nil;
    self.canvas.image.size = NSMakeSize(rep.pixelsWide, rep.pixelsHigh);
    self.canvas.accessibilityLabel =
        @"Annotation canvas. Drag to mark a region. Use Cover to hide pixels in the image.";
    preview = self.canvas;
    NSMutableArray *labels = [NSMutableArray array];
    for (int i = 0; i < MarkCount; i++)
      [labels addObject:@(markLabels[i])];
    NSSegmentedControl *tool =
        [NSSegmentedControl segmentedControlWithLabels:labels
                                          trackingMode:NSSegmentSwitchTrackingSelectOne
                                                target:self.canvas
                                                action:@selector(chooseTool:)];
    tool.frame = NSMakeRect(13, 568, 318, 29);
    for (int i = 0; i < MarkCount; i++)
      [tool setToolTip:@(markHints[i]) forSegment:i];
    tool.selectedSegment = 0;
    tool.autoresizingMask = NSViewMinYMargin;
    tool.accessibilityLabel = @"Drawing tool";
    [view addSubview:tool];
    self.canvas.tool = tool;
    self.canvas.undo = [self button:@"Undo" x:340 y:566 w:70 action:@selector(undoMark:)];
    self.canvas.redo = [self button:@"Redo" x:411 y:566 w:70 action:@selector(redoMark:)];
    self.canvas.undo.toolTip = @"Undo mark (⌘Z)";
    self.canvas.redo.toolTip = @"Redo mark (⇧⌘Z)";
    for (NSButton *button in @[ self.canvas.undo, self.canvas.redo ]) {
      button.target = self.canvas;
      button.autoresizingMask = NSViewMinYMargin;
    }
    NSTextField *hint = [NSTextField labelWithString:@""];
    hint.textColor = NSColor.secondaryLabelColor;
    hint.font = [NSFont systemFontOfSize:12];
    hint.alignment = NSTextAlignmentRight;
    hint.frame = NSMakeRect(489, 573, 313, 17);
    hint.autoresizingMask = NSViewMinYMargin | NSViewWidthSizable;
    [view addSubview:hint];
    self.canvas.hint = hint;
    [self.canvas refresh];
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
  self.note.delegate = self;
  [view addSubview:scroll];
  self.discard = [self button:@"Discard" x:12 y:10 w:86 action:@selector(discard:)];
  [self button:@"Save…" x:100 y:10 w:80 action:@selector(save:)].keyEquivalent = @"s";
  if (!video)
    [self button:@"Copy Image" x:182 y:10 w:110 action:@selector(copyImage:)];
  self.unshare = [self button:@"Revoke" x:426 y:10 w:92 action:@selector(revoke:)];
  self.prompt = [self button:@"Copy Request" x:520 y:10 w:126 action:@selector(copyRequest:)];
  self.share = [self button:@"Share with Agents" x:648 y:10 w:160 action:@selector(share:)];
  for (NSButton *button in @[ self.share, self.unshare, self.prompt ])
    button.autoresizingMask = NSViewMinXMargin;
  self.share.bezelColor = NSColor.controlAccentColor;
  self.unshare.toolTip =
      @"Stop agents from retrieving this share. Files already saved are unchanged.";
  self.prompt.toolTip = @"Copy a request for the agent. Nothing is sent to the Terminal.";
  [self update];
  return self;
}
- (void)textDidChange:(NSNotification *)notification {
  [self update];
}
- (BOOL)hasCover {
  for (NSUInteger i = 0; i < self.canvas.applied; i++)
    if (self.canvas.tools[i].integerValue == MarkCover)
      return YES;
  return NO;
}
- (BOOL)pendingEdits {
  return self.capture.feedback && (self.canvas.applied != self.canvas.published ||
                                   ![self.note.string isEqual:self.capture.feedback[@"note"]]);
}
- (void)update {
  BOOL shared = self.capture.feedback != nil;
  BOOL pending = self.pendingEdits;
  self.share.title = shared ? @"Update Share" : @"Share with Agents";
  self.share.enabled = !shared || pending;
  self.prompt.hidden = !shared || pending;
  self.unshare.hidden = !shared;
  if (pending)
    self.status.stringValue =
        @"Agents still see the previous version. Choose Update Share or Revoke.";
  else if (self.hasCover)
    self.status.stringValue =
        shared ? @"Shared with all agents without the URL. The live tab is still accessible."
               : @"Draft  ·  All agents will see the image and note. Cover leaves the live tab "
                 @"accessible.";
  else
    self.status.stringValue =
        shared ? @"Shared with all Moonship agents"
               : @"Draft  ·  Share the capture, URL and note with all Moonship agents";
  self.status.textColor = pending ? NSColor.labelColor : NSColor.secondaryLabelColor;
  self.status.font = [NSFont systemFontOfSize:12
                                       weight:pending ? NSFontWeightSemibold : NSFontWeightMedium];
  self.status.frame = NSMakeRect(18, 104, NSWidth(self.panel.contentView.bounds) - 36, 19);
  self.discard.title = pending ? @"Hide" : shared ? @"Done" : @"Discard";
  self.discard.toolTip = pending  ? @"Keep this draft for later. The previous version stays shared."
                         : shared ? @"Keep the shared version and close the editor."
                                  : @"Delete this draft";
}
- (BOOL)visible {
  return self.panel.isVisible;
}
- (void)show {
  NSWindow *owner = self.capture.page.nativeWindow;
  self.deferred = !owner.parentWindow;
  if (self.deferred)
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
- (void)windowDidResignKey:(NSNotification *)notification {
  [self.canvas interrupt];
}
- (void)hide {
  [self.canvas interrupt];
  [self.video pause];
  [self.panel.parentWindow removeChildWindow:self.panel];
  [self.panel orderOut:nil];
}
- (BOOL)windowShouldClose:(NSWindow *)window {
  [self hide];
  return NO;
}
- (void)discard:(id)sender {
  if (self.pendingEdits)
    [self hide];
  else
    [self.capture perform:@"discard"];
}
- (NSData *)attachment {
  if (self.canvas.drawing) {
    self.status.stringValue = @"Finish drawing before exporting.";
    return nil;
  }
  NSData *data = self.canvas.applied ? self.canvas.png : self.data;
  if (!data.length || data.length > 32 * 1024 * 1024) {
    self.status.stringValue = @"Could not export this capture. Try a smaller viewport.";
    return nil;
  }
  return data;
}
- (void)exportStatus:(NSString *)result {
  self.status.stringValue =
      self.pendingEdits
          ? [result stringByAppendingString:@"  ·  Agents still see the previous version."]
          : result;
}
- (void)copyImage:(id)sender {
  NSData *data = self.attachment;
  if (!data)
    return;
  [NSPasteboard.generalPasteboard clearContents];
  BOOL copied = [NSPasteboard.generalPasteboard setData:data forType:NSPasteboardTypePNG];
  [self exportStatus:copied ? @"Image copied" : @"Could not copy the image"];
}
- (void)copyRequest:(id)sender {
  if (!self.capture.feedback || self.pendingEdits)
    return;
  int page = self.capture.page.number;
  NSString *prompt = [NSString
      stringWithFormat:@"Review my shared %@ and note using `moonship browser feedback %d`, then "
                       @"fetch the attachment with `moonship browser attachment %d %@ "
                       @"./moonship-%@.%@`. %@",
                       self.capture.feedback[@"kind"], page, page, self.capture.feedback[@"id"],
                       self.capture.feedback[@"id"], self.capture.feedback[@"kind"],
                       self.hasCover
                           ? @"Respect the covered areas. Do not look up the hidden details."
                           : @"Check the live page before making changes."];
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
                   if ([data writeToURL:save.URL options:NSDataWritingAtomic error:&error])
                     [self exportStatus:@"Capture saved"];
                   else
                     self.status.stringValue = error.localizedDescription;
                 }
               }];
}
- (void)share:(id)sender {
  if (self.capture.feedback && !self.pendingEdits)
    return;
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
  self.canvas.published = self.canvas.applied;
  [self.capture publish:data details:details];
}
- (void)revoke:(id)sender {
  [self.capture perform:@"unshare"];
}
- (BOOL)testClick:(NSString *)action {
  if (!self.panel.isVisible)
    return NO;
  BOOL tap = [action isEqual:@"cover-tap"], hold = [action isEqual:@"cover-drag"];
  int tool = (tap || hold) ? MarkCover : 0;
  while (tool < MarkCount && !tap && !hold && ![action isEqual:@(markNames[tool])])
    tool++;
  if (tool < MarkCount && self.canvas) {
    self.canvas.tool.selectedSegment = tool;
    [self.canvas chooseTool:nil];
    NSRect area = self.canvas.area;
    for (NSNumber *event in @[
           @(NSEventTypeLeftMouseDown), @(NSEventTypeLeftMouseDragged), @(NSEventTypeLeftMouseUp)
         ]) {
      if (hold && event.integerValue == NSEventTypeLeftMouseUp)
        break;
      BOOL start = event.integerValue == NSEventTypeLeftMouseDown;
      CGFloat fraction = tap                 ? 0.8
                         : tool == MarkCover ? (start ? 0.61 : 0.17)
                                             : (start ? 0.1 : 0.6);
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
  if ([action isEqual:@"pending"] || [action isEqual:@"current"]) {
    BOOL pending = [action isEqual:@"pending"];
    return self.capture.feedback && self.pendingEdits == pending && self.prompt.hidden == pending &&
           self.share.enabled == pending && !self.unshare.hidden &&
           [self.discard.title isEqual:pending ? @"Hide" : @"Done"];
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
  if (([action isEqual:@"undo"] || [action isEqual:@"redo"]) && self.canvas) {
    NSButton *button = [action isEqual:@"redo"] ? self.canvas.redo : self.canvas.undo;
    if (button.enabled)
      [button performClick:nil];
    return YES;
  }
  if (([action isEqual:@"undo-key"] || [action isEqual:@"redo-key"]) && self.canvas) {
    NSUInteger flags = NSEventModifierFlagCommand;
    if ([action isEqual:@"redo-key"])
      flags |= NSEventModifierFlagShift;
    NSEvent *key = [NSEvent keyEventWithType:NSEventTypeKeyDown
                                    location:NSZeroPoint
                               modifierFlags:flags
                                   timestamp:NSProcessInfo.processInfo.systemUptime
                                windowNumber:self.panel.windowNumber
                                     context:nil
                                  characters:@"z"
                 charactersIgnoringModifiers:@"z"
                                   isARepeat:NO
                                     keyCode:6];
    return [self.panel performKeyEquivalent:key];
  }
  NSButton *button =
      @{@"share" : self.share, @"discard" : self.discard, @"revoke" : self.unshare}[action];
  if (!button || button.hidden)
    return NO;
  if (button == self.share && !self.capture.feedback)
    self.note.string = @"Gönder düğmesini kontrol et 🌙";
  [button performClick:nil];
  return YES;
}
@end
