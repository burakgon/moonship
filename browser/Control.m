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

// A key that would put this computer's clipboard into the page, for an
// agent of another to read there: by an editing command, or as pressed.
static BOOL pastes(NSString *method, NSDictionary *params) {
  if (![method isEqual:@"Input.dispatchKeyEvent"])
    return NO;
  if (params[@"commands"])
    return YES;
  id modifiers = params[@"modifiers"], code = params[@"windowsVirtualKeyCode"];
  int held = [modifiers isKindOfClass:NSNumber.class] ? [modifiers intValue] : 0;
  int key = [code isKindOfClass:NSNumber.class] ? [code intValue] : 0;
  NSString *named = [NSString stringWithFormat:@"%@ %@", params[@"key"], params[@"code"]].lowercaseString;
  BOOL v = key == 86 || [named hasPrefix:@"v "] || [named hasSuffix:@" keyv"];
  BOOL insert = key == 45 || [named containsString:@"insert"];
  return ((held & (2 | 4)) && v) || ((held & 8) && insert);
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

// Tells once in each document that the person typed there. A page can go on
// in another profile, or one of another computer in another window, where it
// loads anew: what was typed does not go along.
static NSString *const typedScript =
    @"(() => { const send = window.__moonshipTyped; if (typeof send !== 'function' || window.__moonshipTyping) return;"
    @"window.__moonshipTyping = 1;"
    @"const heard = e => { if (!e.isTrusted) return; removeEventListener('input', heard, true);"
    @"  try { send('1'); } catch (x) {} };"
    @"addEventListener('input', heard, true); })()";

// No site becomes an app of its own here (`folderOpened` in Profiles.m). A
// profile takes that up as it is opened the next time: until then the site is
// not offered it, and its own button for it stays away.
static NSString *const noAppScript =
    @"addEventListener('beforeinstallprompt', e => { e.preventDefault(); e.stopImmediatePropagation(); }, true)";

// Tells what the page sees of the system's look, as it begins and when that
// changes. Developer Tools put their own choice in the place of any other, that
// of nothing too, as they open and on each new page.
static NSString *const lookWorld = @"Moonship look";
// Why there is no answer from a page that hangs.
static NSString *const unanswered = @"no answer";
static NSString *const lookScript =
    @"(() => { const send = globalThis.__moonshipLook; if (window !== top || typeof send !== 'function' || globalThis.__moonshipDark) return;"
    @"const dark = globalThis.__moonshipDark = matchMedia('(prefers-color-scheme: dark)');"
    @"const say = how => send(how + (dark.matches ? 'dark' : 'light'));"
    @"say('new '); dark.addEventListener('change', () => say('')); })()";

// While pointing, in the same world in every document of the page and of
// each frame it can enter, from the document's start: a press that
// Chromium's inspection lets through (a document just loaded, a press with
// no move before it) does nothing on the page and is kept, and each frame
// Moonship names as one it cannot enter lies under a cover of its size, so
// that a press on it lands here and keeps the frame. The listeners are on
// the window, before the page's own in a new document; only input of the
// person (`isTrusted`) is taken. `off` takes listeners and covers away.
static NSString *const guardScript =
    @"(() => { const g = globalThis; if (g.__moonshipGuard) { g.__moonshipGuard.on(); return; }"
    @"const send = () => { const f = g.__moonshipPointed; if (typeof f === 'function') f('press'); }; const pressed = []; const covers = new Map();"
    @"let on = false, host = null, shadow = null, frame = 0;"
    @"const stop = e => { if (!on || !e.isTrusted) return; e.preventDefault(); e.stopImmediatePropagation(); };"
    @"const coverAt = (x, y) => { for (const c of covers.values()) { const r = c.getBoundingClientRect();"
    @"  if (c.style.display !== 'none' && x >= r.left && x < r.right && y >= r.top && y < r.bottom) return c; } return null; };"
    @"const press = e => { if (!on || !e.isTrusted) return; stop(e); if (e.button !== 0) return;"
    @"  const at = e.composedPath()[0]; let el = at === host ? coverAt(e.clientX, e.clientY) : at;"
    @"  if (el && el.nodeType !== 1) el = el.parentElement; if (!el) return;"
    @"  if (pressed.length < 16) pressed.push(el); send(); };"
    @"const types = ['pointerup', 'mousedown', 'mouseup', 'click', 'dblclick', 'auxclick', 'contextmenu', 'dragstart', 'selectstart', 'touchstart', 'touchend'];"
    @"const how = { capture: true, passive: false };"
    @"const listen = yes => { const f = yes ? addEventListener : removeEventListener;"
    @"  f.call(g, 'pointerdown', press, how); for (const t of types) f.call(g, t, stop, how); };"
    @"const parentOf = n => n.parentElement || (n.parentNode && n.parentNode.host) || null;"
    // The part of the frame that is seen: its box, cut by each box above it
    // that clips, and by the view.
    @"const seen = f => { if (!f.isConnected || getComputedStyle(f).visibility !== 'visible') return null;"
    @"  const r = f.getBoundingClientRect(); let x1 = r.left, y1 = r.top, x2 = r.right, y2 = r.bottom, n = parentOf(f), depth = 0;"
    @"  for (; n && n !== document.documentElement && depth < 64; n = parentOf(n), depth++) { const s = getComputedStyle(n);"
    @"    if (s.overflowX !== 'visible' || s.overflowY !== 'visible' || s.clipPath !== 'none') { const b = n.getBoundingClientRect();"
    @"      x1 = Math.max(x1, b.left); y1 = Math.max(y1, b.top); x2 = Math.min(x2, b.right); y2 = Math.min(y2, b.bottom); } }"
    @"  x1 = Math.max(x1, 0); y1 = Math.max(y1, 0); x2 = Math.min(x2, innerWidth); y2 = Math.min(y2, innerHeight);"
    @"  return x2 > x1 && y2 > y1 ? [x1, y1, x2 - x1, y2 - y1] : null; };"
    @"const ensure = () => { if (host && host.isConnected) return true; const root = document.documentElement; if (!root) return false;"
    @"  if (!host) { host = document.createElement('div'); shadow = host.attachShadow({ mode: 'closed' });"
    @"    host.style.cssText = 'all: initial !important; display: block !important; position: fixed !important; left: 0 !important; top: 0 !important;"
    @" width: 0 !important; height: 0 !important; overflow: visible !important; z-index: 2147483647 !important; pointer-events: none !important'; }"
    @"  root.append(host); return true; };"
    @"const place = () => { if (!covers.size) return; ensure(); for (const [f, c] of covers) { const r = seen(f);"
    @"  if (!f.isConnected) { c.remove(); covers.delete(f); continue; }"
    @"  c.style.cssText = r ? 'position: fixed; display: block; margin: 0; padding: 0; border: 0; background: transparent; pointer-events: auto; cursor: default; left: ' + r[0] + 'px; top: ' + r[1] + 'px; width: ' + r[2] + 'px; height: ' + r[3] + 'px' : 'display: none'; } };"
    @"const loop = () => { place(); frame = covers.size ? requestAnimationFrame(loop) : 0; };"
    @"g.__moonshipGuard = {"
    @"  on() { if (!on) { on = true; listen(true); } },"
    @"  off() { if (on) listen(false); on = false; pressed.length = 0; if (frame) cancelAnimationFrame(frame); frame = 0;"
    @"    covers.clear(); if (host) host.remove(); host = null; shadow = null; },"
    @"  take() { return pressed.shift() || null; },"
    @"  cover(f, address) { if (!on || !f || f.nodeType !== 1 || !ensure()) return false; let c = covers.get(f);"
    @"    if (!c) { c = document.createElement('div'); shadow.append(c); covers.set(f, c); } c.__moonshipFrame = f;"
    @"    f.__moonshipAddress = String(address || ''); place(); if (!frame) frame = requestAnimationFrame(loop); return true; },"
    @"  uncover(f) { const c = covers.get(f); if (c) { c.remove(); covers.delete(f); } return true; },"
    @"  outside(x) { return x ? (x.__moonshipFrame || (covers.has(x) ? x : null)) : null; } };"
    @"g.__moonshipGuard.on(); })()";
// A guard's call on a frame's element, in its world: the guard first, as a
// document made before pointing began may not have it.
static NSString *guardCall(NSString *call) {
  return [NSString stringWithFormat:@"function (a) { %@; const g = globalThis.__moonshipGuard; return g ? %@ : false; }",
                                    guardScript, call];
}

// A group of its own for each press: one released does not take the
// object of another press under way.
static NSString *pressGroup(void) {
  static unsigned presses;
  return [NSString stringWithFormat:@"moonship-element-%u", ++presses];
}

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
// When the page was loaded, and how many presses, keys and changes of text
// it counted since. What went into a frame of its own is not in it.
static NSString *const countScript =
    @"[performance.timeOrigin,...['pointerdown','keydown','beforeinput'].map("
    @"e=>performance.eventCounts.get(e)||0)]";

static NSString *const elementScript =
    @"function () { const guard = globalThis.__moonshipGuard; const frameOf = guard ? guard.outside(this) : null;"
    @"const el = frameOf || this; const doc = el.ownerDocument || document, win = doc.defaultView || window;"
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
    @"  url: clip(plain(doc.URL), 2048), title: clip(hide(doc.title), 200),"
    // A frame Moonship covered as one it cannot enter: its address as
    // Chromium told it, and nothing of what is inside.
    @"  outside: !!frameOf, address: frameOf ? clip(plain(el.__moonshipAddress || el.getAttribute('src') || ''), 2048) : '' }; }";

// The temporary folder as the Rust side takes it: the one TMPDIR names,
// so that a lab given a folder of its own keeps its pictures there, else
// this user's of macOS.
static NSString *temporaryFolder(void) {
  const char *given = getenv("TMPDIR");
  if (given && given[0] == '/') {
    NSString *path = [NSFileManager.defaultManager stringWithFileSystemRepresentation:given length:strlen(given)];
    BOOL folder = NO;
    if (path.length && [NSFileManager.defaultManager fileExistsAtPath:path isDirectory:&folder] && folder)
      return path;
  }
  return NSTemporaryDirectory();
}
// Where the pictures of elements go: a folder of this run's own, in the
// temporary folder.
static NSString *elementFolderPath(void) {
  return [temporaryFolder()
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
  NSString *temporary = temporaryFolder();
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
// No two are alike: of what a page is told while it is on its way somewhere,
// as each that another page opened is at first, Chromium passes on only the
// first of those with one id.
static NSNumber *inspectionID(void) {
  static int last;
  last = last % 99999999 + 1;
  return @(1000000000 + last);
}
- (void)inspection:(NSString *)method params:(NSDictionary *)params {
  NSData *message = jsonData(@{@"id" : inspectionID(), @"method" : method, @"params" : params});
  if (host && message)
    host->send_dev_tools_message(host, message.bytes, message.length);
}
// The same by another session of the page's.
- (void)inspection:(NSString *)method params:(NSDictionary *)params session:(NSString *)session {
  NSData *message = jsonData(
      @{@"id" : inspectionID(), @"sessionId" : session, @"method" : method, @"params" : params});
  if (host && message)
    host->send_dev_tools_message(host, message.bytes, message.length);
}
// A frame of another process held at its start goes on; one never held,
// or let go before, is left as it is.
- (void)letGo:(NSString *)session {
  if (![self.heldFrames containsObject:session])
    return;
  [self.heldFrames removeObject:session];
  [self inspection:@"Runtime.runIfWaitingForDebugger" params:@{} session:session];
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
- (NSString *)look {
  NSString *look = nil;
  NSArray *features = self.medium[@"features"];
  for (NSDictionary *feature in [features isKindOfClass:NSArray.class] ? features : @[])
    if ([feature[@"name"] isEqual:@"prefers-color-scheme"])
      look = [@[ @"light", @"dark" ] containsObject:feature[@"value"]] ? feature[@"value"] : nil;
  return look;
}
// The same medium with another look. Chromium is told all of it at once: each
// such command takes the place of the one before.
- (NSDictionary *)mediumWith:(NSString *)look {
  NSMutableArray *features = [NSMutableArray array];
  NSArray *before = self.medium[@"features"];
  for (NSDictionary *feature in [before isKindOfClass:NSArray.class] ? before : @[])
    if (![feature[@"name"] isEqual:@"prefers-color-scheme"])
      [features addObject:feature];
  if (look)
    [features addObject:@{@"name" : @"prefers-color-scheme", @"value" : look}];
  return @{@"media" : self.medium[@"media"] ?: @"", @"features" : features};
}
- (void)tellLook {
  [self inspection:@"Emulation.setEmulatedMedia" params:self.medium];
  if (self.lookSessions.count)
    [self inspection:@"Emulation.setEmulatedMedia" params:self.medium session:self.lookSessions.lastObject];
}
- (void)tookMedium:(NSDictionary *)medium {
  self.medium = medium;
  if (!self.look) {
    for (NSString *session in self.lookSessions)
      [self inspection:@"Target.detachFromTarget" params:@{@"sessionId" : session}];
    self.lookSessions = nil;
  } else if (host) {
    if (!self.looksOut) {
      self.looksOut = YES;
      [self inspection:@"Runtime.addBinding"
                params:@{@"name" : @"__moonshipLook", @"executionContextName" : lookWorld}];
      [self inspection:@"Page.addScriptToEvaluateOnNewDocument"
                params:@{@"source" : lookScript, @"worldName" : lookWorld, @"runImmediately" : @YES}];
    }
    if (self.lookSessions.count)
      [self inspection:@"Emulation.setEmulatedMedia" params:medium session:self.lookSessions.lastObject];
    else if (host->has_dev_tools(host))
      [self speakLast];
    [self watchLook];
  }
  tellState(self);
}
// One more word to it of its medium: each counts from the moment it is said. A
// press that still waits for what the page sees has no say after it.
- (NSUInteger)nextWord {
  self.switching = self.switchAgain = NO;
  return ++self.words;
}
// It holds from one address to the next, until the person says otherwise.
- (void)showLook:(NSString *)look {
  [self nextWord];
  NSDictionary *medium = [self mediumWith:look];
  [self inspection:@"Emulation.setEmulatedMedia" params:medium];
  [self tookMedium:medium];
}
// What it sees of the system's look now: "light" or "dark", and nil where it
// does not say. In a world of our own, for a site can have its scripts be told
// something else. That world goes with the document: asked just as another one
// came, it is asked `again`.
- (void)seen:(void (^)(NSString *look))done again:(BOOL)again {
  __weak Page *weak = self;
  void (^sees)(NSDictionary *, NSString *) = ^(NSDictionary *result, NSString *error) {
    id dark = pageObject(result[@"result"])[@"value"];
    BOOL known = dark && CFGetTypeID((__bridge CFTypeRef)dark) == CFBooleanGetTypeID();
    if (error && again && ![error isEqual:unanswered])
      [weak seen:done again:NO];
    else
      done(!known ? nil : [dark boolValue] ? @"dark" : @"light");
  };
  [self ask:@"Page.getFrameTree"
       params:@{}
        limit:1024 * 1024
         done:^(NSDictionary *tree, NSString *error) {
           NSString *frame = pageText(pageObject(pageObject(tree[@"frameTree"])[@"frame"])[@"id"], 256);
           if (!frame) {
             sees(nil, error ?: @"");
             return;
           }
           [weak ask:@"Page.createIsolatedWorld"
                params:@{@"frameId" : frame, @"worldName" : lookWorld}
                 limit:1024 * 1024
                  done:^(NSDictionary *world, NSString *error) {
                    NSNumber *context = world[@"executionContextId"];
                    if (![context isKindOfClass:NSNumber.class]) {
                      sees(nil, error ?: @"");
                      return;
                    }
                    [weak ask:@"Runtime.evaluate"
                         params:@{
                           @"expression" : @"matchMedia('(prefers-color-scheme: dark)').matches",
                           @"contextId" : context,
                           @"silent" : @YES,
                           @"returnByValue" : @YES
                         }
                          limit:1024 * 1024
                           done:sees];
                  }];
         }];
}
// The other of the two, for whoever tests a site in both. Where that is what
// the page sees without a choice, nothing is chosen for it any more. Pressed
// again before the page said what it sees, it is the other of that then. What
// somebody chooses by name meanwhile stands.
- (void)switchLook {
  if (self.switching) {
    self.switchAgain = !self.switchAgain;
    return;
  }
  NSString *had = self.look;
  // What a session of its own said for it goes a moment later than the rest.
  int64_t rest = self.lookSessions.count ? 100 * NSEC_PER_MSEC : 0;
  if (had)
    [self showLook:nil];
  self.switching = YES;
  NSUInteger word = self.words;
  __weak Page *weak = self;
  dispatch_after(dispatch_time(DISPATCH_TIME_NOW, rest), dispatch_get_main_queue(), ^{
    if (weak.words != word)
      return;
    [weak seen:^(NSString *sees) {
      if (weak.words != word)
        return;
      BOOL again = weak.switchAgain;
      weak.switching = weak.switchAgain = NO;
      NSString *from = had ?: sees, *to = [from isEqual:@"dark"] ? @"light" : @"dark";
      if (from && ![sees isEqual:to])
        [weak showLook:to];
      if (again)
        [weak switchLook];
    } again:YES];
  });
}
// Has the look come after what Developer Tools say of it. On every new page
// Chromium takes up what each of its sessions said in the order they began, and
// theirs began after this one: that they say nothing would be the last word,
// from the page's first line on. So one more session of ours says it.
- (void)speakLast {
  if (self.joining || !host)
    return;
  self.joining = YES;
  __weak Page *weak = self;
  [self ask:@"Target.getTargetInfo"
       params:@{}
        limit:1024 * 1024
         done:^(NSDictionary *info, NSString *error) {
           NSString *target = pageText(pageObject(info[@"targetInfo"])[@"targetId"], 256) ?: @"";
           [weak ask:@"Target.attachToTarget"
                params:@{@"targetId" : target, @"flatten" : @YES}
                 limit:1024 * 1024
                  done:^(NSDictionary *result, NSString *error) {
                    [weak joined:pageText(result[@"sessionId"], 256)];
                  }];
         }];
}
- (void)joined:(NSString *)session {
  self.joining = NO;
  if (!self.look) {
    if (session.length)
      [self inspection:@"Target.detachFromTarget" params:@{@"sessionId" : session}];
    return;
  }
  if (session.length) {
    if (!self.lookSessions)
      self.lookSessions = [NSMutableArray array];
    [self.lookSessions addObject:session];
  }
  [self tellLook];
}
// Developer Tools are opening: a moment later they say that they want no look of
// their own, once, and a page out of sight tells of nothing that changes. So it
// is asked until then.
- (void)watchLook {
  if (self.asking || !host || !self.look || CACurrentMediaTime() >= self.toolsUntil)
    return;
  self.asking = YES;
  __weak Page *weak = self;
  [self seen:^(NSString *sees) {
    if (sees && weak.look && ![weak.look isEqual:sees] && CACurrentMediaTime() < weak.toolsUntil) {
      weak.toolsUntil = MIN(weak.toolsUntil, CACurrentMediaTime() + 1);
      [weak speakLast];
    }
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 200 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
      weak.asking = NO;
      [weak watchLook];
    });
  } again:NO];
}
// The page sees another look than was chosen for it, as it begins or suddenly.
// Developer Tools took it away on a new page, or as they went. What a person
// chooses in them while they are open is the page's look from then on.
- (void)lookSeen:(NSString *)sees fresh:(BOOL)fresh {
  if (!self.look || [self.look isEqual:sees] || !host)
    return;
  if (!host->has_dev_tools(host))
    [self tellLook];
  else if (fresh)
    [self speakLast];
  else if (!self.joining && CACurrentMediaTime() >= self.toolsUntil)
    [self showLook:sees];
}
// The same for an agent, which is answered once Chromium has it, and counts then:
// one that it refuses says nothing. What was said since then came after it.
- (void)tellMedium:(NSDictionary *)medium {
  NSUInteger word = self.words;
  [self call:@"Emulation.setEmulatedMedia"
      params:medium
        done:^(NSDictionary *result, NSString *error) {
          if (error) {
            [self cancel:error];
            return;
          }
          if (self.words == word) {
            [self nextWord];
            [self tookMedium:medium];
          }
          [self result:result];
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
    [self endGuard];
    notifyWindow(self, PageElements);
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
  // What was left out before counts with the list it was left out of.
  if (!self.elements.count)
    self.elementsDropped = 0;
  [self startGuard];
  [self armPicking];
  refreshTabs(self);
  notifyWindow(self, PageElements);
}
// Pointing's guard in every document of the page from now on and in those
// there are, and the frames of other processes covered as Chromium tells
// of them: each comes as a target attached to this page.
- (void)startGuard {
  if (!self.outsideFrames)
    self.outsideFrames = [NSMutableDictionary dictionary];
  if (!self.heldFrames)
    self.heldFrames = [NSMutableSet set];
  // Chromium runs a script on new documents only while the Page domain is
  // on. It stays on: turned off, it would forget the window's other script
  // of new documents, and an agent's use of the domain.
  [self inspection:@"Page.enable" params:@{}];
  [self inspection:@"Runtime.addBinding"
            params:@{@"name" : @"__moonshipPointed", @"executionContextName" : @"Moonship elements"}];
  [self ask:@"Page.addScriptToEvaluateOnNewDocument"
       params:@{@"source" : guardScript, @"worldName" : @"Moonship elements", @"runImmediately" : @YES}
        limit:16 * 1024
         done:^(NSDictionary *added, NSString *error) {
           NSString *identifier = pageText(added[@"identifier"], 256);
           if (!identifier.length)
             return;
           if (self.pickingMany && !self.guardIdentifier)
             self.guardIdentifier = identifier;
           else
             [self inspection:@"Page.removeScriptToEvaluateOnNewDocument" params:@{@"identifier" : identifier}];
         }];
  // A frame of another process that starts while pointing waits until
  // its cover is on: pressed at once, it would have the press itself.
  [self inspection:@"Target.setAutoAttach"
            params:@{@"autoAttach" : @YES, @"waitForDebuggerOnStart" : @YES, @"flatten" : @YES}];
}
// Pointing over: no new document gets the guard, and each frame's guard
// takes its listeners and covers away, so the page is as it had itself.
- (void)endGuard {
  if (self.guardIdentifier) {
    [self inspection:@"Page.removeScriptToEvaluateOnNewDocument" params:@{@"identifier" : self.guardIdentifier}];
    self.guardIdentifier = nil;
  }
  [self inspection:@"Target.setAutoAttach" params:@{@"autoAttach" : @NO, @"waitForDebuggerOnStart" : @NO}];
  for (NSString *session in self.heldFrames.allObjects)
    [self letGo:session];
  [self.outsideFrames removeAllObjects];
  [self frames:^(NSArray<NSString *> *frames) {
    for (NSString *frame in frames)
      [self ask:@"Page.createIsolatedWorld"
           params:@{@"frameId" : frame, @"worldName" : @"Moonship elements"}
            limit:16 * 1024
             done:^(NSDictionary *world, NSString *error) {
               id context = world[@"executionContextId"];
               if ([context isKindOfClass:NSNumber.class] && !self.pickingMany)
                 [self guardOffIn:context];
             }];
  }];
}
// Chromium's inspection forgets the element under the pointer once it has
// given it: told again where the pointer stands, it takes a press with no
// move after the last one too, and no listener of the page hears that.
- (void)hoverAgain:(NSNumber *)node {
  [self ask:@"DOM.getBoxModel"
       params:@{@"backendNodeId" : node}
        limit:64 * 1024
         done:^(NSDictionary *box, NSString *error) {
           id quad = pageObject(box[@"model"])[@"border"];
           if (![quad isKindOfClass:NSArray.class] || [quad count] != 8 || !self.picking || !self.pickingMany)
             return;
           double x = 0, y = 0;
           for (NSUInteger i = 0; i < 8; i += 2) {
             x += pageNumber(quad[i]) / 4;
             y += pageNumber(quad[i + 1]) / 4;
           }
           if (isfinite(x) && isfinite(y) && x >= 0 && y >= 0)
             [self inspection:@"Input.dispatchMouseEvent" params:@{@"type" : @"mouseMoved", @"x" : @(x), @"y" : @(y)}];
         }];
}
- (void)guardOffIn:(NSNumber *)context {
  [self inspection:@"Runtime.evaluate"
            params:@{@"expression" : @"globalThis.__moonshipGuard && globalThis.__moonshipGuard.off()", @"contextId" : context}];
}
// A press the guard took in the world of `context`: kept as one that
// Chromium's inspection gives, or counted as left out. One after pointing
// ended finds its guard left on, and turns it off.
- (void)pressedIn:(NSNumber *)context {
  if (self.gone)
    return;
  if (!self.pickingMany) {
    [self guardOffIn:context];
    return;
  }
  if (self.elements.count >= 32) {
    browserNotice(self, @"32 elements are pointed at: send them before pointing at more.");
    return;
  }
  NSString *group = pressGroup();
  [self ask:@"Runtime.evaluate"
       params:@{
         @"expression" : @"globalThis.__moonshipGuard ? globalThis.__moonshipGuard.take() : null",
         @"contextId" : context,
         @"objectGroup" : group
       }
        limit:64 * 1024
         done:^(NSDictionary *taken, NSString *error) {
           NSString *object = pageText(pageObject(taken[@"result"])[@"objectId"], 1024);
           if (!object.length) {
             [self dropElement];
             return;
           }
           [self keepElementObject:object group:group hover:nil];
         }];
}
// A frame of another process covered, or its cover taken away: its owner
// in the page as Chromium names it, the guard's call made in its world.
// `then` runs once the call is made, or could not be.
- (void)coverFrame:(NSString *)frame address:(NSString *)address cover:(BOOL)cover then:(void (^)(void))then {
  [self ask:@"DOM.getFrameOwner"
       params:@{@"frameId" : frame}
        limit:16 * 1024
         done:^(NSDictionary *owner, NSString *error) {
           id node = owner[@"backendNodeId"];
           if (![node isKindOfClass:NSNumber.class] || (cover && !self.pickingMany)) {
             then();
             return;
           }
           NSString *group = pressGroup();
           [self frames:^(NSArray<NSString *> *frames) {
             [self resolve:node frames:frames at:0 group:group done:^(NSString *object) {
               if (!object) {
                 then();
                 return;
               }
               [self ask:@"Runtime.callFunctionOn"
                    params:@{
                      @"objectId" : object,
                      @"functionDeclaration" : guardCall(cover ? @"g.cover(this, a)" : @"g.uncover(this)"),
                      @"arguments" : @[ @{@"value" : address} ],
                      @"returnByValue" : @YES
                    }
                     limit:16 * 1024
                      done:^(NSDictionary *result, NSString *failed) {
                        [self inspection:@"Runtime.releaseObjectGroup" params:@{@"objectGroup" : group}];
                        then();
                      }];
             }];
           }];
         }];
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
  // Chromium may answer before this is sent on: what is asked of its own part
  // rather than of the page.
  self.calls[@(serial)] = done;
  self.callLimits[@(serial)] = @(limit);
  if (self.gone || !host || !message || !host->send_dev_tools_message(host, message.bytes, message.length)) {
    [self.calls removeObjectForKey:@(serial)];
    [self.callLimits removeObjectForKey:@(serial)];
    done(nil, self.gone ? @"closed" : @"Chromium rejected the command");
    return;
  }
  // A renderer that hangs or dies answers nothing: in 15 seconds the call
  // ends as unanswered, and an answer after that finds no one waiting.
  __weak Page *weak = self;
  dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 15 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{
    [weak answered:serial result:nil error:unanswered];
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
// The page's frames this process holds, the main one first.
- (void)frames:(void (^)(NSArray<NSString *> *frames))done {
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
           done(frames);
         }];
}
// The element of `node` as an object of Moonship's world in the frame that
// holds it, where the page's changes to prototypes and globals do not
// reach: the frames are tried in turn until one holds it; nil where none.
- (void)resolve:(NSNumber *)node
         frames:(NSArray<NSString *> *)frames
             at:(NSUInteger)at
          group:(NSString *)group
           done:(void (^)(NSString *object))done {
  if (at >= frames.count) {
    done(nil);
    return;
  }
  void (^next)(void) = ^{
    [self resolve:node frames:frames at:at + 1 group:group done:done];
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
                    if (object.length)
                      done(object);
                    else
                      next();
                  }];
         }];
}
// What it shows of the element of `node` now, its picture cut from the
// page as it is seen.
- (void)keepElement:(NSNumber *)node {
  if (self.gone)
    return;
  if (self.elements.count >= 32) {
    browserNotice(self, @"32 elements are pointed at: send them before pointing at more.");
    return;
  }
  NSString *group = pressGroup();
  [self frames:^(NSArray<NSString *> *frames) {
    [self resolve:node frames:frames at:0 group:group done:^(NSString *object) {
      if (object)
        [self keepElementObject:object group:group hover:node];
      else
        [self dropElement];
    }];
  }];
}
// The element of an object in Moonship's world, read by its script there;
// one the inspection gave has the pointer told where it stands once its
// picture is cut, so that the inspection's highlight is not in it.
- (void)keepElementObject:(NSString *)object group:(NSString *)group hover:(NSNumber *)node {
  if (self.gone)
    return;
  [self ask:@"Runtime.callFunctionOn"
       params:@{@"objectId" : object, @"functionDeclaration" : elementScript, @"returnByValue" : @YES}
        limit:ElementAnswer
         done:^(NSDictionary *result, NSString *error) {
           [self inspection:@"Runtime.releaseObjectGroup" params:@{@"objectGroup" : group}];
           NSMutableDictionary *entry = elementEntry(pageObject(result[@"result"])[@"value"]);
           if (entry)
             [self keepElement:entry picture:YES then:node];
           else
             [self dropElement];
           if (!entry && node)
             [self hoverAgain:node];
         }];
}
// An element pressed but left out: its answer was over its limit, or could
// not be read. The card says how many.
- (void)dropElement {
  if (self.gone)
    return;
  self.elementsDropped++;
  tellState(self);
  notifyWindow(self, PageElements);
}
- (void)keepElement:(NSMutableDictionary *)entry picture:(BOOL)picture then:(NSNumber *)hover {
  entry[@"note"] = @"";
  entry[@"picture"] = @"";
  static int counter;
  entry[@"number"] = @(++counter);
  void (^keep)(void) = ^{
    if (self.elements.count < 32)
      [self.elements addObject:entry];
    notifyWindow(self, PageElements);
    if (hover)
      [self hoverAgain:hover];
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
  notifyWindow(self, PageElements);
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
  notifyWindow(self, PageElements);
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
  BOOL changed = self.errorCount || self.sounding.count || self.typed;
  self.typed = self.unloaded = NO;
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
    @"pointing" : @(self.pickingMany),
    @"typed" : @(self.typed),
    @"look" : self.look ?: @""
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
  NSArray *before = self.undrawn;
  self.undrawn = nil;
  if (before && !reason) {
    [self own:countScript
         done:^(id now) {
           if ([now isEqual:before])
             [self cancel:@"The page is not drawn yet and may not have taken this. Check it before retrying."];
           else
             [self finish:data error:nil];
         }];
    return;
  }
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
  // Without it a script for new documents runs in none.
  [self inspection:@"Page.enable" params:@{}];
  self.sounding = [NSMutableDictionary dictionary];
  self.elements = [NSMutableArray array];
  self.errors = [NSMutableArray array];
  [self inspection:@"Log.enable" params:@{}];
  [self inspection:@"Runtime.addBinding" params:@{@"name" : @"__moonshipSound"}];
  [self inspection:@"Page.addScriptToEvaluateOnNewDocument"
            params:@{@"source" : soundScript, @"runImmediately" : @YES}];
  [self inspection:@"Runtime.addBinding" params:@{@"name" : @"__moonshipTyped"}];
  [self inspection:@"Page.addScriptToEvaluateOnNewDocument"
            params:@{@"source" : typedScript, @"runImmediately" : @YES}];
  [self inspection:@"Page.addScriptToEvaluateOnNewDocument"
            params:@{@"source" : noAppScript, @"runImmediately" : @YES}];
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
      // Inspection stays on for the next press: armed anew, it would forget
      // the element under the pointer, and a press with no move before it
      // would reach the page.
      dispatch_async(dispatch_get_main_queue(), ^{
        guarded(self, ^{
          [self keepElement:node];
        }, nil);
      });
    } else
      dispatch_async(dispatch_get_main_queue(), ^{
        [self stopPicking];
      });
    return;
  }
  if ([event isEqual:@"Runtime.bindingCalled"] && [info[@"name"] isEqual:@"__moonshipPointed"]) {
    id context = info[@"executionContextId"];
    if ([context isKindOfClass:NSNumber.class])
      dispatch_async(dispatch_get_main_queue(), ^{
        guarded(self, ^{
          [self pressedIn:context];
        }, nil);
      });
    return;
  }
  if ([event isEqual:@"Runtime.bindingCalled"] && [info[@"name"] isEqual:@"__moonshipTyped"]) {
    self.typed = YES;
    tellState(self);
    return;
  }
  if ([event isEqual:@"Runtime.bindingCalled"] && [info[@"name"] isEqual:@"__moonshipLook"]) {
    NSString *said = pageText(info[@"payload"], 16) ?: @"";
    BOOL fresh = [said hasPrefix:@"new "];
    NSString *sees = fresh ? [said substringFromIndex:4] : said;
    if ([@[ @"light", @"dark" ] containsObject:sees])
      dispatch_async(dispatch_get_main_queue(), ^{
        guarded(self, ^{
          [self lookSeen:sees fresh:fresh];
        }, nil);
      });
    return;
  }
  // A frame of another process: covered while pointing lasts.
  if ([event isEqual:@"Target.attachedToTarget"] || [event isEqual:@"Target.detachedFromTarget"]) {
    BOOL attached = [event isEqual:@"Target.attachedToTarget"];
    NSDictionary *target = pageObject(info[@"targetInfo"]);
    NSString *session = pageText(info[@"sessionId"], 256);
    NSString *frame = pageText(target[@"targetId"], 256);
    NSString *address = pageText(target[@"url"], 8192) ?: @"";
    BOOL held = attached && [info[@"waitingForDebugger"] isEqual:@YES];
    BOOL iframe = [target[@"type"] isEqual:@"iframe"] && frame.length;
    if (!session.length)
      return;
    dispatch_async(dispatch_get_main_queue(), ^{
      guarded(self, ^{
        if (!self.heldFrames)
          self.heldFrames = [NSMutableSet set];
        if (held)
          [self.heldFrames addObject:session];
        NSString *known = self.outsideFrames[session];
        if (attached && iframe && self.pickingMany) {
          self.outsideFrames[session] = frame;
          // Let go once covered, and in two seconds whatever happens: a
          // parent that does not answer holds no frame of its for long.
          __weak Page *weak = self;
          [self coverFrame:frame address:address cover:YES then:^{
            [weak letGo:session];
          }];
          dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 2 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{
            [weak letGo:session];
          });
        } else if (attached) {
          [self letGo:session];
        } else if (known) {
          [self.outsideFrames removeObjectForKey:session];
          [self.heldFrames removeObject:session];
          // A frame that went to another process is the same frame: its
          // cover stays while a session of it is attached.
          if (self.pickingMany && ![self.outsideFrames.allValues containsObject:known])
            [self coverFrame:known address:@"" cover:NO then:^{}];
        }
      }, nil);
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
// Moonship's own world in a frame, where the page's changes to what is read
// there do not reach: its context, or why there is none.
- (void)worldOf:(NSString *)frame done:(void (^)(NSNumber *context, NSString *error))done {
  if (!frame) {
    done(nil, nil);
    return;
  }
  [self ask:@"Page.createIsolatedWorld"
       params:@{@"frameId" : frame, @"worldName" : @"Moonship elements"}
        limit:16 * 1024
         done:^(NSDictionary *world, NSString *error) {
           id context = world[@"executionContextId"];
           if ([context isKindOfClass:NSNumber.class])
             done(context, nil);
           else
             done(nil, error ?: @"Chromium could not reach the page");
         }];
}
// What the page says to an expression there, nil where it could not be
// asked. Nothing is heard once the agent's command has ended.
- (void)own:(NSString *)expression done:(void (^)(id value))done {
  NSUInteger generation = self.generation;
  BOOL (^current)(void) = ^BOOL {
    return self.generation == generation && self.response != nil;
  };
  [self frames:^(NSArray<NSString *> *frames) {
    [self worldOf:frames.firstObject
             done:^(NSNumber *context, NSString *error) {
               if (!context) {
                 if (current())
                   done(nil);
                 return;
               }
               [self ask:@"Runtime.evaluate"
                    params:@{
                      @"expression" : expression,
                      @"contextId" : context,
                      @"awaitPromise" : @YES,
                      @"returnByValue" : @YES
                    }
                     limit:16 * 1024
                      done:^(NSDictionary *answer, NSString *failed) {
                        if (current())
                          done(pageObject(answer[@"result"])[@"value"]);
                      }];
             }];
  }];
}
// Chromium draws no page that cannot be seen: one behind another tab, under
// another App's window or on a locked screen. What such a page loads is
// never drawn, and from when it could be until it is, Chromium drops each
// press and key and still answers as if the page had it. So a page an agent
// acts on counts as seen until a minute after the agent's last command, and
// `act` waits for what it holds to be drawn once. It is asked only when it
// counts as seen: what is loaded in between is seen from its start. A page
// that is seen takes input from its first moment, and is left as it is.
//
// Where nothing is drawn in five seconds, the page's stylesheet may be long
// in coming, and it takes input meanwhile, or the screen sleeps, and it does
// not. `act` then gets what the page had counted before, to tell the two apart.
- (void)whenDrawn:(void (^)(NSArray *undrawn))act again:(unsigned)again {
  if (!self.response || !host)
    return;
  if (!webDocument(self.address)) {
    [self cancel:@"This command requires a web page"];
    return;
  }
  NSUInteger generation = self.generation;
  // As another page comes in there is for a moment none to ask.
  void (^retry)(void) = ^{
    if (!again) {
      [self cancel:@"Chromium could not reach the page"];
      return;
    }
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 50 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
      if (self.generation == generation)
        [self whenDrawn:act again:again - 1];
    });
  };
  [self own:@"document.hidden"
       done:^(id hidden) {
         if (!hidden) {
           retry();
           return;
         }
         BOOL kept = self.awake != 0;
         if ([hidden isEqual:@NO] && !kept) {
           act(nil);
           return;
         }
         [self stayAwake];
         // The second frame begins once the first is made, and a page that was
         // busy until its time was up gets a moment more for them. One that
         // took a press or a key since it counts as seen takes more. Text says
         // nothing: Chromium does not drop it.
         NSString *drawn = [NSString
             stringWithFormat:@"performance.getEntriesByType('paint').length>0%@||new Promise(done=>{"
                              @"setTimeout(()=>setTimeout(()=>done(%@),200),4800);"
                              @"requestAnimationFrame(()=>requestAnimationFrame(()=>done(true)))})",
                              kept ? [NSString stringWithFormat:@"||%@.slice(1,3).some(n=>n)", countScript] : @"",
                              countScript];
         [self own:drawn
              done:^(id answer) {
                if (answer)
                  act([answer isKindOfClass:NSArray.class] ? answer : nil);
                else
                  retry();
              }];
       }];
}
- (void)stayAwake {
  static NSUInteger last;
  NSUInteger turn = self.awake = ++last;
  [self inspection:@"Emulation.setFocusEmulationEnabled" params:@{@"enabled" : @YES}];
  __weak Page *weak = self;
  dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 60 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{
    Page *page = weak;
    if (page.awake != turn)
      return;
    page.awake = 0;
    [page inspection:@"Emulation.setFocusEmulationEnabled" params:@{@"enabled" : @NO}];
  });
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
  if (!self.response || !host)
    return;
  if (!webDocument(self.address)) {
    [self cancel:@"This command requires a web page"];
    return;
  }
  NSString *expression =
      [NSString stringWithFormat:@"document.querySelector(%@)", literal(selector)];
  NSString *group = [NSString stringWithFormat:@"moonship-%lu", (unsigned long)self.generation];
  self.objectGroup = group;
  // The element is found and its place read in Moonship's world, where a
  // page's own changes to `getBoundingClientRect`, `elementFromPoint` or
  // `querySelector` do not reach: a node in the frame that holds it, a
  // selector in the main frame. Only answers for this command are taken.
  NSUInteger generation = self.generation;
  BOOL (^current)(void) = ^BOOL {
    return self.generation == generation && self.response != nil;
  };
  void (^use)(NSString *) = ^(NSString *obj) {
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
  };
  [self frames:^(NSArray<NSString *> *frames) {
    if (!current())
      return;
    if (node) {
      [self resolve:ref frames:frames at:0 group:group done:^(NSString *object) {
        if (!current())
          return;
        if (object)
          use(object);
        else
          [self cancel:@"No matching element. Take a fresh snapshot."];
      }];
      return;
    }
    [self worldOf:frames.firstObject
             done:^(NSNumber *context, NSString *error) {
               if (!current())
                 return;
               if (!context) {
                 [self cancel:error ?: @"No matching element. Take a fresh snapshot."];
                 return;
               }
               [self ask:@"Runtime.evaluate"
                    params:@{@"expression" : expression, @"contextId" : context, @"objectGroup" : group}
                     limit:64 * 1024
                      done:^(NSDictionary *r, NSString *failed) {
                        if (!current())
                          return;
                        NSString *obj = pageText(pageObject(r[@"result"])[@"objectId"], 1024);
                        if (failed || !obj || r[@"exceptionDetails"]) {
                          [self cancel:failed
                                           ?: (r[@"exceptionDetails"]
                                                   ? @"Invalid selector"
                                                   : @"No matching element. Take a fresh snapshot.")];
                          return;
                        }
                        use(obj);
                      }];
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
  if (self.awake)
    [self stayAwake];
  NSUInteger generation = ++self.generation;
  __weak Page *weak = self;
  dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 25 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{
    Page *p = weak;
    if (p && p.generation == generation)
      [p cancel:@"Browser command timed out. Check the page before retrying."];
  });
  BOOL input = [@[ @"click", @"hover", @"type", @"key", @"fill", @"select", @"scroll" ] containsObject:op] ||
               ([op isEqual:@"cdp"] && count > 2 && [args[2] hasPrefix:@"Input."]);
  if (!input) {
    [self act:args];
    return;
  }
  // Chromium drops no move of the pointer, and does not answer for a wheel
  // the page did not get.
  BOOL dropped = [@[ @"click", @"type", @"key", @"fill" ] containsObject:op];
  [self whenDrawn:^(NSArray *undrawn) {
    self.undrawn = dropped ? undrawn : nil;
    [self act:args];
  }
            again:20];
}
- (void)act:(NSArray<NSString *> *)args {
  NSString *op = args.firstObject;
  NSUInteger count = args.count;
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
        // Pointed at one after another, as the page's menu has it here, they
        // are kept in a list with a command of its own.
        NSUInteger kept = self.elements.count;
        [self cancel:kept ? [NSString stringWithFormat:@"The user pointed at %lu element%@ of this page. Read %@ "
                                                       @"with browser elements.",
                                                       (unsigned long)kept, kept == 1 ? @"" : @"s",
                                                       kept == 1 ? @"it" : @"them"]
                     : self.picking
                         ? @"Waiting for the user to point at an element. Read it with browser elements."
                         : @"No element pointed at. Ask the user to choose Point at Elements in the "
                           @"page's “…” menu, then read them with browser elements."];
        return;
      }
      [self call:@"DOM.describeNode"
          params:@{@"backendNodeId" : node, @"depth" : @0}
            done:^(NSDictionary *result, NSString *error) {
              NSDictionary *n = pageObject(result[@"node"]);
              if (error || !n) {
                [self cancel:@"The element is gone. Ask the user to point at it again."];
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
    // The elements the person pointed at, with their notes and pictures. The
    // pictures are files of this computer: an agent of another has the page.
    if ([op isEqual:@"elements"]) {
      NSMutableArray *rows = [NSMutableArray array];
      for (NSDictionary *element in self.elements) {
        NSMutableDictionary *row = element.mutableCopy;
        if (computerOf(self.profile).length)
          row[@"picture"] = @"none: the page is drawn on the person's computer";
        [rows addObject:row];
      }
      [self result:rows];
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
    if ([op isEqual:@"appearance"] && [@[ @"light", @"dark", @"reset" ] containsObject:arg]) {
      [self tellMedium:[self mediumWith:[arg isEqual:@"reset"] ? nil : arg]];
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
    if (computerOf(self.profile).length && pastes(args[2], params)) {
      [self cancel:@"The clipboard is the person's, on their own computer. Use type for text."];
      return;
    }
    // What it says of light and dark is the page's look from then on.
    if ([args[2] isEqual:@"Emulation.setEmulatedMedia"])
      [self tellMedium:params];
    else
      [self simple:args[2] params:params];
    return;
  }
  [self cancel:@"Invalid browser command or arguments. See moonship browser help"];
}
@end
