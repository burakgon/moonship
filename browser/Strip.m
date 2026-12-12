// The BrowserView window's BridgedContentView owns Chrome hit testing.
// The tab strip belongs to the Moonship view above the child window.
#import "Capture.h"

@interface TabButton : NSButton
@property(nonatomic) BOOL hot, chosen, moving;
@property(nonatomic, strong) NSEvent *press;
@property(nonatomic, strong) NSTrackingArea *tracking;
@property(nonatomic, strong) NSColor *tint;
@end
@implementation TabButton
// Keep standard NSButton tracking on the first press in a non-key window.
// AppKit otherwise optimizes the inherited path and can drop that press.
- (void)mouseDown:(NSEvent *)event {
  if (![self.identifier hasPrefix:@"tab-"]) {
    [super mouseDown:event];
    return;
  }
  self.press = event;
  self.moving = NO;
  [self highlight:YES];
}
- (void)mouseDragged:(NSEvent *)event {
  if (!self.press) {
    [super mouseDragged:event];
    return;
  }
  if (!self.moving) {
    NSPoint start = self.press.locationInWindow, at = event.locationInWindow;
    if (hypot(start.x - at.x, start.y - at.y) < 4)
      return;
    self.moving = YES;
    [self highlight:NO];
    [self.superview mouseDown:self.press];
  }
  [self.superview mouseDragged:event];
}
- (void)mouseUp:(NSEvent *)event {
  if (!self.press) {
    [super mouseUp:event];
    return;
  }
  self.press = nil;
  [self highlight:NO];
  if (self.moving)
    [self.superview mouseUp:event];
  else if (NSPointInRect([self convertPoint:event.locationInWindow fromView:nil], self.bounds))
    [self sendAction:self.action to:self.target];
  self.moving = NO;
}
- (BOOL)mouseDownCanMoveWindow {
  return NO;
}
- (BOOL)acceptsFirstMouse:(NSEvent *)event {
  return YES;
}
- (void)updateTrackingAreas {
  [super updateTrackingAreas];
  if (self.tracking)
    [self removeTrackingArea:self.tracking];
  self.tracking =
      [[NSTrackingArea alloc] initWithRect:NSZeroRect
                                   options:NSTrackingMouseEnteredAndExited |
                                           NSTrackingActiveInActiveApp | NSTrackingInVisibleRect
                                     owner:self
                                  userInfo:nil];
  [self addTrackingArea:self.tracking];
}
- (void)mouseEntered:(NSEvent *)event {
  self.hot = YES;
  self.needsDisplay = YES;
}
- (void)mouseExited:(NSEvent *)event {
  self.hot = NO;
  self.needsDisplay = YES;
}
- (void)drawRect:(NSRect)dirty {
  BOOL pressed = self.highlighted;
  if (pressed || self.hot || self.chosen || self.tint) {
    NSColor *color = self.tint ?: (self.chosen ? NSColor.controlAccentColor : NSColor.labelColor);
    [[color colorWithAlphaComponent:pressed ? 0.24 : self.hot ? 0.17 : 0.115] setFill];
    [[NSBezierPath bezierPathWithRoundedRect:NSInsetRect(self.bounds, 1, 1) xRadius:7
                                     yRadius:7] fill];
  }
  if (self.title.length) {
    // Leave the label room on both sides, including on clipped tabs.
    [self.cell drawWithFrame:NSInsetRect(self.bounds, 7, 0) inView:self];
  } else
    [super drawRect:dirty];
}
@end

