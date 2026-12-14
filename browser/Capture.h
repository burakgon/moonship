#import "Page.h"
#import "Video.h"

@class Review;
@interface Capture : NSObject
@property(nonatomic, weak) Page *page;
@property(nonatomic, readonly) BOOL recording, busy, draft;
@property(nonatomic, readonly) NSInteger seconds;
@property(nonatomic, readonly) unsigned recorder;
@property(nonatomic, readonly) NSDictionary *feedback;
@property(nonatomic, readonly) NSString *failure;
@property(nonatomic, readonly) int ticket;
+ (instancetype)forPage:(Page *)page;
- (void)receive:(NSString *)base64;
- (void)perform:(NSString *)op;
- (void)agent:(NSArray<NSString *> *)args terminal:(unsigned)caller reply:(Response)reply;
- (void)hide;
- (void)revoke;
- (void)publish:(NSData *)data details:(NSDictionary *)details;
- (BOOL)testReview:(NSString *)action;
@end

@interface Review : NSObject <NSWindowDelegate>
- (instancetype)initWithCapture:(Capture *)capture
                           data:(NSData *)data
                          video:(id<MoonshipVideo>)video;
- (void)show;
- (void)hide;
- (void)update;
- (BOOL)hasCover;
- (BOOL)testClick:(NSString *)action;
@end
