// Now Playing, remote commands and the Dock tile for the book playing.
#import <AppKit/AppKit.h>
#import <MediaPlayer/MediaPlayer.h>

// Command handlers take an event most of them do not need.
#pragma clang diagnostic ignored "-Wunused-parameter"

typedef void (*ba_media_command_fn)(int32_t kind, double value);

enum { BACommandPlay = 0, BACommandPause = 1, BACommandToggle = 2, BACommandSkip = 3, BACommandSeek = 4, BACommandNext = 5, BACommandPrevious = 6 };

static ba_media_command_fn gOnCommand;

// The Dock tile while a book is loaded: its cover on the icon grid, with
// progress through the chapter playing along the bottom.
@interface BADockCover : NSView
@property (nonatomic, strong) NSImage *cover;
@property (nonatomic) double progress;
@property (nonatomic) BOOL playing;
/// 0 shows the app icon, 1 the cover; in between while it changes.
@property (nonatomic) double appear;
@end

@implementation BADockCover {
    // The cover, its shape, shadow and scrim, drawn once per cover and size:
    // the frames while playing only add the bar and its light on top.
    NSImage *_base;
    NSImage *_baseCover;
    NSSize _baseSize;
}

static NSBezierPath *BAShape(NSRect bounds, NSRect *shapeOut) {
    CGFloat side = MIN(bounds.size.width, bounds.size.height);
    // Apple's icon grid: an 824 pt shape on a 1024 pt canvas.
    CGFloat inset = side * 100.0 / 1024.0;
    NSRect square = NSMakeRect(NSMidX(bounds) - side / 2, NSMidY(bounds) - side / 2, side, side);
    NSRect shape = NSInsetRect(square, inset, inset);
    *shapeOut = shape;
    CGFloat radius = shape.size.width * 0.225;
    return [NSBezierPath bezierPathWithRoundedRect:shape xRadius:radius yRadius:radius];
}

- (NSImage *)base {
    NSRect bounds = self.bounds;
    if (_base != nil && _baseCover == self.cover && NSEqualSizes(_baseSize, bounds.size)) {
        return _base;
    }
    CGFloat side = MIN(bounds.size.width, bounds.size.height);
    NSImage *cover = self.cover ?: NSApp.applicationIconImage;
    _base = [NSImage imageWithSize:bounds.size
                           flipped:NO
                    drawingHandler:^BOOL(NSRect rect) {
                        NSRect shape;
                        NSBezierPath *outline = BAShape(rect, &shape);
                        [NSGraphicsContext saveGraphicsState];
                        NSShadow *shadow = [[NSShadow alloc] init];
                        shadow.shadowColor = [NSColor colorWithWhite:0 alpha:0.3];
                        shadow.shadowOffset = NSMakeSize(0, -side * 0.01);
                        shadow.shadowBlurRadius = side * 0.03;
                        [shadow set];
                        [[NSColor blackColor] setFill];
                        [outline fill];
                        [NSGraphicsContext restoreGraphicsState];

                        [NSGraphicsContext saveGraphicsState];
                        [outline addClip];
                        if (cover != nil) {
                            // Fill the shape, cropping a cover that is not square.
                            NSSize size = cover.size;
                            CGFloat scale = MAX(shape.size.width / MAX(size.width, 1), shape.size.height / MAX(size.height, 1));
                            NSSize drawn = NSMakeSize(size.width * scale, size.height * scale);
                            NSRect target = NSMakeRect(NSMidX(shape) - drawn.width / 2, NSMidY(shape) - drawn.height / 2,
                                                       drawn.width, drawn.height);
                            [cover drawInRect:target fromRect:NSZeroRect operation:NSCompositingOperationSourceOver fraction:1];
                        }
                        // A scrim keeps the bar readable on light covers.
                        NSRect scrim = NSMakeRect(shape.origin.x, shape.origin.y, shape.size.width, shape.size.height * 0.32);
                        NSGradient *gradient = [[NSGradient alloc] initWithStartingColor:[NSColor colorWithWhite:0 alpha:0.5]
                                                                             endingColor:[NSColor colorWithWhite:0 alpha:0]];
                        [gradient drawInRect:scrim angle:90];
                        [NSGraphicsContext restoreGraphicsState];
                        return YES;
                    }];
    // Render it now, once, rather than on every frame that draws it.
    _base = [[NSImage alloc] initWithCGImage:[_base CGImageForProposedRect:NULL context:nil hints:nil]
                                        size:bounds.size];
    _baseCover = self.cover;
    _baseSize = bounds.size;
    return _base;
}