@implementation TabStrip
- (BOOL)acceptsFirstMouse:(NSEvent *)event {
  return YES;
}
- (void)mouseDown:(NSEvent *)event {
  [self.superview mouseDown:event];
}
- (void)mouseDragged:(NSEvent *)event {
  [self.superview mouseDragged:event];
}
- (void)mouseUp:(NSEvent *)event {
  [self.superview mouseUp:event];
}
- (void)rightMouseDown:(NSEvent *)event {
  [self.superview rightMouseDown:event];
}
- (void)resetCursorRects {
  [super resetCursorRects];
  [self addCursorRect:NSMakeRect(0, NSHeight(self.bounds) - 35, 24, 35)
               cursor:NSCursor.openHandCursor];
}
- (void)drawRect:(NSRect)dirty {
  NSRect frame = self.bounds;
  frame.size.height += 10;
  frame.origin.y -= 10;
  [NSColor.windowBackgroundColor setFill];
  [[NSBezierPath bezierPathWithRoundedRect:frame xRadius:10 yRadius:10] fill];
  [NSColor.secondaryLabelColor setFill];
  for (NSInteger row = -1; row <= 1; row++)
    for (NSInteger col = 0; col < 2; col++)
      [[NSBezierPath
          bezierPathWithOvalInRect:NSMakeRect(9 + col * 5, NSHeight(self.bounds) - 19 + row * 5,
                                              2.5, 2.5)] fill];
}
- (BOOL)mouseDownCanMoveWindow {
  return NO;
}
@end

static NSString *name(Page *tab) {
  if (!tab->toolbar.height && tab.address.length)
    return tab.address;
  if (tab.title.length && ![tab.title isEqual:@"about:blank"])
    return tab.title;
  return [NSURL URLWithString:tab.address ?: @""].host ?: @"New Tab";
}

