// The video frameworks load on the first recording, never on Terminal startup.
// The capture coordinator calls encode and finish on a private serial queue.
#import <AppKit/AppKit.h>

@protocol MoonshipVideo <NSObject>
- (BOOL)append:(NSData *)png time:(NSTimeInterval)elapsed;
- (void)finish:(NSTimeInterval)duration done:(void (^)(NSData *movie))done;
- (NSView *)preview:(NSRect)frame;
- (void)pause;
@end
