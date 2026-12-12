// Page-scoped operations over Chromium's DevTools channel. Neither HTTP
// debugging nor a browser-wide DevTools endpoint is exposed to clients.
#import "Page.h"
#import <ImageIO/ImageIO.h>

// Chrome can return a transparent surface for pages that rely on the
// browser's white canvas. Composite only the PNG, never change the DOM or
// override the site's colors. Leave raw CDP captures untouched.
static NSData *screenshot(NSString *encoded) {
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
- (void)finish:(NSData *)data error:(NSString *)reason {
  Response done = self.response;
  self.response = nil;
  self.pending = nil;
  self.generation++;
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
  self.serial++;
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
  if ([event isEqual:@"Runtime.consoleAPICalled"]) {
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
- (void)waitFor:(NSString *)selector {
  if (!self.response || !browser)
    return;
  NSUInteger generation = self.generation;
  void (^retry)(void) = ^{
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 80 * NSEC_PER_MSEC), dispatch_get_main_queue(),
                   ^{
                     if (self.generation == generation)
                       [self waitFor:selector];
                   });
  };
  if (browser->is_loading(browser)) {
    retry();
    return;
  }
  NSString *js =
      selector ? [NSString stringWithFormat:@"!!document.querySelector(%@)", literal(selector)]
               : @"document.readyState === 'complete' && location.href !== 'about:blank'";
  [self evaluate:js
            done:^(id value) {
              if ([value isEqual:@YES])
                [self result:@YES];
              else
                retry();
            }];
}
- (void)clickX:(NSNumber *)x y:(NSNumber *)y {
  if (![x isKindOfClass:NSNumber.class] || ![y isKindOfClass:NSNumber.class]) {
    [self cancel:@"Element is not visible"];
    return;
  }
  NSMutableDictionary *p =
      [@{@"x" : x, @"y" : y, @"type" : @"mousePressed", @"button" : @"left", @"clickCount" : @1}
          mutableCopy];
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
- (void)click:(NSString *)selector {
  if ([selector hasPrefix:@"@"]) {
    NSNumber *node = number([selector substringFromIndex:1], 1, INT_MAX);
    if (!node) {
      [self cancel:@"Expected @ followed by the snapshot node id"];
      return;
    }
    NSDictionary *p = @{@"backendNodeId" : node};
    [self call:@"DOM.scrollIntoViewIfNeeded"
        params:p
          done:^(NSDictionary *r, NSString *err) {
            if (err) {
              [self cancel:err];
              return;
            }
            [self call:@"DOM.getBoxModel"
                params:p
                  done:^(NSDictionary *result, NSString *error) {
                    NSArray *pts = result[@"model"][@"content"];
                    if (error || pts.count != 8) {
                      [self cancel:error ?: @"Element has no layout"];
                      return;
                    }
                    [self clickX:@(([pts[0] doubleValue] + [pts[4] doubleValue]) / 2)
                               y:@(([pts[1] doubleValue] + [pts[5] doubleValue]) / 2)];
                  }];
          }];
  } else {
    NSString *js = [NSString
        stringWithFormat:@"(()=>{const e=document.querySelector(%@);if(!e)return null;"
                          "e.scrollIntoView({block:'center',inline:'center',behavior:'instant'});"
                          "const r=e.getBoundingClientRect(),x=r.x+r.width/2,y=r.y+r.height/2;"
                          "return e.contains(document.elementFromPoint(x,y))?[x,y]:null})()",
                         literal(selector)];
    [self evaluate:js
              done:^(id value) {
                if (![value isKindOfClass:NSArray.class] || [value count] != 2) {
                  [self cancel:@"No visible match"];
                  return;
                }
                [self clickX:value[0] y:value[1]];
              }];
  }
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
            [nodes addObject:@{
              @"id" : [NSString stringWithFormat:@"@%@", n[@"backendDOMNodeId"]],
              @"role" : role ?: @"",
              @"name" : shortText(n[@"name"][@"value"])
            }];
            if (nodes.count >= 2000)
              break;
          }
          [self result:nodes];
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
  dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 25 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{
    Page *p = weak;
    if (p && p.generation == generation)
      [p cancel:@"Browser command timed out. Check the page before retrying."];
  });
  if (count == 2) {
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
      [self call:@"Page.captureScreenshot"
          params:@{@"format" : @"png", @"captureBeyondViewport" : @NO}
            done:^(NSDictionary *r, NSString *err) {
              if (err) {
                [self cancel:err];
                return;
              }
              dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
                @autoreleasepool {
                  NSData *png = screenshot(r[@"data"] ?: @"");
                  dispatch_async(dispatch_get_main_queue(), ^{
                    if (self.generation == generation && !self.paused)
                      [self finish:png error:(png ? nil : @"Screenshot unavailable")];
                  });
                }
              });
            }];
      return;
    }
    if ([op isEqual:@"wait"]) {
      [self waitFor:nil];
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
    if ([op isEqual:@"wait"]) {
      [self waitFor:arg];
      return;
    }
    if ([op isEqual:@"click"]) {
      [self click:arg];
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
