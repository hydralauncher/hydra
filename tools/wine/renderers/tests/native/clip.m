// Writes the clip that src/movie.cpp plays: H.264, 320x240, 30 frames, each one grey in
// its own shade, 40 + 6 n, with a red field in the upper left quarter.
#import <AVFoundation/AVFoundation.h>

int main(int argc, char **argv) {
  @autoreleasepool {
    if (argc < 2) return 2;
    NSURL *url = [NSURL fileURLWithPath:@(argv[1])];
    [NSFileManager.defaultManager removeItemAtURL:url error:nil];
    AVAssetWriter *writer = [AVAssetWriter assetWriterWithURL:url fileType:AVFileTypeMPEG4 error:nil];
    AVAssetWriterInput *input = [AVAssetWriterInput assetWriterInputWithMediaType:AVMediaTypeVideo outputSettings:@{
      AVVideoCodecKey : AVVideoCodecTypeH264, AVVideoWidthKey : @320, AVVideoHeightKey : @240}];
    AVAssetWriterInputPixelBufferAdaptor *adaptor = [AVAssetWriterInputPixelBufferAdaptor
        assetWriterInputPixelBufferAdaptorWithAssetWriterInput:input
                                    sourcePixelBufferAttributes:@{
                                      (id)kCVPixelBufferPixelFormatTypeKey : @(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange),
                                      (id)kCVPixelBufferWidthKey : @320, (id)kCVPixelBufferHeightKey : @240}];
    [writer addInput:input];
    if (![writer startWriting]) return 1;
    [writer startSessionAtSourceTime:kCMTimeZero];
    for (int n = 0; n < 30; ++n) {
      while (!input.readyForMoreMediaData) usleep(1000);
      CVPixelBufferRef frame;
      if (CVPixelBufferPoolCreatePixelBuffer(nil, adaptor.pixelBufferPool, &frame)) return 1;
      CVPixelBufferLockBaseAddress(frame, 0);
      for (int plane = 0; plane < 2; ++plane) {
        uint8_t *base = CVPixelBufferGetBaseAddressOfPlane(frame, plane);
        size_t pitch = CVPixelBufferGetBytesPerRowOfPlane(frame, plane);
        int rows = plane ? 120 : 240;
        for (int y = 0; y < rows; ++y)
          for (int x = 0; x < 320; ++x) {
            int red = x < 160 && y < rows / 2;
            base[y * pitch + x] = plane ? (red ? (x & 1 ? 240 : 90) : 128) : (red ? 81 : 40 + 6 * n);
          }
      }
      CVPixelBufferUnlockBaseAddress(frame, 0);
      [adaptor appendPixelBuffer:frame withPresentationTime:CMTimeMake(n, 30)];
      CVPixelBufferRelease(frame);
    }
    [input markAsFinished];
    dispatch_semaphore_t done = dispatch_semaphore_create(0);
    [writer finishWritingWithCompletionHandler:^{ dispatch_semaphore_signal(done); }];
    dispatch_semaphore_wait(done, DISPATCH_TIME_FOREVER);
    return writer.status == AVAssetWriterStatusCompleted ? 0 : 1;
  }
}
