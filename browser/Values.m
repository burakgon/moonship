#import "Values.h"

double pageNumber(id value) {
  if (![value isKindOfClass:NSNumber.class])
    return 0;
  double n = [value doubleValue];
  return isfinite(n) ? n : 0;
}

NSString *pageText(id value, NSUInteger limit) {
  if (![value isKindOfClass:NSString.class])
    return nil;
  NSString *s = value;
  if (s.length <= limit)
    return s;
  return [s substringToIndex:[s rangeOfComposedCharacterSequenceAtIndex:limit].location];
}

// What ends a line or is not seen: each run of them is one space.
static NSCharacterSet *breaks(void) {
  static NSCharacterSet *set;
  static dispatch_once_t once;
  dispatch_once(&once, ^{
    NSMutableCharacterSet *all = NSMutableCharacterSet.whitespaceAndNewlineCharacterSet;
    [all formUnionWithCharacterSet:NSCharacterSet.controlCharacterSet];
    [all formUnionWithCharacterSet:NSCharacterSet.illegalCharacterSet];
    set = all.copy;
  });
  return set;
}

// What cannot be seen in a page's text, Unicode's Cc and Cf, but for line
// breaks and tabs: tag characters, bidi overrides, zero-width ones.
static NSString *withoutUnseen(NSString *s) {
  static NSCharacterSet *set;
  static dispatch_once_t once;
  dispatch_once(&once, ^{
    NSMutableCharacterSet *unseen = NSCharacterSet.controlCharacterSet.mutableCopy;
    [unseen removeCharactersInString:@"\n\t\r"];
    set = unseen.copy;
  });
  if (!s || [s rangeOfCharacterFromSet:set].location == NSNotFound)
    return s;
  return [[s componentsSeparatedByCharactersInSet:set] componentsJoinedByString:@""];
}

NSString *pageLine(id value, NSUInteger limit) {
  // Cut before it is walked: a page may send megabytes.
  NSString *s = pageText(value, limit * 8 + 64);
  if (!s)
    return nil;
  NSMutableArray *words = [NSMutableArray array];
  for (NSString *word in [s componentsSeparatedByCharactersInSet:breaks()])
    if (word.length)
      [words addObject:word];
  return pageText([words componentsJoinedByString:@" "], limit);
}

NSDictionary *pageObject(id value) {
  return [value isKindOfClass:NSDictionary.class] ? value : nil;
}

NSData *jsonData(id value) {
  id written = value ?: NSNull.null;
  if (![NSJSONSerialization isValidJSONObject:@[ written ]])
    return nil;
  @try {
    return [NSJSONSerialization dataWithJSONObject:written
                                           options:NSJSONWritingFragmentsAllowed
                                             error:NULL];
  } @catch (NSException *exception) {
    return nil;
  }
}

// Far past any page's pixels, and summed twice still finite.
static double bounded(double n) {
  return MAX(-1e7, MIN(n, 1e7));
}

static NSDictionary *numbers(id value, NSArray<NSString *> *names) {
  NSDictionary *given = pageObject(value);
  NSMutableDictionary *out = [NSMutableDictionary dictionary];
  for (NSString *name in names)
    out[name] = @(bounded(pageNumber(given[name])));
  return out;
}

// Its pairs of names and values, at most `most`, each on one line, in the
// order of their names.
static NSDictionary *pairs(id value, NSUInteger most) {
  NSDictionary *given = pageObject(value);
  NSMutableDictionary *out = [NSMutableDictionary dictionary];
  NSArray *names = [given.allKeys filteredArrayUsingPredicate:[NSPredicate predicateWithBlock:^BOOL(id name, NSDictionary *b) {
    return [name isKindOfClass:NSString.class];
  }]];
  for (NSString *name in [names sortedArrayUsingSelector:@selector(compare:)]) {
    NSString *key = pageLine(name, 64), *text = pageLine(given[name], 201);
    if (key.length && text)
      out[key] = text;
    if (out.count >= most)
      break;
  }
  return out;
}

NSMutableDictionary *elementEntry(id value) {
  NSDictionary *given = pageObject(value);
  if (!given)
    return nil;
  NSMutableDictionary *entry = [NSMutableDictionary dictionary];
  // The script cuts each to its limit and marks the cut with one more
  // character; one line each but the HTML.
  NSDictionary *lines = @{
    @"tag" : @64,
    @"selector" : @701,
    @"text" : @201,
    @"role" : @64,
    @"name" : @121,
    @"path" : @400,
    @"url" : @2048,
    @"title" : @201,
    @"address" : @2049
  };
  for (NSString *name in lines)
    entry[name] = pageLine(given[name], [lines[name] unsignedIntegerValue]) ?: @"";
  entry[@"html"] = withoutUnseen(pageText(given[@"html"], ElementHTML + 1)) ?: @"";
  entry[@"attributes"] = pairs(given[@"attributes"], 24);
  entry[@"styles"] = pairs(given[@"styles"], 32);
  entry[@"rect"] = numbers(given[@"rect"], @[ @"x", @"y", @"width", @"height" ]);
  entry[@"scroll"] = numbers(given[@"scroll"], @[ @"x", @"y" ]);
  entry[@"viewport"] = numbers(given[@"viewport"], @[ @"width", @"height" ]);
  // A frame Moonship could not enter: kept whole as one element.
  entry[@"outside"] = @([given[@"outside"] isEqual:@YES]);
  return entry;
}

NSDictionary *elementClip(NSDictionary *entry) {
  NSDictionary *r = pageObject(entry[@"rect"]), *scroll = pageObject(entry[@"scroll"]),
               *view = pageObject(entry[@"viewport"]);
  double rx = bounded(pageNumber(r[@"x"])), ry = bounded(pageNumber(r[@"y"]));
  double x = MAX(rx, 0), y = MAX(ry, 0);
  double right = MIN(rx + bounded(pageNumber(r[@"width"])), bounded(pageNumber(view[@"width"])));
  double bottom = MIN(ry + bounded(pageNumber(r[@"height"])), bounded(pageNumber(view[@"height"])));
  if (right - x < 2 || bottom - y < 2)
    return nil;
  double side = MAX(right - x, bottom - y);
  return @{
    @"x" : @(x + bounded(pageNumber(scroll[@"x"]))),
    @"y" : @(y + bounded(pageNumber(scroll[@"y"]))),
    @"width" : @(right - x),
    @"height" : @(bottom - y),
    @"scale" : @(side > 1600 ? 1600 / side : 1)
  };
}
