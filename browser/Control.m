// Page-scoped operations over Chromium's DevTools channel. Neither HTTP
// debugging nor a browser-wide DevTools endpoint is exposed to clients.
#import "Page.h"
#import <ImageIO/ImageIO.h>

// Chrome can return a transparent surface for pages that rely on the
// browser's white canvas. Composite only the PNG, never change the DOM or
// override the site's colors. Leave raw CDP captures untouched.
NSData *opaqueScreenshot(NSString *encoded) {
  NSData *data = [[NSData alloc] initWithBase64EncodedString:encoded options:0];
  if (!data.length)
    return nil;
  CGImageSourceRef source = CGImageSourceCreateWithData((__bridge CFDataRef)data, NULL);
  if (!source)
    return nil;
  CGImageRef image = CGImageSourceCreateImageAtIndex(source, 0, NULL);
  CFRelease(source);
  if (!image)
    return nil;
  size_t w = CGImageGetWidth(image), h = CGImageGetHeight(image);
  if (!w || !h || w > 33554432 / h || CGImageGetAlphaInfo(image) == kCGImageAlphaNone) {
    CGImageRelease(image);
    return data;
  }
  CGColorSpaceRef colors = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
  CGContextRef canvas =
      CGBitmapContextCreate(NULL, w, h, 8, 0, colors, (CGBitmapInfo)kCGImageAlphaNoneSkipLast);
  CGColorSpaceRelease(colors);
  if (!canvas) {
    CGImageRelease(image);
    return nil;
  }
  CGRect area = CGRectMake(0, 0, w, h);
  CGContextSetRGBFillColor(canvas, 1, 1, 1, 1);
  CGContextFillRect(canvas, area);
  CGContextDrawImage(canvas, area, image);
  CGImageRelease(image);
  CGImageRef result = CGBitmapContextCreateImage(canvas);
  CGContextRelease(canvas);
  if (!result)
    return nil;
  NSMutableData *png = [NSMutableData data];
  CGImageDestinationRef dest = CGImageDestinationCreateWithData((__bridge CFMutableDataRef)png,
                                                                CFSTR("public.png"), 1, NULL);
  if (dest)
    CGImageDestinationAddImage(dest, result, NULL);
  CGImageRelease(result);
  BOOL saved = dest && CGImageDestinationFinalize(dest);
  if (dest)
    CFRelease(dest);
  return saved ? png : nil;
}

static NSString *literal(NSString *s) {
  return [[NSString alloc] initWithData:jsonData(s) encoding:NSUTF8StringEncoding];
}

static NSNumber *number(NSString *s, int min, int max) {
  NSScanner *scan = [NSScanner scannerWithString:s];
  int n;
  return [scan scanInt:&n] && scan.isAtEnd && n >= min && n <= max ? @(n) : nil;
}

