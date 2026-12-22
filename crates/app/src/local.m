// Reads an audiobook file's tags, chapters and cover with AVFoundation, for
// books imported from outside Audible.
#import <AVFoundation/AVFoundation.h>
#import <Foundation/Foundation.h>
#include <stdlib.h>
#include <string.h>

static NSString *first_string(NSArray<AVMetadataItem *> *items, NSArray<NSString *> *keys, NSArray<NSString *> *identifiers) {
    for (NSString *key in keys) {
        for (AVMetadataItem *item in [AVMetadataItem metadataItemsFromArray:items withKey:key keySpace:nil]) {
            NSString *value = item.stringValue;
            if (value.length) return value;
        }
    }
    for (NSString *identifier in identifiers) {
        for (AVMetadataItem *item in [AVMetadataItem metadataItemsFromArray:items filteredByIdentifier:identifier]) {
            NSString *value = item.stringValue;
            if (value.length) return value;
        }
    }
    return nil;
}

// ID3 uses "3/12". MP4 trkn and disk atoms store the number big-endian.
// Kept within 0...65535: the Rust side reads it as a u32, and a stray "-1"
// tag would otherwise make the whole file unreadable.
static NSInteger tag_number(NSArray<AVMetadataItem *> *items, NSString *id3, NSString *mp4) {
    for (AVMetadataItem *item in items) {
        if ([item.identifier isEqual:id3]) return MIN(MAX(item.stringValue.integerValue, 0), 65535);
        if ([item.identifier isEqual:mp4]) {
            NSData *data = item.dataValue;
            if (data.length >= 4) {
                const unsigned char *bytes = data.bytes;
                return bytes[2] * 256 + bytes[3];
            }
            return MIN(MAX(item.numberValue.integerValue, 0), 65535);
        }
    }
    return 0;
}

// 1 when the file holds copy-protected audio (FairPlay), which can't be read.
int ba_local_protected(const char *path) {
    @autoreleasepool {
        NSString *file = [NSString stringWithUTF8String:path];
        if (!file) return 0;
        AVURLAsset *asset = [AVURLAsset URLAssetWithURL:[NSURL fileURLWithPath:file] options:nil];
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
        return asset.hasProtectedContent ? 1 : 0;
#pragma clang diagnostic pop
    }
}