- (void)drawRect:(NSRect)dirtyRect {
    NSRect bounds = self.bounds;
    CGFloat side = MIN(bounds.size.width, bounds.size.height);
    double appear = MIN(MAX(self.appear, 0), 1);
    // The app icon shows through while the cover fades in or out.
    if (appear < 1 && NSApp.applicationIconImage != nil) {
        [NSApp.applicationIconImage drawInRect:bounds
                                      fromRect:NSZeroRect
                                     operation:NSCompositingOperationSourceOver
                                      fraction:1 - appear];
    }
    if (appear <= 0) {
        return;
    }
    CGContextRef context = NSGraphicsContext.currentContext.CGContext;
    CGContextSaveGState(context);
    // Grows into place from slightly smaller, unless Reduce Motion is on.
    if (appear < 1 && !NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion) {
        CGFloat scale = 0.88 + 0.12 * appear;
        CGContextTranslateCTM(context, NSMidX(bounds), NSMidY(bounds));
        CGContextScaleCTM(context, scale, scale);
        CGContextTranslateCTM(context, -NSMidX(bounds), -NSMidY(bounds));
    }
    CGContextSetAlpha(context, appear);
    CGContextBeginTransparencyLayer(context, NULL);

    [[self base] drawInRect:bounds fromRect:NSZeroRect operation:NSCompositingOperationSourceOver fraction:1];

    NSRect shape;
    NSBezierPath *outline = BAShape(bounds, &shape);
    [NSGraphicsContext saveGraphicsState];
    [outline addClip];
    CGFloat barHeight = MAX(side * 0.045, 2);
    CGFloat barInset = shape.size.width * 0.12;
    NSRect track = NSMakeRect(shape.origin.x + barInset, shape.origin.y + shape.size.height * 0.09,
                              shape.size.width - barInset * 2, barHeight);
    [[NSColor colorWithWhite:1 alpha:0.35] setFill];
    [[NSBezierPath bezierPathWithRoundedRect:track xRadius:barHeight / 2 yRadius:barHeight / 2] fill];
    double progress = MIN(MAX(self.progress, 0), 1);
    if (progress > 0) {
        NSRect fill = track;
        fill.size.width = MAX(track.size.width * progress, barHeight);
        NSBezierPath *filled = [NSBezierPath bezierPathWithRoundedRect:fill xRadius:barHeight / 2 yRadius:barHeight / 2];
        if (self.playing) {
            // Brightest at the leading edge, inside the bar's own shape.
            CGFloat locations[] = {0, MIN(MAX(1 - barHeight * 6 / fill.size.width, 0.01), 0.99), 1};
            NSArray<NSColor *> *colors = @[
                [NSColor colorWithWhite:1 alpha:0.6], [NSColor colorWithWhite:1 alpha:0.75], [NSColor colorWithWhite:1 alpha:1]
            ];
            NSGradient *lit = [[NSGradient alloc] initWithColors:colors
                                                     atLocations:locations
                                                      colorSpace:NSColorSpace.genericRGBColorSpace];
            [lit drawInBezierPath:filled angle:0];
        } else {
            [[NSColor colorWithWhite:1 alpha:0.75] setFill];
            [filled fill];
        }
    }
    [NSGraphicsContext restoreGraphicsState];

    CGContextEndTransparencyLayer(context);
    CGContextRestoreGState(context);
}
@end

static NSString *gCoverPath;
static NSImage *gCover;
static MPMediaItemArtwork *gArtwork;
static BADockCover *gDockView;
static BOOL gDockPlaying;

void ba_media_start(ba_media_command_fn on_command) {
    gOnCommand = on_command;
    MPRemoteCommandCenter *center = MPRemoteCommandCenter.sharedCommandCenter;
    [center.playCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
        gOnCommand(BACommandPlay, 0);
        return MPRemoteCommandHandlerStatusSuccess;
    }];
    [center.pauseCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
        gOnCommand(BACommandPause, 0);
        return MPRemoteCommandHandlerStatusSuccess;
    }];
    [center.togglePlayPauseCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
        gOnCommand(BACommandToggle, 0);
        return MPRemoteCommandHandlerStatusSuccess;
    }];
    center.skipForwardCommand.preferredIntervals = @[ @30 ];
    [center.skipForwardCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
        gOnCommand(BACommandSkip, ((MPSkipIntervalCommandEvent *)event).interval);
        return MPRemoteCommandHandlerStatusSuccess;
    }];
    center.skipBackwardCommand.preferredIntervals = @[ @30 ];
    [center.skipBackwardCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
        gOnCommand(BACommandSkip, -((MPSkipIntervalCommandEvent *)event).interval);
        return MPRemoteCommandHandlerStatusSuccess;
    }];
    [center.changePlaybackPositionCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
        gOnCommand(BACommandSeek, ((MPChangePlaybackPositionCommandEvent *)event).positionTime);
        return MPRemoteCommandHandlerStatusSuccess;
    }];
    // Media keys and the next/previous buttons of headphones skip or change
    // chapter, as chosen in Settings.
    [center.nextTrackCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
        gOnCommand(BACommandNext, 0);
        return MPRemoteCommandHandlerStatusSuccess;
    }];
    [center.previousTrackCommand addTargetWithHandler:^MPRemoteCommandHandlerStatus(MPRemoteCommandEvent *event) {
        gOnCommand(BACommandPrevious, 0);
        return MPRemoteCommandHandlerStatusSuccess;
    }];
}

