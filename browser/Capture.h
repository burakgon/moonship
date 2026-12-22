#import "Page.h"
#import "Video.h"

@class Review;
@interface Capture : NSObject
@property(nonatomic, weak) Page *page;
@property(nonatomic, readonly) BOOL recording, busy, draft, reviewing;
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
- (void)reattach;
- (void)revoke;
- (void)publish:(NSData *)data details:(NSDictionary *)details;
- (BOOL)testReview:(NSString *)action;
- (NSArray *)testChoices;
- (NSString *)testLook;
- (double)testScale;
@end

@interface Review : NSObject <NSWindowDelegate>
@property(nonatomic) BOOL deferred;
@property(nonatomic, readonly) BOOL visible;
- (instancetype)initWithCapture:(Capture *)capture
                           data:(NSData *)data
                          video:(id<MoonshipVideo>)video;
- (void)show;
- (void)hide;
- (void)update;
- (BOOL)hasCover;
- (BOOL)testClick:(NSString *)action;
- (NSArray *)testChoices;
- (double)testScale;
- (BOOL)testDark;
@end