@implementation Page (Strip)
- (void)pressed:(NSControl *)sender {
  [self perform:sender.identifier];
}
- (void)menuItem:(NSMenuItem *)sender {
  [self perform:sender.representedObject];
}
- (NSMenu *)browserMenu {
  NSMenu *m = [NSMenu new];
  void (^item)(NSString *, NSString *, NSString *) =
      ^(NSString *title, NSString *symbol, NSString *op) {
        NSMenuItem *i = [[NSMenuItem alloc] initWithTitle:title
                                                   action:@selector(menuItem:)
                                            keyEquivalent:@""];
        i.target = self;
        i.representedObject = op;
        i.image = [NSImage imageWithSystemSymbolName:symbol accessibilityDescription:nil];
        [m addItem:i];
      };
  item(@"Focus Terminal   ⌥⌘B", @"terminal", @"terminal");
  item(self.zoomed ? @"Restore Split" : @"Zoom Browser Pane", @"arrow.up.left.and.arrow.down.right",
       @"zoom");
  item(@"Hide Browser Pane   ⇧⌘B", @"minus", @"hide");
  [m addItem:NSMenuItem.separatorItem];
  item(@"Move to Tab", @"rectangle.on.rectangle", @"detach");
  item(@"Move Left", @"rectangle.lefthalf.filled", @"left");
  item(@"Move Right", @"rectangle.righthalf.filled", @"right");
  item(@"Move Above", @"rectangle.tophalf.filled", @"above");
  item(@"Move Below", @"rectangle.bottomhalf.filled", @"below");
  item(@"Reset Split", @"rectangle.split.2x1", @"reset");
  [m addItem:NSMenuItem.separatorItem];
  if (self->browser && self->browser->can_go_back(self->browser))
    item(@"Back   ⌘[", @"chevron.left", @"back");
  if (self->browser && self->browser->can_go_forward(self->browser))
    item(@"Forward   ⌘]", @"chevron.right", @"forward");
  item(@"Reload   ⌘R", @"arrow.clockwise", @"reload");
  if (webURL(self.address)) {
    item(@"Copy Address", @"link", @"copy");
    item(@"Open in Default Browser", @"arrow.up.right.square", @"external");
    if (!self.owner)
      item(@"Open URL in Isolated Agent Tab…", @"person.badge.plus", @"share");
  }
  if (self.owner) {
    item(self.paused ? @"Return Control to Agent" : @"Take Control", @"hand.raised", @"take");
    if (!self.paused)
      item(self.picking ? @"Cancel Element Selection" : @"Select Element for Agent", @"scope",
           @"pick");
  }
  [m addItem:NSMenuItem.separatorItem];
  if (!self.capture.busy && !self.capture.draft) {
    item(@"Mark Up Screenshot   ⇧⌘M", @"pencil.tip.crop.circle", @"annotate");
    item(@"Record Page  ·  60 s max", @"record.circle", @"record");
  }
  if (self.capture.draft)
    item(@"Review Capture…", @"photo.on.rectangle", @"review");
  if (self.capture.recording)
    item(@"Stop Recording", @"stop.circle.fill", @"record");
  if (self.capture.feedback)
    item(@"Revoke Shared Capture", @"hand.raised", @"unshare");
  [m addItem:NSMenuItem.separatorItem];
  item(@"Preview 390 × 844", @"iphone", @"phone");
  item(@"Preview 768 × 1024", @"ipad", @"tablet");
  item(@"Use Pane Size", @"rectangle", @"fit");
  item(@"Developer Tools   ⌥⌘I", @"chevron.left.forwardslash.chevron.right", @"tools");
  [m addItem:NSMenuItem.separatorItem];
  if (hasClosedTab(self.anchor))
    item(@"Reopen Closed Personal Tab   ⇧⌘T", @"arrow.uturn.backward", @"reopen");
  item(@"Save Personal Tabs…", @"square.and.arrow.down", @"save-tabs");
  item(@"Restore Saved Tabs", @"rectangle.stack", @"restore-tabs");
  item(@"Forget Saved Tabs", @"trash", @"forget-tabs");
  [m addItem:NSMenuItem.separatorItem];
  item(@"New Tab   ⌘T", @"plus", @"new");
  item(@"Close Tab   ⌘W", @"xmark", @"close");
  return m;
}
- (void)menu:(NSButton *)sender {
  [[self browserMenu] popUpMenuPositioningItem:nil atLocation:NSMakePoint(0, -3) inView:sender];
}
- (void)chooseTab:(NSButton *)sender {
  NSMenu *m = [NSMenu new];
  for (NSMenuItem *model in (NSArray *)sender.cell.representedObject)
    [m addItem:model.copy];
  [m popUpMenuPositioningItem:nil atLocation:NSMakePoint(0, -3) inView:sender];
}
- (void)drawTabs:(NSArray<Page *> *)tabs {
  NSView *strip = self.strip;
  CGFloat width = NSWidth(strip.bounds);
  strip.toolTip = @"Drag the browser pane to a split or the sidebar";
  BOOL stacked = NSHeight(strip.bounds) > 40;
  __block CGFloat y = stacked ? 35 : 4;
  // Retain controls across title changes and live resize. AppKit must
  // finish tracking the same button even if Chromium updates mid-click.
  NSMutableDictionary *unused = [NSMutableDictionary dictionary];
  for (NSView *v in strip.subviews)
    unused[v.identifier] = v;
  TabButton * (^button)(NSString *, NSString *, NSString *, NSString *, CGFloat, CGFloat) =
      ^TabButton *(NSString *key, NSString *label, NSString *symbol, NSString *title, CGFloat x,
                   CGFloat w) {
        TabButton *b = unused[key];
        if (!b) {
          b = [[TabButton alloc] initWithFrame:NSZeroRect];
          b.identifier = key;
          b.bordered = NO;
          b.target = self;
          b.action = @selector(pressed:);
          b.focusRingType = NSFocusRingTypeDefault;
          b.imageScaling = NSImageScaleProportionallyDown;
          b.lineBreakMode = NSLineBreakByTruncatingTail;
          [strip addSubview:b];
        }
        [unused removeObjectForKey:key];
        b.frame = NSMakeRect(x, y, MAX(1, w), 28);
        b.toolTip = label;
        b.accessibilityLabel = label;
        b.tint = nil;
        b.enabled = YES;
        b.chosen = NO;
        b.font = [NSFont systemFontOfSize:12 weight:NSFontWeightMedium];
        b.alignment = title.length ? NSTextAlignmentLeft : NSTextAlignmentCenter;
        b.title = title ?: @"";
        b.image =
            symbol ? [NSImage imageWithSystemSymbolName:symbol accessibilityDescription:nil] : nil;
        b.imagePosition = title.length ? (symbol ? NSImageLeading : NSNoImage) : NSImageOnly;
        b.contentTintColor = NSColor.secondaryLabelColor;
        return b;
      };
  __block CGFloat end = width - 4;
  TabButton * (^right)(NSString *, NSString *, NSString *) =
      ^TabButton *(NSString *key, NSString *label, NSString *symbol) {
        return button(key, label, symbol, nil, end -= 28, 28);
      };
  if (width >= 204)
    right(@"close", @"Close Tab (⌘W)", @"xmark");
  if (width >= 240)
    right(@"hide", @"Hide Browser Pane (⇧⌘B)", @"minus");
  if (width >= 314)
    right(@"zoom", self.zoomed ? @"Restore Split" : @"Zoom Browser Pane (⇧⌘↩)",
          self.zoomed ? @"arrow.down.right.and.arrow.up.left"
                      : @"arrow.up.left.and.arrow.down.right");
  right(@"more", @"Browser Actions", @"ellipsis").action = @selector(menu:);
  if (width >= 350)
    right(@"axis", self.side < 2 ? @"Move Below" : @"Move Right",
          self.side < 2 ? @"rectangle.split.1x2" : @"rectangle.split.2x1");
  CGFloat tabsEnd = end;
  if (stacked) {
    y = 3;
    end = width - 4;
  }
  if (self.owner && width >= 160) {
    CGFloat badge = width < 287 ? 28 : self.paused ? 130 : 119;
    NSString *tip =
        self.paused ? @"You have control. Return all tabs in this Terminal to the agent."
                    : [NSString stringWithFormat:@"Pause agent access on every tab in Terminal %u",
                                                 self.owner];
    TabButton *b = button(@"take", tip, self.paused ? @"play.fill" : @"hand.raised",
                          badge == 28   ? nil
                          : self.paused ? @"Return to agent"
                                        : @"Take control",
                          end -= badge, badge);
    b.tint = self.paused ? NSColor.systemOrangeColor : NSColor.controlAccentColor;
    b.contentTintColor = b.tint;
    end -= 4;
  } else if (!self.owner && width >= 254 && webURL(self.address)) {
    CGFloat w = stacked && width >= 392 ? 115 : 28;
    button(@"share", @"Open URL in Isolated Agent Tab…", @"person.badge.plus",
           w > 28 ? @"Agent tab…" : nil, end -= w, w);
    end -= 4;
  }
  if (self.capture.recording) {
    CGFloat w = end >= 154 ? 80 : 28;
    NSString *time = self.capture.seconds >= 60
                         ? @"1:00"
                         : [NSString stringWithFormat:@"0:%02ld", self.capture.seconds];
    TabButton *stop =
        button(@"record", @"Stop Recording", @"stop.circle.fill", w > 28 ? time : nil, end -= w, w);
    stop.tint = stop.contentTintColor = NSColor.systemRedColor;
    [stop setAccessibilityValue:time];
  } else if (self.capture.busy) {
    right(@"processing", @"Preparing Capture…", @"hourglass").enabled = NO;
  } else if (!self.capture.draft && end > 68) {
    right(@"record", @"Record Page (silent, up to 60 seconds)", @"record.circle");
    right(@"annotate", @"Mark Up Screenshot (⇧⌘M)", @"pencil.tip.crop.circle");
  }
  if (self.capture.draft && end > 34) {
    CGFloat w = stacked && end >= 200 ? 87 : 28;
    TabButton *review = button(@"review", @"Review Capture…", @"photo.on.rectangle",
                               w > 28 ? @"Review" : nil, end -= w, w);
    review.tint = review.contentTintColor = NSColor.controlAccentColor;
  }
  if (self.capture.feedback && end > 34) {
    TabButton *shared = right(@"unshare", @"Capture shared. Click to revoke access.",
                              @"person.crop.circle.badge.checkmark");
    shared.tint = shared.contentTintColor = NSColor.systemGreenColor;
  }
  if (self.owner && !self.paused && end > 34) {
    TabButton *pick = right(@"pick",
                            self.picking  ? @"Select an element or click to cancel"
                            : self.picked ? @"Element selected. Click to select another."
                                          : @"Select Element for Agent",
                            self.picking  ? @"xmark.circle"
                            : self.picked ? @"checkmark.circle"
                                          : @"scope");
    if (self.picking || self.picked)
      pick.tint = pick.contentTintColor = NSColor.controlAccentColor;
  }
  if (end > (stacked ? 135 : 210))
    right(@"tools", @"Developer Tools (⌥⌘I)", @"chevron.left.forwardslash.chevron.right");
  if (stacked) {
    if (end > 74) {
      NSString *label = self.paused              ? @"You control"
                        : self.picking           ? @"Pick element"
                        : self.capture.recording ? @"Recording"
                        : self.owner             ? (self.picked ? @"Selected" : @"Agent ready")
                                                 : @"Personal";
      if (self.response && self.activity && self.owner && !self.paused && !self.picking &&
          !self.capture.recording && end >= 134)
        label = [NSString stringWithFormat:@"Agent · %@", self.activity];
      TabButton *status =
          button(@"terminal", @"Focus Terminal (⌥⌘B)", @"terminal", label, 5, end - 10);
      status.contentTintColor = NSColor.secondaryLabelColor;
      status.accessibilityLabel = [label stringByAppendingString:@". Focus Terminal."];
    }
    end = tabsEnd;
    y = 35;
  }
  if (width >= 140)
    right(@"new", @"New Personal Tab (⌘T)", @"plus");
  NSInteger capacity = MAX(1, (NSInteger)((end - 25) / 104));
  if (tabs.count > capacity && end >= 76) {
    TabButton *all = right(@"all", @"All Tabs (⌃Tab)", @"chevron.down");
    all.action = @selector(chooseTab:);
    NSMutableArray *menu = [NSMutableArray array];
    for (Page *p in tabs) {
      NSMenuItem *i = [[NSMenuItem alloc] initWithTitle:name(p)
                                                 action:@selector(menuItem:)
                                          keyEquivalent:@""];
      i.target = self;
      i.representedObject = [NSString stringWithFormat:@"tab-%d", p.number];
      i.state = p == self ? NSControlStateValueOn : NSControlStateValueOff;
      i.toolTip = p.address;
      i.image = [NSImage imageWithSystemSymbolName:p.owner ? @"sparkles" : @"globe"
                          accessibilityDescription:nil];
      [menu addObject:i];
    }
    all.cell.representedObject = menu;
    capacity = MAX(1, (NSInteger)((end - 25) / 104));
  }
  NSInteger count = MIN(capacity, (NSInteger)tabs.count);
  NSInteger first = MAX(0, (NSInteger)[tabs indexOfObject:self] - count + 1);
  CGFloat w = MIN(240, floor((end - 25) / MAX(1, count)));
  for (NSInteger j = 0; j < count && w >= 20; j++) {
    Page *page = tabs[first + j];
    NSString *label =
        [NSString stringWithFormat:@"%@ · %@\n%@", page.owner ? @"Agent" : @"Personal", name(page),
                                   page.address ?: @""];
    NSString *symbol = page.owner ? (page.paused ? @"hand.raised" : @"sparkles") : @"globe";
    TabButton *b = button([NSString stringWithFormat:@"tab-%d", page.number], label, symbol,
                          w > 62 ? name(page) : nil, 25 + j * w, w - 2);
    b.chosen = page == self;
    b.contentTintColor = b.chosen ? NSColor.labelColor : NSColor.secondaryLabelColor;
    [b setAccessibilityValue:b.chosen ? @"Selected" : @""];
  }
  for (NSButton *b in unused.allValues)
    [b removeFromSuperview];
}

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