static void BALoadCover(const char *cover) {
    NSString *path = cover ? [NSString stringWithUTF8String:cover] : nil;
    if ((path == nil && gCoverPath == nil) || [path isEqualToString:gCoverPath]) {
        return;
    }
    gCoverPath = path;
    gCover = path ? [[NSImage alloc] initWithContentsOfFile:path] : nil;
    gArtwork = nil;
    if (gCover != nil) {
        NSImage *image = gCover;
        gArtwork = [[MPMediaItemArtwork alloc] initWithBoundsSize:image.size
                                                   requestHandler:^NSImage *(CGSize size) {
                                                       return image;
                                                   }];
    }
}

// The change between the app icon and the cover: the Dock tile has no
// animation of its own, so it is redrawn about 60 times a second for the
// few hundred milliseconds it takes, then left alone.
static NSTimer *gTransition;
static double gTransitionTarget = 0;

static void BATransitionDock(double target, NSTimeInterval duration, void (^done)(void)) {
    NSDockTile *tile = NSApp.dockTile;
    [gTransition invalidate];
    gTransitionTarget = target;
    double from = gDockView.appear;
    if (fabs(target - from) < 0.001) {
        gDockView.appear = target;
        [tile display];
        if (done) {
            done();
        }
        return;
    }
    // Shorter when it starts part of the way there.
    duration *= fabs(target - from);
    NSDate *start = [NSDate date];
    gTransition = [NSTimer timerWithTimeInterval:1.0 / 60
                                         repeats:YES
                                           block:^(NSTimer *timer) {
                                               double t = MIN(-start.timeIntervalSinceNow / duration, 1);
                                               // Ease out (cubic): quick to start, gentle to land.
                                               double eased = 1 - pow(1 - t, 3);
                                               gDockView.appear = from + (target - from) * eased;
                                               [tile display];
                                               if (t >= 1) {
                                                   [timer invalidate];
                                                   if (timer == gTransition) {
                                                       gTransition = nil;
                                                   }
                                                   if (done) {
                                                       done();
                                                   }
                                               }
                                           }];
    [NSRunLoop.mainRunLoop addTimer:gTransition forMode:NSRunLoopCommonModes];
}

// The bar moves on its own between the app's updates, which come every few
// seconds: it knows where the chapter was, when, and how fast it plays, and
// redraws each time the bar has grown by a 1/400 step (under a pixel at any
// Dock size). A jump, such as a skip or a new chapter, glides there instead.
static const double kBarSteps = 400;
static double gAnchor;        // chapter progress at the last update
static double gAnchorTime;    // when that was, in seconds
static double gSpeed;         // progress per second while playing
static NSTimer *gTick;
static NSTimer *gGlide;

static double BANow(void) {
    return NSProcessInfo.processInfo.systemUptime;
}

static double BAExpected(void) {
    return MIN(MAX(gAnchor + gSpeed * (BANow() - gAnchorTime), 0), 1);
}

static void BAShowProgress(double progress) {
    gDockView.progress = progress;
    // While the cover fades, that animation already redraws.
    if (gTransition == nil) {
        [NSApp.dockTile display];
    }
}

static void BAGlideBar(void) {
    [gGlide invalidate];
    double from = gDockView.progress;
    double start = BANow();
    const double duration = 0.35;
    gGlide = [NSTimer timerWithTimeInterval:1.0 / 60
                                    repeats:YES
                                      block:^(NSTimer *timer) {
                                          double t = MIN((BANow() - start) / duration, 1);
                                          double eased = 1 - pow(1 - t, 3);
                                          // Lands on where playback is now, not where it was.
                                          BAShowProgress(from + (BAExpected() - from) * eased);
                                          if (t >= 1) {
                                              [timer invalidate];
                                              if (timer == gGlide) {
                                                  gGlide = nil;
                                              }
                                          }
                                      }];
    [NSRunLoop.mainRunLoop addTimer:gGlide forMode:NSRunLoopCommonModes];
}

static void BAScheduleTick(void) {
    [gTick invalidate];
    gTick = nil;
    if (gSpeed <= 0) {
        return;
    }
    // One step's worth of playback, kept between 1/30 s and 2 s.
    NSTimeInterval interval = MIN(MAX(1 / (gSpeed * kBarSteps), 1.0 / 30), 2);
    gTick = [NSTimer timerWithTimeInterval:interval
                                   repeats:YES
                                     block:^(NSTimer *timer) {
                                         if (gGlide != nil) {
                                             return;
                                         }
                                         double expected = BAExpected();
                                         if (floor(expected * kBarSteps) != floor(gDockView.progress * kBarSteps)) {
                                             BAShowProgress(expected);
                                         }
                                     }];
    gTick.tolerance = interval * 0.1;
    [NSRunLoop.mainRunLoop addTimer:gTick forMode:NSRunLoopCommonModes];
}