// Methods which act on the page. Exclude arbitrary target attachment,
// profile management, filesystem access, downloads and browser-wide control.
static BOOL permitted(NSString *method, NSDictionary *params) {
  static NSSet *methods;
  static dispatch_once_t once;
  dispatch_once(&once, ^{
    methods = [NSSet
        setWithArray:[@("Accessibility.getFullAXTree Accessibility.getPartialAXTree "
                        "Accessibility.queryAXTree "
                        "DOM.getDocument DOM.querySelector DOM.querySelectorAll DOM.getBoxModel "
                        "DOM.getOuterHTML "
                        "DOM.describeNode DOM.resolveNode DOM.getNodeForLocation "
                        "DOM.scrollIntoViewIfNeeded DOM.focus "
                        "DOMSnapshot.captureSnapshot CSS.enable CSS.getComputedStyleForNode "
                        "CSS.getMatchedStylesForNode "
                        "DOM.enable DOM.disable Input.dispatchKeyEvent Input.dispatchMouseEvent "
                        "Input.insertText "
                        "Input.dispatchTouchEvent Input.synthesizeScrollGesture "
                        "Emulation.setDeviceMetricsOverride Emulation.clearDeviceMetricsOverride "
                        "Emulation.setTouchEmulationEnabled Emulation.setEmulatedMedia "
                        "Emulation.setGeolocationOverride "
                        "Emulation.clearGeolocationOverride Emulation.setTimezoneOverride "
                        "Emulation.setLocaleOverride "
                        "Emulation.setUserAgentOverride Emulation.setCPUThrottlingRate "
                        "Page.enable Page.captureScreenshot Page.getNavigationHistory "
                        "Page.navigateToHistoryEntry "
                        "Page.getFrameTree Page.getLayoutMetrics Page.reload Page.stopLoading "
                        "Page.handleJavaScriptDialog "
                        "Network.enable Network.getResponseBody Network.setCacheDisabled "
                        "Network.emulateNetworkConditions "
                        "Network.setBypassServiceWorker Network.setBlockedURLs Performance.enable "
                        "Performance.getMetrics "
                        "Runtime.enable Runtime.evaluate Runtime.callFunctionOn "
                        "Runtime.getProperties Runtime.releaseObject "
                        "Runtime.awaitPromise Runtime.releaseObjectGroup Browser.getVersion")
                         componentsSeparatedByString:@" "]];
  });
  if ([method isEqual:@"Page.navigate"])
    return webURL(params[@"url"]);
  return [methods containsObject:method];
}

static void append(NSMutableArray *array, NSDictionary *record) {
  if (array.count >= 100)
    [array removeObjectAtIndex:0];
  [array addObject:record];
}

static NSString *shortText(NSString *s) {
  if (![s isKindOfClass:NSString.class])
    return @"";
  return s.length <= 2048 ? s : [s substringToIndex:2048];
}

@implementation Page (Control)
// Inspection belongs to the human. Its DevTools ids are separate from
// the one in-flight CLI command so a hover cannot consume an agent reply.
- (void)inspection:(NSString *)method params:(NSDictionary *)params {
  NSData *message = jsonData(@{@"id" : @1000000000, @"method" : method, @"params" : params});
  if (host && message)
    host->send_dev_tools_message(host, message.bytes, message.length);
}
- (void)previewWidth:(int)width height:(int)height {
  if (!width) {
    [self inspection:@"Emulation.clearDeviceMetricsOverride" params:@{}];
    return;
  }
  CGFloat available = NSHeight(self.nativeWindow.contentView.bounds) - toolbar.height;
  CGFloat scale = MIN(1.0, MIN(NSWidth(self.nativeWindow.frame) / width, available / height));
  [self inspection:@"Emulation.setDeviceMetricsOverride"
            params:@{
              @"width" : @(width),
              @"height" : @(height),
              @"deviceScaleFactor" : @1,
              @"scale" : @(MAX(0.05, scale)),
              @"mobile" : @NO
            }];
}
- (void)stopPicking {
  if (!self.picking)
    return;
  self.picking = NO;
  [self inspection:@"Overlay.setInspectMode" params:@{@"mode" : @"none"}];
  [self inspection:@"Overlay.disable" params:@{}];
  refreshTabs(self.anchor);
}
- (void)pickElement {
  if (self.picking) {
    [self stopPicking];
    return;
  }
  if (self.paused || !self.owner)
    return;
  self.picking = YES;
  self.picked = nil;
  [self inspection:@"DOM.enable" params:@{}];
  [self inspection:@"Overlay.enable" params:@{}];
  [self inspection:@"Overlay.setInspectMode"
            params:@{
              @"mode" : @"searchForNode",
              @"highlightConfig" : @{
                @"showInfo" : @YES,
                @"showStyles" : @YES,
                @"contentColor" : @{@"r" : @51, @"g" : @132, @"b" : @255, @"a" : @0.25},
                @"borderColor" : @{@"r" : @51, @"g" : @132, @"b" : @255, @"a" : @0.9}
              }
            }];
  refreshTabs(self.anchor);
}