// --control only. Send a real mouse press through AppKit hit testing,
// including the nested run loop used by NSButton while it tracks the up.
- (BOOL)testClick:(NSString *)identifier {
  if ([identifier hasPrefix:@"drag-"]) {
    // The control protocol uses backing pixels from the top-left of the
    // Terminal view. Send the complete gesture through NSWindow hit tests.
    NSArray *args = [identifier componentsSeparatedByString:@"-"];
    if (args.count != 4)
      return NO;
    NSView *root = self.strip.superview;
    NSWindow *w = root.window;
    if (!w)
      return NO;
    w.alphaValue = 0;
    if (!w.visible)
      [w orderFront:nil];
    NSView *handle = self.strip;
    if ([args[1] isEqual:@"tab"]) {
      NSString *active = [NSString stringWithFormat:@"tab-%d", self.number];
      for (NSView *v in self.strip.subviews)
        if ([v.identifier isEqual:active])
          handle = v;
      if (handle == self.strip)
        return NO;
    }
    NSPoint grip = handle == self.strip ? NSMakePoint(12, NSHeight(handle.bounds) - 18)
                                        : NSMakePoint(NSMidX(handle.bounds), NSMidY(handle.bounds));
    NSPoint down = [handle convertPoint:grip toView:nil];
    if ([w.contentView hitTest:[w.contentView.superview convertPoint:down fromView:nil]] != handle)
      return NO;
    NSPoint point = NSMakePoint([args[2] doubleValue] / w.backingScaleFactor,
                                [args[3] doubleValue] / w.backingScaleFactor);
    NSPoint to = [root convertPoint:point toView:nil];
    for (NSNumber *kind in @[
           @(NSEventTypeLeftMouseDown), @(NSEventTypeLeftMouseDragged), @(NSEventTypeLeftMouseUp)
         ]) {
      [w sendEvent:[NSEvent
                       mouseEventWithType:kind.integerValue
                                 location:kind.integerValue == NSEventTypeLeftMouseDown ? down : to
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
  if ([identifier hasPrefix:@"review-"])
    return [self.capture testReview:[identifier substringFromIndex:7]];
  if ([identifier hasPrefix:@"menu-"]) {
    NSString *action = [identifier substringFromIndex:5];
    if (![@[
          @"phone", @"tablet", @"fit", @"detach", @"terminal", @"left", @"right", @"above",
          @"below", @"reset", @"save-tabs", @"restore-tabs", @"forget-tabs", @"reopen", @"unshare"
        ] containsObject:action])
      return NO;
    NSMenu *menu = [self browserMenu];
    for (NSMenuItem *item in menu.itemArray) {
      if ([item.representedObject isEqual:action]) {
        [menu performActionForItemAtIndex:[menu indexOfItem:item]];
        return YES;
      }
    }
    return NO;
  }
  if ([identifier hasPrefix:@"chrome-"]) {
    NSString *label = @{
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
    w.ignoresMouseEvents = NO;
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
    w.ignoresMouseEvents = YES;
    return YES;
  }
  for (NSView *button in self.strip.subviews) {
    if (![button.identifier isEqual:identifier])
      continue;
    NSWindow *w = button.window;
    w.alphaValue = 0;
    if (!w.visible)
      [w orderFront:nil];
    NSPoint p = [button convertPoint:NSMakePoint(NSMidX(button.bounds), NSMidY(button.bounds))
                              toView:nil];
    if (!w || [w.contentView hitTest:[w.contentView.superview convertPoint:p
                                                                  fromView:nil]] != button)
      return NO;
    NSEvent * (^mouse)(NSEventType) = ^NSEvent *(NSEventType type) {
      return [NSEvent mouseEventWithType:type
                                location:p
                           modifierFlags:0
                               timestamp:NSProcessInfo.processInfo.systemUptime
                            windowNumber:w.windowNumber
                                 context:nil
                             eventNumber:2
                              clickCount:1
                                pressure:1];
    };
    NSEvent *down = mouse(NSEventTypeLeftMouseDown);
    [NSApp postEvent:mouse(NSEventTypeLeftMouseUp) atStart:YES];
    [w sendEvent:down];
    return YES;
  }
  return NO;
}
@end
