// The BrowserView window's BridgedContentView owns Chrome hit testing.
// The tab strip belongs to the Moonship view above the child window.
#import "Page.h"

@interface TabButton : NSButton
@property(nonatomic) BOOL hot, chosen;
@property(nonatomic, strong) NSTrackingArea *tracking;
@property(nonatomic, strong) NSColor *tint;
@end
@implementation TabButton
// Keep standard NSButton tracking on the first press in a non-key window.
// AppKit otherwise optimizes the inherited path and can drop that press.
- (void)mouseDown:(NSEvent *)event {
  [super mouseDown:event];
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
- (void)drawRect:(NSRect)dirty {
  NSRect frame = self.bounds;
  frame.size.height += 10;
  frame.origin.y -= 10;
  [NSColor.windowBackgroundColor setFill];
  [[NSBezierPath bezierPathWithRoundedRect:frame xRadius:10 yRadius:10] fill];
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
  item(@"Preview 390 × 844", @"iphone", @"phone");
  item(@"Preview 768 × 1024", @"ipad", @"tablet");
  item(@"Use Pane Size", @"rectangle", @"fit");
  item(@"Developer Tools   ⌥⌘I", @"chevron.left.forwardslash.chevron.right", @"tools");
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
  BOOL compact = width < 516, small = width < 380;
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
        b.frame = NSMakeRect(x, 4, MAX(1, w), 28);
        b.toolTip = label;
        b.accessibilityLabel = label;
        b.tint = nil;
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
  if (!small)
    right(@"zoom", self.zoomed ? @"Restore Split" : @"Zoom Browser Pane (⇧⌘↩)",
          self.zoomed ? @"arrow.down.right.and.arrow.up.left"
                      : @"arrow.up.left.and.arrow.down.right");
  right(@"more", @"Browser Actions", @"ellipsis").action = @selector(menu:);
  if (!small) {
    right(@"axis", self.side < 2 ? @"Move Below" : @"Move Right",
          self.side < 2 ? @"rectangle.split.1x2" : @"rectangle.split.2x1");
    if (!compact)
      right(@"tools", @"Developer Tools (⌥⌘I)", @"chevron.left.forwardslash.chevron.right");
  }
  if (self.owner && width >= 180) {
    end -= 3;
    BOOL detail = width >= 665 && !self.paused && self.activity;
    CGFloat badge = small ? 30 : detail ? 190 : 96;
    NSString *tip =
        self.paused ? @"You have control · Return this Terminal’s tabs to the agent"
                    : [NSString stringWithFormat:@"Terminal %u · %@ · Take control of all its tabs",
                                                 self.owner, self.activity ?: @"Agent access on"];
    NSString *title = detail        ? [NSString stringWithFormat:@"Take over · %@", self.activity]
                      : self.paused ? @"Return"
                                    : @"Take over";
    TabButton *b = button(@"take", tip, self.paused ? @"hand.raised.fill" : @"sparkles",
                          small ? nil : title, end -= badge, badge);
    b.tint = self.paused ? NSColor.systemOrangeColor : NSColor.controlAccentColor;
    b.contentTintColor = b.tint;
    if (!self.paused && !small) {
      TabButton *pick = right(@"pick",
                              self.picking ? @"Select an element or click to cancel"
                                           : @"Select Element for Agent",
                              self.picking  ? @"xmark.circle"
                              : self.picked ? @"checkmark.circle"
                                            : @"scope");
      if (self.picking || self.picked)
        pick.tint = pick.contentTintColor = NSColor.controlAccentColor;
    }
    end -= 3;
  }
  if (width >= 640 && !self.owner && webURL(self.address))
    right(@"share", @"Open URL in Isolated Agent Tab…", @"person.badge.plus");
  if (width >= 140)
    right(@"new", @"New Personal Tab (⌘T)", @"plus");
  NSInteger capacity = MAX(1, (NSInteger)((end - 6) / 116));
  if (tabs.count > capacity && end >= 54) {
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
    capacity = MAX(1, (NSInteger)((end - 6) / 116));
  }
  NSInteger count = MIN(capacity, (NSInteger)tabs.count);
  NSInteger first = MAX(0, (NSInteger)[tabs indexOfObject:self] - count + 1);
  CGFloat w = MIN(240, floor((end - 6) / MAX(1, count)));
  for (NSInteger j = 0; j < count && w >= 20; j++) {
    Page *page = tabs[first + j];
    NSString *label =
        [NSString stringWithFormat:@"%@ · %@\n%@", page.owner ? @"Agent" : @"Personal", name(page),
                                   page.address ?: @""];
    NSString *symbol = page.owner ? (page.paused ? @"hand.raised" : @"sparkles") : @"globe";
    TabButton *b = button([NSString stringWithFormat:@"tab-%d", page.number], label, symbol,
                          w > 62 ? name(page) : nil, 5 + j * w, w - 2);
    b.chosen = page == self;
    b.contentTintColor = b.chosen ? NSColor.labelColor : NSColor.secondaryLabelColor;
    [b setAccessibilityValue:b.chosen ? @"Selected" : @""];
  }
  for (NSButton *b in unused.allValues)
    [b removeFromSuperview];
}

// --control only. Send a real mouse press through AppKit hit testing,
// including the nested run loop used by NSButton while it tracks the up.
- (BOOL)testClick:(NSString *)identifier {
  if ([identifier hasPrefix:@"menu-"]) {
    NSString *action = [identifier substringFromIndex:5];
    if (![@[ @"phone", @"tablet", @"fit", @"left", @"right", @"above", @"below", @"reset" ]
            containsObject:action])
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
  // Chrome 156 in the wide layout. In a narrow pane Chrome may
  // collapse Forward, changing the positions of the other controls.
  NSNumber *offset = @{@"back" : @20, @"forward" : @57, @"reload" : @85}[identifier];
  if (offset) {
    NSWindow *w = self.nativeWindow;
    if (!w || NSWidth(w.frame) < 800 || !toolbar.height)
      return NO;
    NSPoint p =
        NSMakePoint(offset.doubleValue, NSHeight(w.contentView.bounds) - toolbar.height / 2.0);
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