- (void)finish:(NSData *)data error:(NSString *)reason {
  if (self.objectGroup) {
    [self inspection:@"Runtime.releaseObjectGroup" params:@{@"objectGroup" : self.objectGroup}];
    self.objectGroup = nil;
  }
  Response done = self.response;
  self.response = nil;
  self.pending = nil;
  self.generation++;
  if (self.activity) {
    self.activity = nil;
    if (self.strip.superview)
      refreshTabs(self.anchor);
  }
  if (done)
    done(data, reason);
}
- (void)cancel:(NSString *)reason {
  [self finish:nil error:reason];
}
- (void)result:(id)value {
  NSData *data = jsonData(value ?: NSNull.null);
  [self finish:data error:(data ? nil : @"Cannot serialize Chromium response")];
}
- (BOOL)send:(NSString *)method params:(NSDictionary *)params {
  self.serial = self.serial % 500000000 + 1;
  NSData *request = jsonData(@{@"id" : @(self.serial), @"method" : method, @"params" : params});
  BOOL sent = host && request && host->send_dev_tools_message(host, request.bytes, request.length);
  if (!sent)
    [self cancel:@"Chromium rejected the command"];
  return sent;
}
- (void)startObserving {
  [self send:@"Runtime.enable" params:@{}];
  [self send:@"Network.enable" params:@{}];
}
- (void)call:(NSString *)method params:(NSDictionary *)params done:(Completion)completion {
  if (!self.response || self.paused || !host)
    return;
  self.pending = completion;
  [self send:method params:params];
}
- (void)received:(NSDictionary *)result error:(NSString *)error {
  Completion callback = self.pending;
  self.pending = nil;
  // Leave CEF's observer before sending a follow-up or closing the page.
  NSUInteger generation = self.generation;
  dispatch_async(dispatch_get_main_queue(), ^{
    if (self.generation != generation || self.paused || !self.response)
      return;
    callback(result, error);
  });
}
- (void)observe:(NSString *)event info:(NSDictionary *)info {
  if ([event hasPrefix:@"Overlay."]) {
    if (!self.picking)
      return;
    if ([event isEqual:@"Overlay.inspectNodeRequested"])
      self.picked = info[@"backendNodeId"];
    dispatch_async(dispatch_get_main_queue(), ^{
      [self stopPicking];
    });
  } else if ([event isEqual:@"Runtime.consoleAPICalled"]) {
    NSMutableArray *args = [NSMutableArray array];
    for (NSDictionary *item in info[@"args"]) {
      id value = item[@"value"] ?: item[@"description"];
      if (value)
        [args addObject:shortText([value isKindOfClass:NSString.class] ? value : literal(value))];
      if (args.count == 8)
        break;
    }
    append(self.console, @{
      @"type" : info[@"type"] ?: @"log",
      @"text" : shortText([args componentsJoinedByString:@" "])
    });
  } else if ([event isEqual:@"Runtime.exceptionThrown"]) {
    NSDictionary *detail = info[@"exceptionDetails"];
    append(self.console, @{
      @"type" : @"exception",
      @"text" : shortText(detail[@"exception"][@"description"] ?: detail[@"text"])
    });
  } else if ([event isEqual:@"Network.responseReceived"]) {
    NSDictionary *res = info[@"response"];
    NSURLComponents *url = [NSURLComponents componentsWithString:res[@"url"] ?: @""];
    url.query = nil;
    url.fragment = nil;
    url.user = nil;
    url.password = nil;
    append(self.network, @{
      @"requestId" : info[@"requestId"] ?: @"",
      @"status" : res[@"status"] ?: @0,
      @"url" : shortText(url.string)
    });
  } else if ([event isEqual:@"Network.loadingFailed"]) {
    append(self.network,
           @{@"requestId" : info[@"requestId"] ?: @"", @"error" : shortText(info[@"errorText"])});
  }
}

