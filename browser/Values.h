// Values a page or Chromium sent, read as what they should be. A value of
// another kind reads as nothing: it is never sent a message it does not
// answer, and nothing it holds ends the App. Foundation alone, so that a
// test runs it without Chromium.
#import <Foundation/Foundation.h>

// A finite number, else 0.
double pageNumber(id value);
// A string cut to `limit` characters, on whole characters, else nil.
NSString *pageText(id value, NSUInteger limit);
// The same on one line: each run of line breaks, tabs, other space and
// control or format characters becomes one space, none at the ends.
NSString *pageLine(id value, NSUInteger limit);
// A dictionary, else nil.
NSDictionary *pageObject(id value);
// JSON of `value`, or nil where JSON cannot hold it (a number that is not
// finite, a key that is not a string), never raising.
NSData *jsonData(id value);

// An element as Moonship keeps it of what its script answered: each
// string cut to its limit and on one line where it is one, each number
// finite, nothing else of what came. Nil where it is not an element.
NSMutableDictionary *elementEntry(id value);
// Where its picture is cut from the page, in the page's pixels and within
// its view: nil where too small to see.
NSDictionary *elementClip(NSDictionary *entry);
// What the copy of an element's HTML may hold at most, and its answer.
enum { ElementHTML = 4096, ElementAnswer = 64 * 1024 };