// JSON: {"title","track","disc","author","narrator","album","duration","chapters":[{"title","start","duration"}],"markers","cover":bool}.
// Writes the embedded cover image to cover_path when there is one. Caller frees.
char *ba_local_metadata(const char *path, const char *cover_path) {
    @autoreleasepool {
        NSString *file = [NSString stringWithUTF8String:path];
        if (!file) return NULL;
        NSURL *url = [NSURL fileURLWithPath:file];
        // Tags and chapters need no precise timing. The length comes from
        // AVAudioFile, which is exact and a few times faster than a precise
        // asset, which reads a whole MP3 to time it.
        AVURLAsset *asset = [AVURLAsset URLAssetWithURL:url options:nil];
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
        if (![asset tracksWithMediaType:AVMediaTypeAudio].count) return NULL;
        double duration = 0;
        AVAudioFile *audio = [[AVAudioFile alloc] initForReading:url error:nil];
        if (audio && audio.processingFormat.sampleRate > 0) duration = (double)audio.length / audio.processingFormat.sampleRate;
        if (!(duration > 0) || !isfinite(duration)) {
            AVURLAsset *precise = [AVURLAsset URLAssetWithURL:url options:@{AVURLAssetPreferPreciseDurationAndTimingKey: @YES}];
            CMTime time = precise.duration;
            duration = CMTIME_IS_NUMERIC(time) ? CMTimeGetSeconds(time) : 0;
        }
        NSMutableArray<AVMetadataItem *> *items = [NSMutableArray arrayWithArray:asset.commonMetadata];
        for (NSString *format in asset.availableMetadataFormats) {
            [items addObjectsFromArray:[asset metadataForFormat:format]];
        }
        NSMutableArray *chapters = [NSMutableArray array];
        NSArray<AVTimedMetadataGroup *> *groups = [asset chapterMetadataGroupsBestMatchingPreferredLanguages:[NSLocale preferredLanguages]];
        // Chapter tracks tagged "und" or another language match no preferred
        // language, so take the first locale that has any.
        for (NSLocale *locale in asset.availableChapterLocales) {
            if (groups.count) break;
            groups = [asset chapterMetadataGroupsWithTitleLocale:locale containingItemsWithCommonKeys:nil];
        }
#pragma clang diagnostic pop
        for (AVTimedMetadataGroup *group in groups) {
            NSString *title = first_string(group.items, @[AVMetadataCommonKeyTitle], @[]);
            // Some chapter tracks store the name under a plain "title" key.
            for (AVMetadataItem *item in group.items) {
                if (title.length) break;
                title = item.stringValue;
            }
            if (!title) title = @"";
            double start = CMTimeGetSeconds(group.timeRange.start);
            double length = CMTimeGetSeconds(group.timeRange.duration);
            if (!isfinite(start) || !isfinite(length)) continue;
            [chapters addObject:@{@"title": title, @"start": @(start), @"duration": @(length)}];
        }
        NSString *title = first_string(items, @[AVMetadataCommonKeyTitle], @[AVMetadataIdentifierID3MetadataTitleDescription, AVMetadataIdentifieriTunesMetadataSongName]);
        NSString *album = first_string(items, @[AVMetadataCommonKeyAlbumName], @[AVMetadataIdentifierID3MetadataAlbumTitle, AVMetadataIdentifieriTunesMetadataAlbum]);
        NSString *author = first_string(items, @[AVMetadataCommonKeyArtist, AVMetadataCommonKeyAuthor, AVMetadataCommonKeyCreator],
            @[AVMetadataIdentifierID3MetadataLeadPerformer, AVMetadataIdentifierID3MetadataBand, AVMetadataIdentifieriTunesMetadataArtist, AVMetadataIdentifieriTunesMetadataAlbumArtist]);
        NSString *narrator = first_string(items, @[],
            @[AVMetadataIdentifierID3MetadataComposer, AVMetadataIdentifieriTunesMetadataComposer]);
        NSString *markers = nil;
        for (AVMetadataItem *item in items) {
            NSString *value = item.stringValue;
            if ([value containsString:@"<Markers>"]) { markers = value; break; }
        }
        BOOL cover = NO;
        if (cover_path) {
            NSArray<AVMetadataItem *> *art = [AVMetadataItem metadataItemsFromArray:items withKey:AVMetadataCommonKeyArtwork keySpace:nil];
            if (!art.count) art = [AVMetadataItem metadataItemsFromArray:items filteredByIdentifier:AVMetadataIdentifierID3MetadataAttachedPicture];
            if (!art.count) art = [AVMetadataItem metadataItemsFromArray:items filteredByIdentifier:AVMetadataIdentifieriTunesMetadataCoverArt];
            for (AVMetadataItem *item in art) {
                NSData *data = item.dataValue;
                if (!data.length) continue;
                NSString *out = [NSString stringWithUTF8String:cover_path];
                if (out && [data writeToFile:out atomically:YES]) { cover = YES; break; }
            }
        }
        NSDictionary *result = @{
            @"title": title ?: [NSNull null],
            @"track": @(tag_number(items, AVMetadataIdentifierID3MetadataTrackNumber, AVMetadataIdentifieriTunesMetadataTrackNumber)),
            @"disc": @(tag_number(items, AVMetadataIdentifierID3MetadataPartOfASet, AVMetadataIdentifieriTunesMetadataDiscNumber)),
            @"album": album ?: [NSNull null],
            @"author": author ?: [NSNull null],
            @"narrator": narrator ?: [NSNull null],
            @"duration": @(isfinite(duration) ? duration : 0),
            @"chapters": chapters,
            @"markers": markers ?: [NSNull null],
            @"cover": @(cover),
        };
        NSData *json = [NSJSONSerialization dataWithJSONObject:result options:0 error:nil];
        if (!json) return NULL;
        char *out = malloc(json.length + 1);
        if (!out) return NULL;
        memcpy(out, json.bytes, json.length);
        out[json.length] = 0;
        return out;
    }
}