static void BAUpdateDock(double progress, double length, double rate, bool playing) {
    NSDockTile *tile = NSApp.dockTile;
    if (gDockView == nil) {
        gDockView = [[BADockCover alloc] initWithFrame:NSMakeRect(0, 0, tile.size.width, tile.size.height)];
    }
    BOOL arriving = tile.contentView != gDockView || gTransitionTarget < 1;
    progress = MIN(MAX(progress, 0), 1);
    double shown = gDockView.progress;
    double speed = playing && length > 0 ? MAX(rate, 0) / length : 0;
    BOOL restyled = gDockView.cover != gCover || gDockPlaying != playing;
    BOOL speedChanged = fabs(speed - gSpeed) > 1e-9;
    gAnchor = progress;
    gAnchorTime = BANow();
    gSpeed = speed;
    gDockView.cover = gCover;
    gDockView.playing = playing;
    gDockPlaying = playing;
    if (speedChanged || gTick == nil) {
        BAScheduleTick();
    }
    if (arriving) {
        [gGlide invalidate];
        gGlide = nil;
        gDockView.progress = progress;
        if (tile.contentView != gDockView) {
            gDockView.appear = 0;
            tile.contentView = gDockView;
        }
        BATransitionDock(1, 0.35, nil);
        return;
    }
    // More than two steps off is a jump: glide, unless Reduce Motion is on.
    if (fabs(progress - shown) * kBarSteps > 2 && gGlide == nil &&
        !NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion) {
        if (restyled) {
            [tile display];
        }
        BAGlideBar();
    } else if (gGlide == nil && (restyled || floor(progress * kBarSteps) != floor(shown * kBarSteps))) {
        BAShowProgress(progress);
    }
}

static void BAClearDock(void) {
    NSDockTile *tile = NSApp.dockTile;
    [gTick invalidate];
    gTick = nil;
    [gGlide invalidate];
    gGlide = nil;
    gSpeed = 0;
    if (tile.contentView == nil || gTransitionTarget == 0) {
        return;
    }
    BATransitionDock(0, 0.25, ^{
        tile.contentView = nil;
        [tile display];
    });
}

void ba_media_update(const char *title, const char *artist, const char *album, const char *album_artist,
                     const char *cover, double duration, double position,
                     double rate, bool playing, bool dock_cover, double dock_progress,
                     double dock_length) {
    BALoadCover(cover);
    NSMutableDictionary *info = [NSMutableDictionary dictionary];
    info[MPMediaItemPropertyTitle] = [NSString stringWithUTF8String:title] ?: @"";
    NSString *author = [NSString stringWithUTF8String:artist];
    if (author.length > 0) {
        info[MPMediaItemPropertyArtist] = author;
    }
    NSString *book = [NSString stringWithUTF8String:album];
    if (book.length > 0) {
        info[MPMediaItemPropertyAlbumTitle] = book;
    }
    NSString *writer = [NSString stringWithUTF8String:album_artist];
    if (writer.length > 0) {
        info[MPMediaItemPropertyAlbumArtist] = writer;
    }
    if (duration > 0) {
        info[MPMediaItemPropertyPlaybackDuration] = @(duration);
    }
    info[MPNowPlayingInfoPropertyElapsedPlaybackTime] = @(position);
    info[MPNowPlayingInfoPropertyPlaybackRate] = @(playing ? rate : 0.0);
    info[MPNowPlayingInfoPropertyDefaultPlaybackRate] = @(rate);
    info[MPNowPlayingInfoPropertyMediaType] = @(MPNowPlayingInfoMediaTypeAudio);
    if (gArtwork != nil) {
        info[MPMediaItemPropertyArtwork] = gArtwork;
    }
    MPNowPlayingInfoCenter *center = MPNowPlayingInfoCenter.defaultCenter;
    center.nowPlayingInfo = info;
    center.playbackState = playing ? MPNowPlayingPlaybackStatePlaying : MPNowPlayingPlaybackStatePaused;
    if (dock_cover) {
        BAUpdateDock(dock_progress, dock_length, rate, playing);
    } else {
        BAClearDock();
    }
}

void ba_media_clear(void) {
    MPNowPlayingInfoCenter *center = MPNowPlayingInfoCenter.defaultCenter;
    center.nowPlayingInfo = nil;
    center.playbackState = MPNowPlayingPlaybackStateStopped;
    BALoadCover(NULL);
    BAClearDock();
}