- (void)simple:(NSString *)method params:(NSDictionary *)params {
  [self call:method
      params:params
        done:^(NSDictionary *result, NSString *error) {
          if (error)
            [self cancel:error];
          else
            [self result:result];
        }];
}
- (void)evaluate:(NSString *)expression done:(void (^)(id))done {
  [self call:@"Runtime.evaluate"
      params:@{@"expression" : expression, @"awaitPromise" : @YES, @"returnByValue" : @YES}
        done:^(NSDictionary *result, NSString *error) {
          NSDictionary *exception = result[@"exceptionDetails"];
          if (error || exception) {
            [self cancel:error ?: exception[@"exception"][@"description"] ?: exception[@"text"] ?: @"JavaScript failed"];
            return;
          }
          done(result[@"result"][@"value"] ?: result[@"result"][@"unserializableValue"] ?: NSNull.null);
        }];
}
- (void)waitFor:(NSString *)selector text:(BOOL)text {
  if (!self.response || !browser)
    return;
  NSUInteger generation = self.generation;
  void (^retry)(void) = ^{
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 80 * NSEC_PER_MSEC), dispatch_get_main_queue(),
                   ^{
                     if (self.generation == generation)
                       [self waitFor:selector text:text];
                   });
  };
  if (browser->is_loading(browser)) {
    retry();
    return;
  }
  NSString *js = @"document.readyState === 'complete' && location.href !== 'about:blank'";
  if (selector) {
    js = text ? [NSString
                    stringWithFormat:@"!!document.body?.innerText.includes(%@)", literal(selector)]
              : [NSString
                    stringWithFormat:@"Array.from(document.querySelectorAll(%@)).some(e=>e."
                                     @"checkVisibility({opacityProperty:true,visibilityProperty:"
                                     @"true})&&e.getClientRects().length>0)",
                                     literal(selector)];
  }
  [self evaluate:js
            done:^(id value) {
              if ([value isEqual:@YES])
                [self result:@YES];
              else
                retry();
            }];
}
- (void)point:(NSArray *)point hover:(BOOL)hover {
  if (![point isKindOfClass:NSArray.class] || point.count != 2 ||
      ![point[0] isKindOfClass:NSNumber.class] || ![point[1] isKindOfClass:NSNumber.class]) {
    [self cancel:@"No visible target. Check the snapshot and any overlays."];
    return;
  }
  NSMutableDictionary *p =
      [@{@"x" : point[0], @"y" : point[1], @"type" : @"mouseMoved"} mutableCopy];
  if (hover) {
    [self simple:@"Input.dispatchMouseEvent" params:p];
    return;
  }
  p[@"type"] = @"mousePressed";
  p[@"button"] = @"left";
  p[@"clickCount"] = @1;
  [self call:@"Input.dispatchMouseEvent"
      params:p
        done:^(NSDictionary *r, NSString *error) {
          if (error) {
            [self cancel:error];
            return;
          }
          p[@"type"] = @"mouseReleased";
          [self simple:@"Input.dispatchMouseEvent" params:p];
        }];
}