// ---- Covers -------------------------------------------------------------

#import <AppKit/AppKit.h>

static const CGFloat SIDE = 1200;

static CGContextRef square_context(void) {
    CGColorSpaceRef space = CGColorSpaceCreateDeviceRGB();
    CGContextRef context = CGBitmapContextCreate(NULL, SIDE, SIDE, 8, 0, space, (CGBitmapInfo)kCGImageAlphaPremultipliedLast);
    CGColorSpaceRelease(space);
    return context;
}

static BOOL write_png(CGContextRef context, const char *out_path) {
    CGImageRef image = CGBitmapContextCreateImage(context);
    if (!image) return NO;
    NSBitmapImageRep *rep = [[NSBitmapImageRep alloc] initWithCGImage:image];
    CGImageRelease(image);
    NSData *png = [rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
    NSString *out = [NSString stringWithUTF8String:out_path];
    return out && png.length && [png writeToFile:out atomically:YES];
}

// A portrait (or any) cover, centred on a soft wash of its own colours, as a
// square PNG. Near-square art is only re-encoded.
int ba_local_square_cover(const char *in_path, const char *out_path) {
    @autoreleasepool {
        NSString *in = [NSString stringWithUTF8String:in_path];
        NSImage *source = in ? [[NSImage alloc] initWithContentsOfFile:in] : nil;
        CGImageRef art = [source CGImageForProposedRect:NULL context:nil hints:nil];
        if (!art) return 0;
        CGFloat w = CGImageGetWidth(art), h = CGImageGetHeight(art);
        if (w < 1 || h < 1) return 0;
        CGContextRef context = square_context();
        if (!context) return 0;
        CGContextSetInterpolationQuality(context, kCGInterpolationHigh);
        CGFloat ratio = w / h;
        if (ratio > 0.92 && ratio < 1.08) {
            CGContextDrawImage(context, CGRectMake(0, 0, SIDE, SIDE), art);
        } else {
            // Backdrop: one flat colour, the cover's average, a little deeper.
            uint8_t pixel[4] = {0, 0, 0, 255};
            CGColorSpaceRef space = CGColorSpaceCreateDeviceRGB();
            CGContextRef one = CGBitmapContextCreate(pixel, 1, 1, 8, 4, space, (CGBitmapInfo)kCGImageAlphaPremultipliedLast);
            CGColorSpaceRelease(space);
            if (one) {
                CGContextSetInterpolationQuality(one, kCGInterpolationHigh);
                CGContextDrawImage(one, CGRectMake(0, 0, 1, 1), art);
                CGContextRelease(one);
            }
            CGContextSetRGBFillColor(context, pixel[0] / 255.0 * 0.8, pixel[1] / 255.0 * 0.8, pixel[2] / 255.0 * 0.8, 1);
            CGContextFillRect(context, CGRectMake(0, 0, SIDE, SIDE));
            CGFloat inset = SIDE * 0.08;
            CGFloat dh = SIDE - inset * 2, dw = dh * ratio;
            if (dw > SIDE - inset * 2) { dw = SIDE - inset * 2; dh = dw / ratio; }
            CGRect frame = CGRectMake((SIDE - dw) / 2, (SIDE - dh) / 2, dw, dh);
            CGContextSaveGState(context);
            CGColorRef shadow = CGColorCreateGenericRGB(0, 0, 0, 0.45);
            CGContextSetShadowWithColor(context, CGSizeMake(0, -14), 44, shadow);
            CGColorRelease(shadow);
            CGContextSetRGBFillColor(context, 0, 0, 0, 1);
            CGContextFillRect(context, frame);
            CGContextRestoreGState(context);
            CGContextDrawImage(context, frame, art);
        }
        BOOL ok = write_png(context, out_path);
        CGContextRelease(context);
        return ok ? 1 : 0;
    }
}

typedef struct { uint32_t field, deep, ink, accent; } Scheme;

// Deep, slightly muted fields with a warm or cool accent; all pass contrast
// with their ink colour at title size.
static const Scheme SCHEMES[] = {
    {0x22314F, 0x141D33, 0xF4EEE1, 0xE8B04B}, // ink blue, saffron
    {0x1F4034, 0x12271F, 0xF2ECDC, 0xD9C27A}, // forest, brass
    {0x5A2323, 0x381414, 0xF6E9DC, 0xF0A37A}, // oxblood, apricot
    {0x3D2747, 0x24152B, 0xF4E9F0, 0xE79BC1}, // plum, rose
    {0x173F44, 0x0C2629, 0xEEF3EE, 0xF2CF5B}, // teal, yellow
    {0x2C3038, 0x1A1D23, 0xF1EEE8, 0xFF7A59}, // slate, coral
    {0x7A4E17, 0x4E300A, 0xFBF3E2, 0xF6D28B}, // ochre, sand
    {0x4B5A47, 0x2E392C, 0xF3F0E3, 0xD8E3B0}, // sage, lime
    {0x13224A, 0x0A132C, 0xEDF2F7, 0x86D3C8}, // navy, mint
    {0x7B3317, 0x4D1C0A, 0xFBEFE3, 0xF5C9A0}, // rust, peach
};

static void set_fill(CGContextRef c, uint32_t rgb, CGFloat alpha) {
    CGContextSetRGBFillColor(c, ((rgb >> 16) & 255) / 255.0, ((rgb >> 8) & 255) / 255.0, (rgb & 255) / 255.0, alpha);
}
static void set_stroke(CGContextRef c, uint32_t rgb, CGFloat alpha) {
    CGContextSetRGBStrokeColor(c, ((rgb >> 16) & 255) / 255.0, ((rgb >> 8) & 255) / 255.0, (rgb & 255) / 255.0, alpha);
}
static NSColor *color(uint32_t rgb, CGFloat alpha) {
    return [NSColor colorWithSRGBRed:((rgb >> 16) & 255) / 255.0 green:((rgb >> 8) & 255) / 255.0 blue:(rgb & 255) / 255.0 alpha:alpha];
}

// xorshift, so the same seed always draws the same cover.
static uint64_t next_random(uint64_t *state) {
    uint64_t x = *state ? *state : 0x9E3779B97F4A7C15ull;
    x ^= x << 13; x ^= x >> 7; x ^= x << 17;
    *state = x;
    return x;
}
static CGFloat unit(uint64_t *state) { return (next_random(state) >> 11) * (1.0 / 9007199254740992.0); }

static void draw_field(CGContextRef c, const Scheme *s) {
    CGColorSpaceRef space = CGColorSpaceCreateDeviceRGB();
    CGFloat comps[8] = {
        ((s->field >> 16) & 255) / 255.0, ((s->field >> 8) & 255) / 255.0, (s->field & 255) / 255.0, 1,
        ((s->deep >> 16) & 255) / 255.0, ((s->deep >> 8) & 255) / 255.0, (s->deep & 255) / 255.0, 1,
    };
    CGFloat stops[2] = {0, 1};
    CGGradientRef gradient = CGGradientCreateWithColorComponents(space, comps, stops, 2);
    CGContextDrawLinearGradient(c, gradient, CGPointMake(0, SIDE), CGPointMake(0, 0), 0);
    CGGradientRelease(gradient);
    CGColorSpaceRelease(space);
}

static void draw_pattern(CGContextRef c, const Scheme *s, uint64_t *seed) {
    // Field: a gentle top-to-bottom gradient.
    draw_field(c, s);

    // The art lives in the top part; the text sits below it.
    CGFloat top = SIDE, floor = SIDE * 0.46;
    switch (next_random(seed) % 5) {
    case 0: { // Concentric rings from a corner.
        CGFloat x = unit(seed) < 0.5 ? SIDE * 0.1 : SIDE * 0.9, y = top - SIDE * 0.05;
        CGContextSetLineWidth(c, 14);
        for (int i = 1; i <= 9; i++) {
            set_stroke(c, s->accent, 0.85 - i * 0.08);
            CGContextStrokeEllipseInRect(c, CGRectMake(x - i * 70, y - i * 70, i * 140, i * 140));
        }
        break;
    }
    case 1: { // Sun over a striped horizon.
        CGFloat r = SIDE * (0.16 + unit(seed) * 0.06), cx = SIDE * (0.3 + unit(seed) * 0.4), cy = floor + SIDE * 0.2;
        set_fill(c, s->accent, 0.95);
        CGContextFillEllipseInRect(c, CGRectMake(cx - r, cy - r, r * 2, r * 2));
        set_fill(c, s->deep, 1);
        for (int i = 0; i < 6; i++) {
            CGFloat band = 8 + i * 6;
            CGContextFillRect(c, CGRectMake(0, cy - r * 0.1 - i * 34 - band, SIDE, band));
        }
        break;
    }
    case 2: { // A grid of dots that grow toward one side.
        int cols = 9, rows = 5;
        CGFloat gap = SIDE / cols;
        BOOL right = unit(seed) < 0.5;
        for (int row = 0; row < rows; row++) for (int col = 0; col < cols; col++) {
            CGFloat t = (CGFloat)(right ? col : cols - 1 - col) / (cols - 1);
            CGFloat r = 6 + t * t * (gap * 0.42);
            CGFloat x = gap * (col + 0.5), y = top - gap * (row + 0.6);
            set_fill(c, s->accent, 0.35 + t * 0.6);
            CGContextFillEllipseInRect(c, CGRectMake(x - r, y - r, r * 2, r * 2));
        }
        break;
    }
    case 3: { // Diagonal bands.
        CGContextSaveGState(c);
        CGContextClipToRect(c, CGRectMake(0, floor, SIDE, top - floor));
        CGContextTranslateCTM(c, SIDE / 2, (top + floor) / 2);
        CGContextRotateCTM(c, (unit(seed) < 0.5 ? 1 : -1) * M_PI / 5);
        for (int i = -7; i <= 7; i++) {
            BOOL accent = (i % 3) == 0;
            set_fill(c, accent ? s->accent : s->ink, accent ? 0.9 : 0.07);
            CGContextFillRect(c, CGRectMake(-SIDE, i * 90, SIDE * 2, accent ? 38 : 60));
        }
        CGContextRestoreGState(c);
        break;
    }
    default: { // Stacked arcs, like a rising half-sun pattern.
        CGFloat cx = SIDE * (0.25 + unit(seed) * 0.5);
        for (int i = 6; i >= 1; i--) {
            CGFloat r = i * 80;
            set_fill(c, (i % 2) ? s->accent : s->field, (i % 2) ? 0.9 : 1);
            CGContextFillEllipseInRect(c, CGRectMake(cx - r, floor + SIDE * 0.02 - r, r * 2, r * 2));
        }
        // Keep the text area clear of the lower half of the arcs.
        CGContextSaveGState(c);
        CGContextClipToRect(c, CGRectMake(0, 0, SIDE, floor + SIDE * 0.02));
        draw_field(c, s);
        CGContextRestoreGState(c);
        break;
    }
    }
}

// A generated cover: a pattern and palette picked by seed, the title in
// serif and the author in small capitals. Writes a square PNG.
int ba_local_generate_cover(const char *title_c, const char *author_c, uint64_t seed, const char *out_path) {
    @autoreleasepool {
        NSString *title = [NSString stringWithUTF8String:title_c] ?: @"Untitled";
        NSString *author = author_c ? [NSString stringWithUTF8String:author_c] : nil;
        CGContextRef c = square_context();
        if (!c) return 0;
        uint64_t state = seed;
        const Scheme *s = &SCHEMES[next_random(&state) % (sizeof SCHEMES / sizeof SCHEMES[0])];
        draw_pattern(c, s, &state);

        NSGraphicsContext *ns = [NSGraphicsContext graphicsContextWithCGContext:c flipped:NO];
        [NSGraphicsContext saveGraphicsState];
        [NSGraphicsContext setCurrentContext:ns];

        CGFloat margin = 96, width = SIDE - margin * 2, bottom = 92;
        CGFloat y = bottom;
        if (author.length) {
            NSFont *small = [NSFont systemFontOfSize:40 weight:NSFontWeightSemibold];
            NSDictionary *attrs = @{
                NSFontAttributeName: small,
                NSForegroundColorAttributeName: color(s->accent, 1),
                NSKernAttributeName: @4,
            };
            NSAttributedString *line = [[NSAttributedString alloc] initWithString:author.uppercaseString attributes:attrs];
            NSRect box = [line boundingRectWithSize:NSMakeSize(width, 200) options:NSStringDrawingUsesLineFragmentOrigin | NSStringDrawingTruncatesLastVisibleLine];
            [line drawWithRect:NSMakeRect(margin, y, width, ceil(box.size.height)) options:NSStringDrawingUsesLineFragmentOrigin | NSStringDrawingTruncatesLastVisibleLine];
            y += ceil(box.size.height) + 34;
            // A short rule between title and author.
            set_fill(c, s->ink, 0.5);
            CGContextFillRect(c, CGRectMake(margin, y - 18, 88, 4));
            y += 14;
        }
        NSFontDescriptor *serif = [[NSFont systemFontOfSize:100 weight:NSFontWeightSemibold].fontDescriptor fontDescriptorWithDesign:NSFontDescriptorSystemDesignSerif];
        NSMutableParagraphStyle *para = [[NSMutableParagraphStyle alloc] init];
        para.lineHeightMultiple = 0.92;
        para.lineBreakMode = NSLineBreakByWordWrapping;
        CGFloat maxHeight = SIDE * 0.46 - y + 40;
        NSAttributedString *text = nil;
        NSRect box = NSZeroRect;
        for (CGFloat size = 136; size >= 56; size -= 6) {
            NSFont *font = [NSFont fontWithDescriptor:serif size:size] ?: [NSFont systemFontOfSize:size weight:NSFontWeightSemibold];
            text = [[NSAttributedString alloc] initWithString:title attributes:@{
                NSFontAttributeName: font,
                NSForegroundColorAttributeName: color(s->ink, 1),
                NSParagraphStyleAttributeName: para,
                NSKernAttributeName: @(-size * 0.01),
            }];
            box = [text boundingRectWithSize:NSMakeSize(width, 10000) options:NSStringDrawingUsesLineFragmentOrigin];
            // Also make sure no single word is wider than the line.
            BOOL fits = box.size.height <= maxHeight;
            for (NSString *word in [title componentsSeparatedByCharactersInSet:NSCharacterSet.whitespaceCharacterSet]) {
                NSSize ws = [word sizeWithAttributes:@{NSFontAttributeName: font}];
                if (ws.width > width) { fits = NO; break; }
            }
            if (fits) break;
        }
        CGFloat height = MIN(ceil(box.size.height), maxHeight);
        [text drawWithRect:NSMakeRect(margin, y, width, height) options:NSStringDrawingUsesLineFragmentOrigin | NSStringDrawingTruncatesLastVisibleLine];

        [NSGraphicsContext restoreGraphicsState];
        BOOL ok = write_png(c, out_path);
        CGContextRelease(c);
        return ok ? 1 : 0;
    }
}
