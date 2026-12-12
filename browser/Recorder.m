// Only pixels returned by Page.captureScreenshot can reach the encoder.
#import "Video.h"
#import <AVFoundation/AVFoundation.h>
#import <AVKit/AVKit.h>
#import <ImageIO/ImageIO.h>

@interface PageMovie : NSObject <MoonshipVideo>
@property(nonatomic, strong) NSURL *folder, *file;
@property(nonatomic, strong) AVAssetWriter *writer;
@property(nonatomic, strong) AVAssetWriterInput *input;
@property(nonatomic, strong) AVAssetWriterInputPixelBufferAdaptor *buffers;
@property(nonatomic, strong) AVPlayer *player;
@property(nonatomic) CMTime last;
@end

@implementation PageMovie
- (void)dealloc {
  if (_writer.status == AVAssetWriterStatusWriting)
    [_writer cancelWriting];
  if (_folder)
    [NSFileManager.defaultManager removeItemAtURL:_folder error:nil];
}

- (BOOL)begin:(CGSize)size {
  NSString *name = [NSTemporaryDirectory() stringByAppendingPathComponent:@"Moonship-XXXXXX"];
  char path[PATH_MAX];
  if (![name getFileSystemRepresentation:path maxLength:sizeof(path)] || !mkdtemp(path))
    return NO;
  self.folder = [NSURL fileURLWithFileSystemRepresentation:path isDirectory:YES relativeToURL:nil];
  self.file = [self.folder URLByAppendingPathComponent:@"Capture.mp4"];
  self.writer = [AVAssetWriter assetWriterWithURL:self.file fileType:AVFileTypeMPEG4 error:nil];
  CGFloat scale = MIN(1, 1920 / MAX(size.width, size.height));
  NSNumber *width = @(MAX(16, 2 * (int)round(size.width * scale / 2)));
  NSNumber *height = @(MAX(16, 2 * (int)round(size.height * scale / 2)));
  NSDictionary *settings = @{
    AVVideoCodecKey : AVVideoCodecTypeH264,
    AVVideoWidthKey : width,
    AVVideoHeightKey : height,
    AVVideoCompressionPropertiesKey : @{
      AVVideoAverageBitRateKey : @3000000,
      AVVideoExpectedSourceFrameRateKey : @12,
      AVVideoMaxKeyFrameIntervalKey : @24
    }
  };
  self.input = [AVAssetWriterInput assetWriterInputWithMediaType:AVMediaTypeVideo
                                                  outputSettings:settings];
  self.input.expectsMediaDataInRealTime = YES;
  self.buffers = [AVAssetWriterInputPixelBufferAdaptor
      assetWriterInputPixelBufferAdaptorWithAssetWriterInput:self.input
                                 sourcePixelBufferAttributes:@{
                                   (id)
                                   kCVPixelBufferPixelFormatTypeKey : @(kCVPixelFormatType_32BGRA),
                                   (id)kCVPixelBufferWidthKey : width,
                                   (id)kCVPixelBufferHeightKey : height,
                                   (id)kCVPixelBufferCGBitmapContextCompatibilityKey : @YES
                                 }];
  if (![self.writer canAddInput:self.input])
    return NO;
  [self.writer addInput:self.input];
  if (![self.writer startWriting])
    return NO;
  [self.writer startSessionAtSourceTime:kCMTimeZero];
  return YES;
}

- (BOOL)append:(NSData *)png time:(NSTimeInterval)elapsed {
  CGImageSourceRef source = png ? CGImageSourceCreateWithData((__bridge CFDataRef)png, NULL) : NULL;
  if (!source)
    return NO;
  CGImageRef image = CGImageSourceCreateImageAtIndex(source, 0, NULL);
  CFRelease(source);
  if (!image)
    return NO;
  CGSize size = CGSizeMake(CGImageGetWidth(image), CGImageGetHeight(image));
  BOOL ready = self.writer ? self.writer.status == AVAssetWriterStatusWriting : [self begin:size];
  BOOL ok = NO;
  if (ready && self.buffers.pixelBufferPool) {
    if (!self.input.readyForMoreMediaData) {
      CGImageRelease(image);
      return YES; // Skip a frame under back pressure.
    }
    CVPixelBufferRef pixels = NULL;
    if (CVPixelBufferPoolCreatePixelBuffer(NULL, self.buffers.pixelBufferPool, &pixels) ==
        kCVReturnSuccess) {
      if (CVPixelBufferLockBaseAddress(pixels, 0) == kCVReturnSuccess) {
        size_t w = CVPixelBufferGetWidth(pixels), h = CVPixelBufferGetHeight(pixels);
        CGColorSpaceRef cs = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        CGContextRef ctx = CGBitmapContextCreate(
            CVPixelBufferGetBaseAddress(pixels), w, h, 8, CVPixelBufferGetBytesPerRow(pixels), cs,
            kCGBitmapByteOrder32Little | (CGBitmapInfo)kCGImageAlphaNoneSkipFirst);
        CGColorSpaceRelease(cs);
        if (ctx) {
          CGRect bounds = CGRectMake(0, 0, w, h);
          CGContextSetRGBFillColor(ctx, 0, 0, 0, 1);
          CGContextFillRect(ctx, bounds);
          // A JPEG from Chromium flattens transparent canvases to black.
          // Composite the original alpha against the page's white canvas.
          CGRect page = AVMakeRectWithAspectRatioInsideRect(size, bounds);
          CGContextSetRGBFillColor(ctx, 1, 1, 1, 1);
          CGContextFillRect(ctx, page);
          CGContextDrawImage(ctx, page, image);
          CGContextRelease(ctx);
        }
        CVPixelBufferUnlockBaseAddress(pixels, 0);
        if (ctx) {
          CMTime t = CMTIME_IS_VALID(self.last)
                         ? CMTimeMakeWithSeconds(MIN(elapsed, 60.0 - 1.0 / 600.0), 600)
                         : kCMTimeZero;
          ok = [self.buffers appendPixelBuffer:pixels withPresentationTime:t];
          if (ok)
            self.last = t;
        }
      }
      CVPixelBufferRelease(pixels);
    }
  }
  CGImageRelease(image);
  return ok;
}

- (void)finish:(NSTimeInterval)duration done:(void (^)(NSData *))done {
  if (self.writer.status != AVAssetWriterStatusWriting || !CMTIME_IS_VALID(self.last)) {
    done(nil);
    return;
  }
  CMTime end =
      CMTimeMakeWithSeconds(MIN(60, MAX(duration, CMTimeGetSeconds(self.last) + 0.08)), 600);
  [self.writer endSessionAtSourceTime:end];
  [self.input markAsFinished];
  [self.writer finishWritingWithCompletionHandler:^{
    NSNumber *size;
    [self.file getResourceValue:&size forKey:NSURLFileSizeKey error:nil];
    NSData *data = nil;
    if (self.writer.status == AVAssetWriterStatusCompleted &&
        size.unsignedLongLongValue <= 32 * 1024 * 1024)
      data = [NSData dataWithContentsOfURL:self.file];
    self.buffers = nil;
    self.input = nil;
    self.writer = nil;
    done(data);
  }];
}

- (NSView *)preview:(NSRect)frame {
  AVPlayerView *view = [[AVPlayerView alloc] initWithFrame:frame];
  view.controlsStyle = AVPlayerViewControlsStyleInline;
  view.showsSharingServiceButton = NO;
  self.player = [AVPlayer playerWithURL:self.file];
  view.player = self.player;
  return view;
}
- (void)pause {
  [self.player pause];
}
@end