// Resolve once. Both CSS selectors and snapshot references pass the
// same visibility and hit tests before dispatching native Chromium input.
- (void)element:(NSString *)selector action:(NSString *)action value:(NSString *)value {
  BOOL node = [selector hasPrefix:@"@"];
  NSNumber *ref = node ? number([selector substringFromIndex:1], 1, INT_MAX) : nil;
  if (node && !ref) {
    [self cancel:@"Expected @ followed by the snapshot node id"];
    return;
  }
  NSString *expression =
      [NSString stringWithFormat:@"document.querySelector(%@)", literal(selector)];
  NSString *group = [NSString stringWithFormat:@"moonship-%lu", (unsigned long)self.generation];
  self.objectGroup = group;
  NSDictionary *params = node ? @{@"backendNodeId" : ref, @"objectGroup" : group}
                              : @{@"expression" : expression, @"objectGroup" : group};
  [self call:node ? @"DOM.resolveNode" : @"Runtime.evaluate"
      params:params
        done:^(NSDictionary *r, NSString *error) {
          NSString *obj = r[node ? @"object" : @"result"][@"objectId"];
          if (error || !obj || r[@"exceptionDetails"]) {
            [self cancel:error
                             ?: (r[@"exceptionDetails"]
                                     ? @"Invalid selector"
                                     : @"No matching element. Take a fresh snapshot.")];
            return;
          }
          NSString *fn =
              @"function(op,v){"
               "const e=this;if(!e.isConnected)throw Error('Element no longer on page');"
               "if(op==='text')return (e.innerText??e.textContent?? '').slice(0,131072);"
               "e.scrollIntoView({block:'center',inline:'center',behavior:'instant'});"
               "if(!e.checkVisibility({opacityProperty:true,visibilityProperty:true}))throw "
               "Error('Element is hidden');"
               "if(op!=='hover' && "
               "(e.matches(':disabled')||e.closest('[aria-disabled=true]')))throw Error('Element "
               "is disabled');"
               "const "
               "r=e.getBoundingClientRect(),x=(Math.max(0,r.left)+Math.min(innerWidth,r.right))/2,"
               "y=(Math.max(0,r.top)+Math.min(innerHeight,r.bottom))/2;"
               "if(!e.contains(e.getRootNode().elementFromPoint(x,y)))throw Error('Element is "
               "covered');"
               "if(op==='fill'){"
               " if(e.readOnly||!e.matches('textarea,input:is([type=text],[type=email],[type=url],["
               "type=tel],[type=search],[type=password],:not([type]))'))throw Error('Expected an "
               "editable text field');"
               " e.focus();if(!e.matches(':focus'))throw Error('Could not focus the field');"
               " e.select();return true;}"
               "if(op==='select'){"
               " if(!(e instanceof HTMLSelectElement))throw Error('Expected a select menu');"
               " const o=[...e.options].find(o=>o.value===v&&!o.matches(':disabled'));"
               " if(!o)throw Error('No enabled option with that value');"
               " e.value=v;for(const t of ['input','change'])e.dispatchEvent(new "
               "Event(t,{bubbles:true}));return true;}"
               "if(window!==top)throw Error('Use frame-specific coordinates for embedded frames');"
               "return [x,y]}";
          [self call:@"Runtime.callFunctionOn"
              params:@{
                @"objectId" : obj,
                @"functionDeclaration" : fn,
                @"arguments" : @[ @{@"value" : action}, @{@"value" : value ?: @""} ],
                @"returnByValue" : @YES
              }
              done:^(NSDictionary *result, NSString *err) {
                NSDictionary *exception = result[@"exceptionDetails"];
                if (err || exception) {
                  [self cancel:err ?: exception[@"exception"][@"description"] ?: @"Cannot use element"];
                  return;
                }
                id answer = result[@"result"][@"value"];
                if ([action isEqual:@"fill"]) {
                  if (value.length)
                    [self simple:@"Input.insertText" params:@{@"text" : value}];
                  else
                    [self key:@"Backspace"];
                } else if ([action isEqual:@"text"] || [action isEqual:@"select"])
                  [self result:answer];
                else
                  [self point:answer hover:[action isEqual:@"hover"]];
              }];
        }];
}
- (void)key:(NSString *)key {
  NSDictionary *codes = @{
    @"Enter" : @13,
    @"Tab" : @9,
    @"Escape" : @27,
    @"Backspace" : @8,
    @"Delete" : @46,
    @"ArrowLeft" : @37,
    @"ArrowUp" : @38,
    @"ArrowRight" : @39,
    @"ArrowDown" : @40,
    @"Home" : @36,
    @"End" : @35,
    @"PageUp" : @33,
    @"PageDown" : @34,
    @"Space" : @32
  };
  NSNumber *code = codes[key];
  if (!code) {
    [self cancel:@"Use type for text or cdp Input.dispatchKeyEvent for other keys"];
    return;
  }
  NSMutableDictionary *p = [@{
    @"type" : @"keyDown",
    @"key" : [key isEqual:@"Space"] ? @" " : key,
    @"code" : key,
    @"windowsVirtualKeyCode" : code
  } mutableCopy];
  if ([key isEqual:@"Enter"])
    p[@"text"] = @"\r";
  if ([key isEqual:@"Space"])
    p[@"text"] = @" ";
  [self call:@"Input.dispatchKeyEvent"
      params:p
        done:^(NSDictionary *r, NSString *error) {
          if (error) {
            [self cancel:error];
            return;
          }
          p[@"type"] = @"keyUp";
          [p removeObjectForKey:@"text"];
          [self simple:@"Input.dispatchKeyEvent" params:p];
        }];
}
- (void)snapshot {
  [self call:@"Accessibility.getFullAXTree"
      params:@{}
        done:^(NSDictionary *r, NSString *error) {
          if (error) {
            [self cancel:error];
            return;
          }
          NSMutableArray *nodes = [NSMutableArray array];
          for (NSDictionary *n in r[@"nodes"]) {
            if ([n[@"ignored"] boolValue] || !n[@"backendDOMNodeId"])
              continue;
            NSString *role = n[@"role"][@"value"];
            if ([role isEqual:@"InlineTextBox"] || [role isEqual:@"generic"])
              continue;
            NSMutableDictionary *entry = [@{
              @"id" : [NSString stringWithFormat:@"@%@", n[@"backendDOMNodeId"]],
              @"role" : role ?: @"",
              @"name" : shortText(n[@"name"][@"value"])
            } mutableCopy];
            for (NSDictionary *property in n[@"properties"]) {
              NSString *key = property[@"name"];
              if ([@[
                    @"disabled", @"checked", @"expanded", @"selected", @"focused", @"required",
                    @"pressed", @"readonly", @"invalid", @"level"
                  ] containsObject:key]) {
                id value = property[@"value"][@"value"];
                if (value && ![value isEqual:@"false"] && ![value isEqual:@NO])
                  entry[key] = value;
                else if ([@[ @"checked", @"expanded", @"selected", @"pressed" ] containsObject:key])
                  entry[key] = value;
              }
            }
            [nodes addObject:entry];
            if (nodes.count >= 2000)
              break;
          }
          [self result:nodes];
        }];
}
- (void)capturePNG:(NSDictionary *)params {
  NSUInteger generation = self.generation;
  [self call:@"Page.captureScreenshot"
      params:params
        done:^(NSDictionary *r, NSString *err) {
          if (err) {
            [self cancel:err];
            return;
          }
          dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
            @autoreleasepool {
              NSData *png = opaqueScreenshot(r[@"data"] ?: @"");
              dispatch_async(dispatch_get_main_queue(), ^{
                if (self.generation == generation && !self.paused)
                  [self finish:png error:(png ? nil : @"Screenshot unavailable")];
              });
            }
          });
        }];
}
- (void)describeSelection:(NSNumber *)node item:(NSMutableDictionary *)item {
  self.objectGroup = NSUUID.UUID.UUIDString;
  [self call:@"DOM.resolveNode"
      params:@{@"backendNodeId" : node, @"objectGroup" : self.objectGroup}
        done:^(NSDictionary *result, NSString *error) {
          NSString *object = result[@"object"][@"objectId"];
          if (!object || error) {
            [self result:item];
            return;
          }
          NSString *function =
              @"function(){const r=this.getBoundingClientRect(),s=getComputedStyle(this);"
               "const styles={}; for(const k of "
               "['display','color','backgroundColor','fontFamily','fontSize',"
               "'fontWeight','lineHeight','padding','margin','gap','borderRadius','alignItems','"
               "justifyContent'])"
               "styles[k]=s[k].slice(0,256);"
               "return {rect:{x:r.x,y:r.y,width:r.width,height:r.height},styles,"
               "viewport:{width:innerWidth,height:innerHeight}}}";
          [self call:@"Runtime.callFunctionOn"
              params:@{
                @"objectId" : object,
                @"functionDeclaration" : function,
                @"returnByValue" : @YES,
                @"objectGroup" : self.objectGroup
              }
              done:^(NSDictionary *details, NSString *failure) {
                NSDictionary *value = details[@"result"][@"value"];
                if (!failure && [value isKindOfClass:NSDictionary.class])
                  for (NSString *key in @[ @"rect", @"styles", @"viewport" ])
                    if ([value[key] isKindOfClass:NSDictionary.class])
                      item[key] = value[key];
                [self result:item];
              }];
        }];
}
- (void)run:(NSArray<NSString *> *)args reply:(Response)reply {
  if (self.response) {
    reply(nil, @"Page is busy");
    return;
  }
  NSString *op = args.firstObject;
  NSUInteger count = args.count;
  if (count == 2 && [op isEqual:@"release"]) {
    [self toggleControl];
    reply(nil, nil);
    return;
  }
  if (count == 2 && [op isEqual:@"close"]) {
    [self requestClose];
    reply(nil, nil);
    return;
  }
  self.response = reply;
  NSUInteger generation = ++self.generation;
  __weak Page *weak = self;
  // Fast commands finish before the status label would be readable.
  if ([@[
        @"click", @"fill", @"navigate", @"snapshot", @"screenshot", @"wait", @"wait-text",
        @"fullpage", @"text", @"eval"
      ] containsObject:op])
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 240 * NSEC_PER_MSEC), dispatch_get_main_queue(),
                   ^{
                     Page *p = weak;
                     if (p && p.generation == generation && p.response) {
                       p.activity = op;
                       refreshTabs(p.anchor);
                     }
                   });
  dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 25 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{
    Page *p = weak;
    if (p && p.generation == generation)
      [p cancel:@"Browser command timed out. Check the page before retrying."];
  });
  if (count == 2) {
    if ([op isEqual:@"text"]) {
      [self evaluate:@"document.body?.innerText.slice(0,131072)?? ''"
                done:^(id value) {
                  [self result:value];
                }];
      return;
    }
    if ([op isEqual:@"picked"]) {
      NSNumber *node = self.picked;
      if (!node) {
        [self cancel:self.picking
                         ? @"Waiting for the user to select an element"
                         : @"No element selected. Use the target button in the agent tab."];
        return;
      }
      [self call:@"DOM.describeNode"
          params:@{@"backendNodeId" : node, @"depth" : @0}
            done:^(NSDictionary *result, NSString *error) {
              NSDictionary *n = result[@"node"];
              if (error || !n) {
                [self cancel:@"Selection expired. Ask the user to select again."];
                return;
              }
              NSArray *attrs = n[@"attributes"];
              NSMutableDictionary *item = [@{
                @"id" : [NSString stringWithFormat:@"@%@", node],
                @"tag" : n[@"localName"] ?: @""
              } mutableCopy];
              for (NSUInteger i = 0; i + 1 < attrs.count; i += 2)
                if ([@[ @"id", @"role", @"aria-label", @"class", @"name", @"data-testid" ]
                        containsObject:attrs[i]])
                  item[[@"html-" stringByAppendingString:attrs[i]]] = shortText(attrs[i + 1]);
              [self describeSelection:node item:item];
            }];
      return;
    }
    if ([op isEqual:@"snapshot"]) {
      [self snapshot];
      return;
    }
    if ([op isEqual:@"console"]) {
      [self result:self.console];
      return;
    }
    if ([op isEqual:@"network"]) {
      [self result:self.network];
      return;
    }
    if ([op isEqual:@"screenshot"]) {
      [self capturePNG:@{@"format" : @"png", @"captureBeyondViewport" : @NO}];
      return;
    }
    if ([op isEqual:@"fullpage"]) {
      [self call:@"Page.getLayoutMetrics"
          params:@{}
            done:^(NSDictionary *metrics, NSString *error) {
              NSDictionary *size = metrics[@"cssContentSize"];
              double w = ceil([size[@"width"] doubleValue]),
                     h = ceil([size[@"height"] doubleValue]);
              if (error || w < 1 || h < 1 || w > 16384 || h > 16384 || w * h > 32000000) {
                [self cancel:error ?: @"Page too large. Use screenshot for the viewport."];
                return;
              }
              [self capturePNG:@{
                @"format" : @"png",
                @"captureBeyondViewport" : @YES,
                @"clip" : @{@"x" : @0, @"y" : @0, @"width" : @(w), @"height" : @(h), @"scale" : @1}
              }];
            }];
      return;
    }
    if ([op isEqual:@"wait"]) {
      [self waitFor:nil text:NO];
      return;
    }
    if ([op isEqual:@"show"])
      [self activate:NO];
    else if ([op isEqual:@"back"])
      browser->go_back(browser);
    else if ([op isEqual:@"forward"])
      browser->go_forward(browser);
    else if ([op isEqual:@"reload"])
      browser->reload(browser);
    else if ([op isEqual:@"stop"])
      browser->stop_load(browser);
    else if ([op isEqual:@"devtools"])
      [self inspect];
    else {
      [self cancel:@"See moonship browser help"];
      return;
    }
    [self finish:nil error:nil];
    return;
  }
  if (count == 3) {
    NSString *arg = args[2];
    if ([op isEqual:@"wait"] || [op isEqual:@"wait-text"]) {
      [self waitFor:arg text:[op isEqual:@"wait-text"]];
      return;
    }
    if ([op isEqual:@"click"] || [op isEqual:@"hover"] || [op isEqual:@"text"]) {
      [self element:arg action:op value:nil];
      return;
    }
    if ([op isEqual:@"type"]) {
      [self simple:@"Input.insertText" params:@{@"text" : arg}];
      return;
    }
    if ([op isEqual:@"key"]) {
      [self key:arg];
      return;
    }
    if ([op isEqual:@"eval"]) {
      [self evaluate:arg
                done:^(id value) {
                  [self result:value];
                }];
      return;
    }
    if ([op isEqual:@"navigate"] && webURL(arg)) {
      [self simple:@"Page.navigate" params:@{@"url" : arg}];
      return;
    }
    if ([op isEqual:@"viewport"] && [arg isEqual:@"reset"]) {
      [self simple:@"Emulation.clearDeviceMetricsOverride" params:@{}];
      return;
    }
  }
  if (count == 4 && ([op isEqual:@"fill"] || [op isEqual:@"select"])) {
    [self element:args[2] action:op value:args[3]];
    return;
  }
  if (count == 4 && [op isEqual:@"viewport"]) {
    NSNumber *width = number(args[2], 1, 4096), *height = number(args[3], 1, 4096);
    if (width && height) {
      [self simple:@"Emulation.setDeviceMetricsOverride"
            params:@{
              @"width" : width,
              @"height" : height,
              @"deviceScaleFactor" : @1,
              @"mobile" : @NO
            }];
      return;
    }
  }
  if (count == 4 && [op isEqual:@"scroll"]) {
    NSNumber *x = number(args[2], -100000, 100000), *y = number(args[3], -100000, 100000);
    if (x && y) {
      [self
          simple:@"Input.dispatchMouseEvent"
          params:@{@"type" : @"mouseWheel", @"x" : @50, @"y" : @50, @"deltaX" : x, @"deltaY" : y}];
      return;
    }
  }
  if ((count == 3 || count == 4) && [op isEqual:@"cdp"]) {
    id params = count == 3 ? @{}
                           : [NSJSONSerialization
                                 JSONObjectWithData:[args[3] dataUsingEncoding:NSUTF8StringEncoding]
                                            options:0
                                              error:NULL];
    if (![params isKindOfClass:NSDictionary.class]) {
      [self cancel:@"Expected a JSON object"];
      return;
    }
    if (!permitted(args[2], params)) {
      [self cancel:@"Method unavailable on this page"];
      return;
    }
    [self simple:args[2] params:params];
    return;
  }
  [self cancel:@"Invalid browser command or arguments. See moonship browser help"];
}
@end
