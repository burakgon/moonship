// Page-scoped operations over Chromium's DevTools channel. Neither HTTP
// debugging nor a browser-wide DevTools endpoint is exposed to clients.
#import "Page.h"
#import <ImageIO/ImageIO.h>
#include <errno.h>
#include <signal.h>

// Chrome can return a transparent surface for pages that rely on the
// browser's white canvas. Composite only the PNG, never change the DOM or
// override the site's colors. Leave raw CDP captures untouched.
NSData *opaqueScreenshot(NSString *encoded) {
  if (![encoded isKindOfClass:NSString.class])
    return nil;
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

static NSString *literal(id s) {
  NSData *data = jsonData(s);
  return data ? [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] : @"";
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

// Where a call of the console came from: the top of its stack.
static NSString *sourceOf(NSDictionary *stack) {
  NSArray *frames = [stack isKindOfClass:NSDictionary.class] ? stack[@"callFrames"] : nil;
  NSDictionary *top = [frames isKindOfClass:NSArray.class] ? frames.firstObject : nil;
  if (![top isKindOfClass:NSDictionary.class] || ![top[@"url"] isKindOfClass:NSString.class] || ![top[@"url"] length])
    return @"";
  return [NSString stringWithFormat:@"%@:%.0f", top[@"url"], pageNumber(top[@"lineNumber"]) + 1];
}

static NSString *shortText(id s) {
  return pageText(s, 2048) ?: @"";
}

// Tells whether a frame plays sound: an audio or video element playing,
// not muted and loud enough, or a Web Audio context running. Each frame
// of the page's own process says so through a binding; a frame of
// another site, in a process of its own, is not heard, though muting the
// page silences it too.
static NSString *const soundScript =
    @"(() => { if (window.__moonshipHeard) return; window.__moonshipHeard = 1;"
    @"const send = window.__moonshipSound; if (typeof send !== 'function') return;"
    @"let said = null; const contexts = new Set();"
    @"const check = () => { let on = false;"
    @"for (const m of document.querySelectorAll('video, audio'))"
    @"  if (!m.paused && !m.ended && !m.muted && m.volume > 0 && m.readyState > 1) { on = true; break; }"
    @"if (!on) for (const c of contexts) if (c.state === 'running') { on = true; break; }"
    @"if (on !== said) { said = on; try { send(on ? '1' : '0'); } catch (e) {} } };"
    @"for (const e of ['play', 'playing', 'pause', 'ended', 'volumechange', 'emptied'])"
    @"  document.addEventListener(e, () => setTimeout(check, 0), true);"
    @"for (const name of ['AudioContext', 'webkitAudioContext']) { const A = window[name];"
    @"  if (typeof A !== 'function') continue;"
    @"  window[name] = new Proxy(A, { construct(target, args, newTarget) {"
    @"    const c = Reflect.construct(target, args, newTarget); contexts.add(c);"
    @"    c.addEventListener('statechange', () => { if (c.state === 'closed') contexts.delete(c); check(); });"
    @"    setTimeout(check, 0); return c; } }); }"
    @"})()";

// What an agent needs of an element pointed at, as Orca's Design Mode
// gathers it (src/main/browser/element-grab/browser-grab-payload.ts): its
// selector, text, HTML and the attributes that are safe to share, its
// accessible role and name, the styles that matter and are not the
// defaults, where it lies and the elements around it. It runs in a world of
// Moonship's own, which the page's own scripts do not reach, and reads the
// document and window the element is of: a frame's, for one in a frame. Left out:
// values of fields and text areas, scripts and handlers, every data-
// attribute of the copy, srcset, poster and formaction, and what looks like
// a secret: a key of a known shape, a JSON web token, an Authorization
// line; addresses lose their query, those in styles too.
static NSString *const elementScript =
    @"function () { const el = this; const doc = el.ownerDocument || document, win = doc.defaultView || window;"
    @"const cs = win.getComputedStyle(el); const r = el.getBoundingClientRect();"
    @"const clip = (s, n) => { s = String(s || ''); return s.length > n ? s.slice(0, n) + '…' : s; };"
    @"const hide = s => String(s || '').replace(/\\b(Authorization\\s*:\\s*)(?:(?:Bearer|Basic|Token)\\s+)?\\S+/gi, '$1[hidden]')"
    @"  .replace(/\\b(eyJ[\\w-]{8,}\\.[\\w-]{8,}\\.[\\w-]{8,}|sk-[A-Za-z0-9_-]{16,}|[sr]k_(?:live|test)_[A-Za-z0-9]{10,}|gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z_-]{35}|glpat-[0-9A-Za-z_-]{20,}|npm_[A-Za-z0-9]{36}|xox[abpr]-[A-Za-z0-9-]{10,})\\b/g, '[hidden]');"
    @"const secret = /(token|secret|passw|api[_-]?key|auth|session|cookie|bearer|csrf)/i;"
    @"const plain = u => { try { const a = new URL(u, doc.baseURI); a.search = ''; a.hash = ''; a.username = ''; a.password = ''; return a.href; } catch (e) { return ''; } };"
    @"const unquery = s => String(s || '').replace(/url\\(\\s*(['\"]?)([^'\")]*)\\1\\s*\\)/gi, (m, q, u) => 'url(' + q + plain(u) + q + ')');"
    @"const esc = s => CSS.escape(s);"
    @"const scope = el.getRootNode && el.getRootNode().querySelectorAll ? el.getRootNode() : doc;"
    @"const selector = (() => { if (el.id && scope.querySelectorAll('#' + esc(el.id)).length === 1) return '#' + esc(el.id);"
    @"  const parts = []; let n = el;"
    @"  while (n && n.nodeType === 1 && n !== doc.documentElement && parts.length < 7) {"
    @"    if (n.id && scope.querySelectorAll('#' + esc(n.id)).length === 1) { parts.unshift('#' + esc(n.id)); break; }"
    @"    let p = n.localName; const cls = [...n.classList].filter(c => c.length < 40 && !/^(is-|has-|active|hover|focus|selected)/.test(c)).slice(0, 2);"
    @"    if (cls.length) p += '.' + cls.map(esc).join('.');"
    @"    const kin = n.parentElement ? [...n.parentElement.children].filter(c => c.localName === n.localName) : [];"
    @"    if (kin.length > 1) p += ':nth-of-type(' + (kin.indexOf(n) + 1) + ')';"
    @"    parts.unshift(p); n = n.parentElement; }"
    @"  return clip(parts.join(' > '), 700); })();"
    @"const keep = ['id', 'class', 'name', 'type', 'role', 'href', 'src', 'alt', 'title', 'placeholder', 'for', 'action', 'method'];"
    @"const attributes = {};"
    @"for (const a of el.attributes) { if (!keep.includes(a.name) && !a.name.startsWith('aria-') && !a.name.startsWith('data-test')) continue;"
    @"  if (secret.test(a.name) || Object.keys(attributes).length >= 24) continue;"
    @"  attributes[a.name] = clip(hide(['href', 'src', 'action'].includes(a.name) ? plain(a.value) : a.value), 200); }"
    @"const copy = el.cloneNode(true);"
    @"for (const n of [copy, ...copy.querySelectorAll('*')]) {"
    @"  for (const a of [...n.attributes]) if (/^(on|data-)/i.test(a.name) || /^(value|srcset|poster|formaction)$/i.test(a.name) || secret.test(a.name) || (a.name === 'style' && a.value.length > 300)) n.removeAttribute(a.name);"
    @"    else if (['href', 'src', 'action'].includes(a.name)) n.setAttribute(a.name, plain(a.value));"
    @"    else if (a.name === 'style') n.setAttribute(a.name, unquery(a.value));"
    @"  if (n.localName === 'script' || n.localName === 'style' || n.localName === 'textarea') n.textContent = '';"
    @"  if (n.localName === 'path') n.removeAttribute('d'); }"
    @"const names = ['display', 'position', 'width', 'height', 'margin', 'padding', 'color', 'background-color', 'background-image', 'border', 'border-radius', 'font-family', 'font-size', 'font-weight', 'line-height', 'letter-spacing', 'text-align', 'gap', 'flex-direction', 'align-items', 'justify-content', 'grid-template-columns', 'z-index', 'opacity', 'box-shadow', 'overflow', 'cursor'];"
    @"const plainValues = new Set(['auto', 'normal', 'none', 'static', '0px', 'rgba(0, 0, 0, 0)', 'transparent', 'start', 'visible', '1', 'row', 'stretch']);"
    @"const styles = {}; for (const name of names) { const v = cs.getPropertyValue(name); if (v && !plainValues.has(v)) styles[name] = clip(hide(unquery(v)), 200); }"
    @"const text = clip(hide((el.innerText || el.textContent || '').replace(/\\s+/g, ' ').trim()), 200);"
    @"const roles = { a: 'link', button: 'button', input: 'textbox', select: 'combobox', textarea: 'textbox', img: 'img', h1: 'heading', h2: 'heading', h3: 'heading', h4: 'heading', nav: 'navigation', main: 'main', form: 'form', ul: 'list', ol: 'list', li: 'listitem', table: 'table', dialog: 'dialog' };"
    @"const role = clip(el.getAttribute('role') || (el.localName === 'input' && ['checkbox', 'radio', 'button', 'submit'].includes(el.type) ? (el.type === 'submit' ? 'button' : el.type) : roles[el.localName] || ''), 60);"
    @"const label = el.labels && el.labels[0] ? el.labels[0].innerText : '';"
    @"const name = clip(hide(el.getAttribute('aria-label') || el.getAttribute('alt') || label || el.getAttribute('title') || el.getAttribute('placeholder') || text), 120);"
    @"const around = []; for (let n = el.parentElement; n && around.length < 8 && n !== doc.documentElement; n = n.parentElement) around.unshift(n.localName + (n.id ? '#' + clip(n.id, 40) : ''));"
    // Where it lies in the view of the page on top: the place of each frame
    // it is in is added, as long as the frame above lets it be read; where
    // one does not, it has no picture rather than a wrong one.
    @"let top = win, ox = 0, oy = 0, placed = true;"
    @"try { for (let w = win; w.parent && w.parent !== w; w = w.parent) { const f = w.frameElement; if (!f) { placed = false; break; }"
    @"  const fr = f.getBoundingClientRect(), fs = w.parent.getComputedStyle(f);"
    @"  ox += fr.x + f.clientLeft + (parseFloat(fs.paddingLeft) || 0); oy += fr.y + f.clientTop + (parseFloat(fs.paddingTop) || 0); top = w.parent; } } catch (e) { placed = false; }"
    @"return { tag: el.localName, selector, text, html: clip(hide(copy.outerHTML), 4096), attributes, role, name, styles, path: around.join(' > '),"
    @"  rect: { x: r.x + ox, y: r.y + oy, width: r.width, height: r.height }, scroll: { x: top.scrollX, y: top.scrollY },"
    @"  viewport: placed ? { width: top.innerWidth, height: top.innerHeight } : { width: 0, height: 0 },"
    @"  url: clip(plain(doc.URL), 2048), title: clip(hide(doc.title), 200) }; }";

// Where the pictures of elements go: a folder of this run's own, in this
// user's temporary folder.
static NSString *elementFolderPath(void) {
  return [NSTemporaryDirectory()
      stringByAppendingPathComponent:[NSString stringWithFormat:@"moonship-elements-%d", getpid()]];
}
static NSString *elementFolder(void) {
  NSString *folder = elementFolderPath();
  [NSFileManager.defaultManager createDirectoryAtPath:folder
                          withIntermediateDirectories:YES
                                           attributes:@{NSFilePosixPermissions : @0700}
                                                error:nil];
  return folder;
}
// An element's picture, where it is one of this run's.
static void removePicture(id path) {
  if ([path isKindOfClass:NSString.class] && [path length] &&
      [[path stringByDeletingLastPathComponent] isEqual:elementFolderPath()])
    [NSFileManager.defaultManager removeItemAtPath:path error:nil];
}
void forgetElementFolder(void) {
  [NSFileManager.defaultManager removeItemAtPath:elementFolderPath() error:nil];
}
// The folders of Apps that are gone: their pictures stayed when they died.
void forgetDeadElementFolders(void) {
  NSString *temporary = NSTemporaryDirectory();
  dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^{
    NSFileManager *files = NSFileManager.defaultManager;
    for (NSString *name in [files contentsOfDirectoryAtPath:temporary error:nil]) {
      if (![name hasPrefix:@"moonship-elements-"])
        continue;
      NSString *digits = [name substringFromIndex:18];
      NSScanner *scan = [NSScanner scannerWithString:digits];
      int pid = 0;
      if (!digits.length || digits.length > 9 || ![scan scanInt:&pid] || !scan.isAtEnd || pid <= 0 ||
          pid == getpid())
        continue;
      // Alive, or another user's to tell: left alone.
      if (kill(pid, 0) == 0 || errno != ESRCH)
        continue;
      [files removeItemAtPath:[temporary stringByAppendingPathComponent:name] error:nil];
    }
  });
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
  refreshTabs(self);
  if (self.pickingMany) {
    self.pickingMany = NO;
    notifyWindow(self.number, PageElements);
  }
}
- (void)armPicking {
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
}
// Point at one element after another, each kept with what an agent needs,
// until Done, Escape or the same command again.
- (void)pickElements {
  if (self.picking) {
    [self stopPicking];
    return;
  }
  self.picking = YES;
  self.pickingMany = YES;
  [self armPicking];
  refreshTabs(self);
  notifyWindow(self.number, PageElements);
}
// A DevTools method of the window's own, answered to `done` on the main
// thread: its ids are apart from an agent's and from inspection's.
// An answer over `limit` bytes is not parsed: `done` hears "too large".
- (void)ask:(NSString *)method
     params:(NSDictionary *)params
      limit:(NSUInteger)limit
       done:(Completion)done {
  static int next;
  next = next % 90000000 + 1;
  int serial = 1100000000 + next;
  // A value JSON cannot hold is not sent: jsonData answers nil for it.
  NSData *message = jsonData(@{@"id" : @(serial), @"method" : method, @"params" : params});
  if (!self.calls)
    self.calls = [NSMutableDictionary dictionary];
  if (!self.callLimits)
    self.callLimits = [NSMutableDictionary dictionary];
  if (self.gone || !host || !message || !host->send_dev_tools_message(host, message.bytes, message.length)) {
    done(nil, self.gone ? @"closed" : @"Chromium rejected the command");
    return;
  }
  self.calls[@(serial)] = done;
  self.callLimits[@(serial)] = @(limit);
  // A renderer that hangs or dies answers nothing: in 15 seconds the call
  // ends as unanswered, and an answer after that finds no one waiting.
  __weak Page *weak = self;
  dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 15 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{
    [weak answered:serial result:nil error:@"no answer"];
  });
}
- (void)answerAll:(NSString *)why {
  NSArray<NSNumber *> *waiting = self.calls.allKeys;
  for (NSNumber *serial in waiting)
    [self answered:serial.intValue result:nil error:why];
}
- (NSUInteger)limitOf:(int)serial {
  NSNumber *limit = self.callLimits[@(serial)];
  return limit ? limit.unsignedIntegerValue : 32 * 1024 * 1024;
}
- (void)answered:(int)serial result:(NSDictionary *)result error:(NSString *)error {
  Completion done = self.calls[@(serial)];
  [self.calls removeObjectForKey:@(serial)];
  [self.callLimits removeObjectForKey:@(serial)];
  if (done)
    dispatch_async(dispatch_get_main_queue(), ^{
      guarded(self, ^{
        done(result, error);
      }, nil);
    });
}
// What it shows of the element of `node` now, its picture cut from the
// page as it is seen. Its script runs in a world of Moonship's own in a
// frame of the page, where the page's changes to prototypes and globals do
// not reach: the frames are tried in turn, the main one first, until one
// holds the element.
- (void)keepElement:(NSNumber *)node {
  if (self.gone)
    return;
  if (self.elements.count >= 32) {
    browserNotice(self, @"32 elements are pointed at: send them before pointing at more.");
    return;
  }
  [self ask:@"Page.getFrameTree"
       params:@{}
        limit:1024 * 1024
         done:^(NSDictionary *tree, NSString *error) {
           NSMutableArray<NSString *> *frames = [NSMutableArray array];
           NSMutableArray *walk = [NSMutableArray array];
           if (pageObject(tree[@"frameTree"]))
             [walk addObject:tree[@"frameTree"]];
           while (walk.count && frames.count < 16) {
             NSDictionary *at = pageObject(walk.firstObject);
             [walk removeObjectAtIndex:0];
             NSString *frame = pageText(pageObject(at[@"frame"])[@"id"], 256);
             if (frame.length)
               [frames addObject:frame];
             id children = at[@"childFrames"];
             if ([children isKindOfClass:NSArray.class] && walk.count < 64)
               [walk addObjectsFromArray:children];
           }
           // A group of its own for each press: one released does not
           // take the object of another press under way.
           static unsigned presses;
           NSString *group = [NSString stringWithFormat:@"moonship-element-%u", ++presses];
           [self keepElement:node frames:frames at:0 group:group];
         }];
}
- (void)keepElement:(NSNumber *)node
             frames:(NSArray<NSString *> *)frames
                 at:(NSUInteger)at
              group:(NSString *)group {
  if (self.gone)
    return;
  if (at >= frames.count) {
    [self dropElement];
    return;
  }
  void (^next)(void) = ^{
    [self keepElement:node frames:frames at:at + 1 group:group];
  };
  [self ask:@"Page.createIsolatedWorld"
       params:@{@"frameId" : frames[at], @"worldName" : @"Moonship elements"}
        limit:16 * 1024
         done:^(NSDictionary *world, NSString *error) {
           id context = world[@"executionContextId"];
           if (![context isKindOfClass:NSNumber.class]) {
             next();
             return;
           }
           [self ask:@"DOM.resolveNode"
                params:@{@"backendNodeId" : node, @"executionContextId" : context, @"objectGroup" : group}
                 limit:64 * 1024
                  done:^(NSDictionary *found, NSString *error) {
                    NSString *object = pageText(pageObject(found[@"object"])[@"objectId"], 1024);
                    if (!object.length) {
                      next();
                      return;
                    }
                    [self ask:@"Runtime.callFunctionOn"
                         params:@{@"objectId" : object, @"functionDeclaration" : elementScript, @"returnByValue" : @YES}
                          limit:ElementAnswer
                           done:^(NSDictionary *result, NSString *error) {
                             [self inspection:@"Runtime.releaseObjectGroup" params:@{@"objectGroup" : group}];
                             NSMutableDictionary *entry = elementEntry(pageObject(result[@"result"])[@"value"]);
                             if (entry)
                               [self keepElement:entry picture:YES];
                             else
                               [self dropElement];
                           }];
                  }];
         }];
}
// An element pressed but left out: its answer was over its limit, or could
// not be read. The card says how many.
- (void)dropElement {
  if (self.gone)
    return;
  self.elementsDropped++;
  tellState(self);
  notifyWindow(self.number, PageElements);
}
- (void)keepElement:(NSMutableDictionary *)entry picture:(BOOL)picture {
  entry[@"note"] = @"";
  entry[@"picture"] = @"";
  static int counter;
  entry[@"number"] = @(++counter);
  void (^keep)(void) = ^{
    if (self.elements.count < 32)
      [self.elements addObject:entry];
    notifyWindow(self.number, PageElements);
  };
  NSDictionary *clip = picture ? elementClip(entry) : nil;
  if (!clip) {
    keep();
    return;
  }
  [self ask:@"Page.captureScreenshot"
       params:@{@"format" : @"png", @"clip" : clip}
        limit:8 * 1024 * 1024
         done:^(NSDictionary *shot, NSString *error) {
           if (self.gone)
             return;
           NSString *data = pageText(shot[@"data"], NSUIntegerMax);
           NSData *png = data ? [[NSData alloc] initWithBase64EncodedString:data options:0] : nil;
           if (png.length && png.length <= 4 * 1024 * 1024) {
             NSString *path = [elementFolder() stringByAppendingPathComponent:
                 [NSString stringWithFormat:@"element-%d-%@.png", self.number, entry[@"number"]]];
             if ([NSFileManager.defaultManager createFileAtPath:path
                                                       contents:png
                                                     attributes:@{NSFilePosixPermissions : @0600}])
               entry[@"picture"] = path;
           }
           keep();
         }];
}
// The list emptied, as when its elements went to an agent: their pictures
// stay for the agent to read, until the page closes or Moonship quits.
- (void)clearElements {
  [self.elements removeAllObjects];
  self.elementsDropped = 0;
  tellState(self);
  notifyWindow(self.number, PageElements);
}
// The list thrown away, the pictures of what it held with it.
- (void)discardElements {
  for (NSDictionary *element in self.elements)
    removePicture(element[@"picture"]);
  [self clearElements];
}
- (void)forgetElement:(int)number {
  NSIndexSet *at = [self.elements indexesOfObjectsPassingTest:^BOOL(NSDictionary *e, NSUInteger i, BOOL *stop) {
    return [e[@"number"] intValue] == number;
  }];
  for (NSDictionary *element in [self.elements objectsAtIndexes:at])
    removePicture(element[@"picture"]);
  [self.elements removeObjectsAtIndexes:at];
  notifyWindow(self.number, PageElements);
}
// Every picture of the page's, sent ones too: it closed.
- (void)forgetPictures {
  NSString *folder = elementFolderPath();
  NSString *prefix = [NSString stringWithFormat:@"element-%d-", self.number];
  for (NSString *name in [NSFileManager.defaultManager contentsOfDirectoryAtPath:folder error:nil])
    if ([name hasPrefix:prefix])
      removePicture([folder stringByAppendingPathComponent:name]);
}
- (void)addError:(NSString *)kind text:(NSString *)text where:(NSString *)where {
  if (!self.errors)
    self.errors = [NSMutableArray array];
  if (self.errors.count >= 50)
    [self.errors removeObjectAtIndex:0];
  [self.errors addObject:@{@"kind" : kind, @"text" : shortText(text), @"where" : shortText(where ?: @"")}];
  self.errorCount++;
  tellState(self);
}
- (void)loadStarted {
  BOOL changed = self.errorCount || self.sounding.count;
  [self.errors removeAllObjects];
  self.errorCount = 0;
  [self.sounding removeAllObjects];
  if (changed)
    tellState(self);
}
- (NSDictionary *)state {
  BOOL sound = NO;
  for (NSNumber *on in self.sounding.allValues)
    sound |= on.boolValue;
  return @{
    @"profile" : self.profile ?: @"default",
    @"muted" : @(host && host->is_audio_muted(host)),
    @"sound" : @(sound),
    @"errors" : @(self.errorCount),
    @"elements" : @(self.elements.count),
    @"dropped" : @(self.elementsDropped),
    @"pointing" : @(self.pickingMany)
  };
}
- (void)pickElement {
  if (self.picking) {
    [self stopPicking];
    return;
  }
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
  refreshTabs(self);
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
  self.sounding = [NSMutableDictionary dictionary];
  self.elements = [NSMutableArray array];
  self.errors = [NSMutableArray array];
  [self inspection:@"Log.enable" params:@{}];
  [self inspection:@"Runtime.addBinding" params:@{@"name" : @"__moonshipSound"}];
  [self inspection:@"Page.addScriptToEvaluateOnNewDocument"
            params:@{@"source" : soundScript, @"runImmediately" : @YES}];
}
- (void)call:(NSString *)method params:(NSDictionary *)params done:(Completion)completion {
  if (!self.response || !host)
    return;
  if (!webDocument(self.address) && ![method isEqual:@"Page.navigate"]) {
    [self cancel:@"This command requires a web page"];
    return;
  }
  self.pending = completion;
  [self send:method params:params];
}
- (void)received:(NSDictionary *)result error:(NSString *)error {
  Completion callback = self.pending;
  self.pending = nil;
  // Leave CEF's observer before sending a follow-up or closing the page.
  NSUInteger generation = self.generation;
  dispatch_async(dispatch_get_main_queue(), ^{
    if (self.generation != generation || !self.response)
      return;
    guarded(self, ^{
      callback(result, error);
    }, ^{
      [self cancel:@"Moonship could not read Chromium's answer."];
    });
  });
}
- (void)observe:(NSString *)event info:(NSDictionary *)info {
  if ([event hasPrefix:@"Overlay."] && self.pickingMany) {
    if (!self.picking)
      return;
    if ([event isEqual:@"Overlay.inspectNodeRequested"] &&
        [info[@"backendNodeId"] isKindOfClass:NSNumber.class]) {
      NSNumber *node = info[@"backendNodeId"];
      dispatch_async(dispatch_get_main_queue(), ^{
        guarded(self, ^{
          [self keepElement:node];
        }, nil);
        // On to the next, as long as pointing lasts.
        if (self.picking)
          [self armPicking];
      });
    } else
      dispatch_async(dispatch_get_main_queue(), ^{
        [self stopPicking];
      });
    return;
  }
  if ([event isEqual:@"Runtime.bindingCalled"]) {
    if (![info[@"name"] isEqual:@"__moonshipSound"] || ![info[@"executionContextId"] isKindOfClass:NSNumber.class])
      return;
    BOOL on = [info[@"payload"] isEqual:@"1"];
    if ([self.sounding[info[@"executionContextId"]] boolValue] != on) {
      self.sounding[info[@"executionContextId"]] = @(on);
      tellState(self);
    }
    return;
  }
  if ([event isEqual:@"Runtime.executionContextDestroyed"] || [event isEqual:@"Runtime.executionContextsCleared"]) {
    NSNumber *gone = info[@"executionContextId"];
    BOOL was = [event hasSuffix:@"Cleared"] ? self.sounding.count > 0 : [self.sounding[gone] boolValue];
    if ([event hasSuffix:@"Cleared"])
      [self.sounding removeAllObjects];
    else if ([gone isKindOfClass:NSNumber.class])
      [self.sounding removeObjectForKey:gone];
    if (was)
      tellState(self);
    return;
  }
  if ([event isEqual:@"Log.entryAdded"]) {
    NSDictionary *entry = info[@"entry"];
    if ([entry isKindOfClass:NSDictionary.class] && [entry[@"level"] isEqual:@"error"]) {
      NSString *where = [entry[@"url"] isKindOfClass:NSString.class] ? entry[@"url"] : @"";
      [self addError:[entry[@"source"] isKindOfClass:NSString.class] ? entry[@"source"] : @"other"
                text:[entry[@"text"] isKindOfClass:NSString.class] ? entry[@"text"] : @""
               where:where];
    }
    return;
  }
  if ([event hasPrefix:@"Overlay."]) {
    if (!self.picking)
      return;
    if ([event isEqual:@"Overlay.inspectNodeRequested"])
      self.picked = [info[@"backendNodeId"] isKindOfClass:NSNumber.class] ? info[@"backendNodeId"] : nil;
    dispatch_async(dispatch_get_main_queue(), ^{
      [self stopPicking];
    });
  } else if ([event isEqual:@"Runtime.consoleAPICalled"]) {
    NSMutableArray *args = [NSMutableArray array];
    id given = info[@"args"];
    for (id each in [given isKindOfClass:NSArray.class] ? given : @[]) {
      NSDictionary *item = pageObject(each);
      id value = item[@"value"] ?: item[@"description"];
      if (value)
        [args addObject:shortText([value isKindOfClass:NSString.class] ? value : literal(value))];
      if (args.count == 8)
        break;
    }
    append(self.console, @{
      @"type" : pageLine(info[@"type"], 64) ?: @"log",
      @"text" : shortText([args componentsJoinedByString:@" "])
    });
    if ([info[@"type"] isEqual:@"error"] || [info[@"type"] isEqual:@"assert"])
      [self addError:@"console" text:[args componentsJoinedByString:@" "] where:sourceOf(info[@"stackTrace"])];
  } else if ([event isEqual:@"Runtime.exceptionThrown"]) {
    NSDictionary *detail = pageObject(info[@"exceptionDetails"]);
    NSString *said = pageText(pageObject(detail[@"exception"])[@"description"], 2048) ?: pageText(detail[@"text"], 2048) ?: @"";
    append(self.console, @{@"type" : @"exception", @"text" : said});
    NSString *where = [detail[@"url"] isKindOfClass:NSString.class] && [detail[@"url"] length]
        ? [NSString stringWithFormat:@"%@:%.0f", detail[@"url"], pageNumber(detail[@"lineNumber"]) + 1]
        : sourceOf(detail[@"stackTrace"]);
    [self addError:@"exception" text:said where:where];
  } else if ([event isEqual:@"Network.responseReceived"]) {
    NSDictionary *res = pageObject(info[@"response"]);
    NSURLComponents *url = [NSURLComponents componentsWithString:pageText(res[@"url"], 65536) ?: @""];
    url.query = nil;
    url.fragment = nil;
    url.user = nil;
    url.password = nil;
    append(self.network, @{
      @"requestId" : pageLine(info[@"requestId"], 128) ?: @"",
      @"status" : @(pageNumber(res[@"status"])),
      @"url" : shortText(url.string)
    });
  } else if ([event isEqual:@"Network.loadingFailed"]) {
    append(self.network,
           @{@"requestId" : pageLine(info[@"requestId"], 128) ?: @"", @"error" : shortText(info[@"errorText"])});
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
          NSDictionary *exception = pageObject(result[@"exceptionDetails"]);
          if (error || result[@"exceptionDetails"]) {
            [self cancel:error ?: pageText(pageObject(exception[@"exception"])[@"description"], 2048) ?: pageText(exception[@"text"], 2048) ?: @"JavaScript failed"];
            return;
          }
          NSDictionary *answer = pageObject(result[@"result"]);
          done(answer[@"value"] ?: answer[@"unserializableValue"] ?: NSNull.null);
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
  if (!selector && !webDocument(self.address)) {
    [self finish:nil error:nil];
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
          NSString *obj = pageText(pageObject(r[node ? @"object" : @"result"])[@"objectId"], 1024);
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
               // Background documents can have an active input without matching :focus.
               // Check the target in its own document or shadow root before sending text.
               " e.focus();if(e.getRootNode().activeElement!==e)throw Error('Could not focus the field');"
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
                NSDictionary *exception = pageObject(result[@"exceptionDetails"]);
                if (err || result[@"exceptionDetails"]) {
                  [self cancel:err ?: pageText(pageObject(exception[@"exception"])[@"description"], 2048) ?: @"Cannot use element"];
                  return;
                }
                id answer = pageObject(result[@"result"])[@"value"];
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
          id given = r[@"nodes"];
          for (id each in [given isKindOfClass:NSArray.class] ? given : @[]) {
            NSDictionary *n = pageObject(each);
            if (!n || [n[@"ignored"] isEqual:@YES] || ![n[@"backendDOMNodeId"] isKindOfClass:NSNumber.class])
              continue;
            NSString *role = pageLine(pageObject(n[@"role"])[@"value"], 128);
            if ([role isEqual:@"InlineTextBox"] || [role isEqual:@"generic"])
              continue;
            NSMutableDictionary *entry = [@{
              @"id" : [NSString stringWithFormat:@"@%@", n[@"backendDOMNodeId"]],
              @"role" : role ?: @"",
              @"name" : shortText(pageObject(n[@"name"])[@"value"])
            } mutableCopy];
            id properties = n[@"properties"];
            for (id one in [properties isKindOfClass:NSArray.class] ? properties : @[]) {
              NSDictionary *property = pageObject(one);
              NSString *key = property[@"name"];
              if ([@[
                    @"disabled", @"checked", @"expanded", @"selected", @"focused", @"required",
                    @"pressed", @"readonly", @"invalid", @"level"
                  ] containsObject:key]) {
                id value = pageObject(property[@"value"])[@"value"];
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
              __block NSData *png = nil;
              guarded(self, ^{
                png = opaqueScreenshot(r[@"data"]);
              }, nil);
              dispatch_async(dispatch_get_main_queue(), ^{
                if (self.generation == generation)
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
          NSString *object = pageText(pageObject(result[@"object"])[@"objectId"], 1024);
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
                NSDictionary *value = pageObject(pageObject(details[@"result"])[@"value"]);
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
                         : @"No element selected. Use the target button in the browser."];
        return;
      }
      [self call:@"DOM.describeNode"
          params:@{@"backendNodeId" : node, @"depth" : @0}
            done:^(NSDictionary *result, NSString *error) {
              NSDictionary *n = pageObject(result[@"node"]);
              if (error || !n) {
                [self cancel:@"Selection expired. Ask the user to select again."];
                return;
              }
              NSArray *attrs = [n[@"attributes"] isKindOfClass:NSArray.class] ? n[@"attributes"] : @[];
              NSMutableDictionary *item = [@{
                @"id" : [NSString stringWithFormat:@"@%@", node],
                @"tag" : pageLine(n[@"localName"], 64) ?: @""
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
    // The elements the person pointed at, with their notes and pictures.
    if ([op isEqual:@"elements"]) {
      [self result:self.elements.copy ?: @[]];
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
              NSDictionary *size = pageObject(metrics[@"cssContentSize"]);
              double w = ceil(pageNumber(size[@"width"])), h = ceil(pageNumber(size[@"height"]));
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
      [self reveal];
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
