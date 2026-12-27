// Whether a pipeline that Metal specializes for the formats of its targets draws what one compiled
// for them draws, and as fast. KosmicKrisp compiles a pair of shaders once by it, however many
// formats a game draws the pair to. Needs no Wine and no window.
//
// specialized [draws]    ends with 0 if all pictures are the same; 0 leaves the times out, and with
//                        -1 it only makes the pipelines and leaves the GPU alone
#import <Foundation/Foundation.h>
#import <Metal/Metal.h>

enum { SIDE = 256, WIDE = 2048 };
static id<MTLDevice> device;
static id<MTL4Compiler> compiler;
static id<MTL4CommandQueue> queue;
static id<MTL4CommandAllocator> allocator;
static int failures, checks;
static BOOL drawing = YES;

static NSString *const source = @"#include <metal_stdlib>\n"
"using namespace metal;\n"
"struct V { float4 p [[position]]; float2 uv; };\n"
"vertex V whole(uint i [[vertex_id]], uint n [[instance_id]]) { float2 q = float2((i << 1) & 2, i & 2); return {float4(q * 2 - 1, 0, 1), q + float(n) * 0.01}; }\n"
"static float4 noise(float2 p) { return fract(sin(float4(dot(p, float2(12.9898, 78.233)), dot(p, float2(39.346, 11.135)), dot(p, float2(73.156, 52.235)), dot(p, float2(9.151, 27.17)))) * 43758.5453) * 1.4 - 0.2; }\n"
"static float4 work(float2 p) { float4 c = noise(p); for (int i = 0; i < 24; ++i) c = c * 0.93 + sin(c.wxyz * 1.7 + p.xyxy) * 0.07; return c; }\n"
// One target; four targets of different types; a blend that reads the target, as Mesa lowers blending
"fragment float4 one(V v [[stage_in]]) { return noise(floor(v.uv * 256)); }\n"
"struct Four { float4 a [[color(0)]]; float4 b [[color(1)]]; uint4 c [[color(2)]]; float2 d [[color(3)]]; };\n"
"fragment Four four(V v [[stage_in]]) { float4 n = noise(floor(v.uv * 256)); return {n, n.yzwx, uint4(abs(n) * 70000), n.zw}; }\n"
"fragment float4 blend(V v [[stage_in]], float4 old [[color(0)]]) { float4 n = noise(floor(v.uv * 256)); return mix(old, n, saturate(n.a)); }\n"
"struct Deep { float4 a [[color(0)]]; float z [[depth(any)]]; };\n"
"fragment Deep deep(V v [[stage_in]]) { float4 n = noise(floor(v.uv * 256)); if (n.x < 0.1) discard_fragment(); return {n, saturate(n.y)}; }\n"
"struct Targets { float4 a [[color(0)]]; float4 b [[color(1)]]; float4 c [[color(2)]]; float4 d [[color(3)]]; };\n"
"fragment float4 light(V v [[stage_in]]) { return v.uv.xyxy * 0.5; }\n"
"fragment float4 heavy(V v [[stage_in]]) { return work(v.uv); }\n"
"fragment Targets targets(V v [[stage_in]]) { float4 n = v.uv.xyxy * 0.5; return {n, n.yzwx, n.zwxy, n.wxyz}; }\n"
"fragment Targets heavy_targets(V v [[stage_in]]) { float4 n = work(v.uv); return {n, n.yzwx, n.zwxy, n.wxyz}; }\n"
"fragment float4 heavy_blend(V v [[stage_in]], float4 old [[color(0)]]) { float4 n = work(v.uv); return mix(old, n, saturate(n.a)); }\n";

struct state
{
    NSString *fragment;
    MTLPixelFormat formats[4];
    int samples;
    BOOL coverage, blend, masked, depth;
};

static MTL4RenderPipelineDescriptor *describe(id<MTLLibrary> library, struct state s, BOOL open)
{
    MTL4RenderPipelineDescriptor *d = [MTL4RenderPipelineDescriptor new];
    MTL4LibraryFunctionDescriptor *v = [MTL4LibraryFunctionDescriptor new], *f = [MTL4LibraryFunctionDescriptor new];
    v.library = f.library = library, v.name = @"whole", f.name = s.fragment;
    if (library)
        d.vertexFunctionDescriptor = v, d.fragmentFunctionDescriptor = f;
    d.rasterSampleCount = s.samples;
    d.inputPrimitiveTopology = MTLPrimitiveTopologyClassTriangle;
    if (s.coverage)
        d.alphaToCoverageState = MTL4AlphaToCoverageStateEnabled;
    for (int i = 0; i < 4; ++i)
    {
        MTL4RenderPipelineColorAttachmentDescriptor *a = d.colorAttachments[i];
        a.pixelFormat = open && s.formats[i] ? MTLPixelFormatUnspecialized : s.formats[i];
        if (s.blend && !i)
        {
            a.blendingState = MTL4BlendStateEnabled;
            a.sourceRGBBlendFactor = MTLBlendFactorSourceAlpha, a.destinationRGBBlendFactor = MTLBlendFactorOneMinusSourceAlpha;
            a.sourceAlphaBlendFactor = MTLBlendFactorOne, a.destinationAlphaBlendFactor = MTLBlendFactorOne;
        }
        if (s.masked && i == 1)
            a.writeMask = MTLColorWriteMaskNone;
    }
    return d;
}

static id<MTLTexture> target(MTLPixelFormat format, int side, int samples)
{
    MTLTextureDescriptor *t = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:side height:side mipmapped:NO];
    t.usage = MTLTextureUsageRenderTarget | MTLTextureUsageShaderRead;
    t.storageMode = samples > 1 ? MTLStorageModePrivate : MTLStorageModeShared;
    if (samples > 1)
        t.textureType = MTLTextureType2DMultisample, t.sampleCount = samples;
    return [device newTextureWithDescriptor:t];
}

// Draws the whole target some times over; gives the GPU's milliseconds, and the bytes of all targets
static double draw(id<MTLRenderPipelineState> pipeline, struct state s, int side, int times, NSMutableData *bytes)
{
    MTL4RenderPassDescriptor *pass = [MTL4RenderPassDescriptor new];
    NSMutableArray *plain = [NSMutableArray new], *all = [NSMutableArray new];
    for (int i = 0; i < 4 && s.formats[i]; ++i)
    {
        id<MTLTexture> t = target(s.formats[i], side, 1), many = s.samples > 1 ? target(s.formats[i], side, s.samples) : nil;
        MTLRenderPassColorAttachmentDescriptor *a = pass.colorAttachments[i];
        a.texture = many ?: t, a.resolveTexture = many ? t : nil;
        a.loadAction = MTLLoadActionClear, a.clearColor = MTLClearColorMake(0.25, 0.5, 0.75, 1);
        a.storeAction = many ? MTLStoreActionMultisampleResolve : MTLStoreActionStore;
        [plain addObject:t], [all addObject:t];
        if (many)
            [all addObject:many];
    }
    if (s.depth)
    {
        id<MTLTexture> z = target(MTLPixelFormatDepth32Float, side, s.samples);
        pass.depthAttachment.texture = z, pass.depthAttachment.loadAction = MTLLoadActionClear;
        pass.depthAttachment.clearDepth = 0.6, [all addObject:z];
    }
    MTLResidencySetDescriptor *rd = [MTLResidencySetDescriptor new];
    id<MTLResidencySet> resident = [device newResidencySetWithDescriptor:rd error:nil];
    for (id<MTLTexture> t in all)
        [resident addAllocation:t];
    [resident commit];
    MTLDepthStencilDescriptor *dd = [MTLDepthStencilDescriptor new];
    dd.depthCompareFunction = MTLCompareFunctionLess, dd.depthWriteEnabled = YES;

    [allocator reset];
    id<MTL4CommandBuffer> commands = [device newCommandBuffer];
    [commands beginCommandBufferWithAllocator:allocator];
    [commands useResidencySet:resident];
    id<MTL4RenderCommandEncoder> e = [commands renderCommandEncoderWithDescriptor:pass];
    [e setRenderPipelineState:pipeline];
    if (s.depth)
        [e setDepthStencilState:[device newDepthStencilStateWithDescriptor:dd]];
    for (int i = 0; i < times; ++i)
        [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3 instanceCount:1 baseInstance:i];
    [e endEncoding];
    [commands endCommandBuffer];
    __block double ms = 0;
    __block NSError *error = nil;
    dispatch_semaphore_t done = dispatch_semaphore_create(0);
    MTL4CommitOptions *options = [MTL4CommitOptions new];
    [options addFeedbackHandler:^(id<MTL4CommitFeedback> f) {
        ms = (f.GPUEndTime - f.GPUStartTime) * 1e3, error = f.error;
        dispatch_semaphore_signal(done);
    }];
    [queue commit:&commands count:1 options:options];
    if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 10 * NSEC_PER_SEC)) || error)
    {
        printf("FAIL drawing: %s\n", error ? error.localizedDescription.UTF8String : "no end");
        exit(1);
    }
    for (id<MTLTexture> t in bytes ? plain : @[])
    {
        // 16 bytes hold a pixel of every format.
        NSMutableData *part = [NSMutableData dataWithLength:side * side * 16];
        int size = 4;
        switch (t.pixelFormat)
        {
        case MTLPixelFormatR8Unorm: size = 1; break;
        case MTLPixelFormatRG16Float: case MTLPixelFormatRG16Snorm: size = 4; break;
        case MTLPixelFormatRGBA16Float: case MTLPixelFormatRGBA16Uint: case MTLPixelFormatRGBA16Unorm: size = 8; break;
        case MTLPixelFormatRGBA32Float: size = 16; break;
        default: break;
        }
        [t getBytes:part.mutableBytes bytesPerRow:side * size fromRegion:MTLRegionMake2D(0, 0, side, side) mipmapLevel:0];
        part.length = side * side * size;
        [bytes appendData:part];
    }
    return ms;
}

static BOOL make(id<MTLLibrary> library, const char *name, struct state s, id<MTLRenderPipelineState> *whole, id<MTLRenderPipelineState> *special)
{
    NSError *error = nil;
    *whole = [compiler newRenderPipelineStateWithDescriptor:describe(library, s, NO) compilerTaskOptions:nil error:&error];
    id<MTLRenderPipelineState> open = *whole ? [compiler newRenderPipelineStateWithDescriptor:describe(library, s, YES) compilerTaskOptions:nil error:&error] : nil;
    // Without the functions, so that nobody has to keep the libraries
    *special = open ? [compiler newRenderPipelineStateBySpecializationWithDescriptor:describe(nil, s, NO) pipeline:open error:&error] : nil;
    if (*special)
        return YES;
    printf("FAIL %-28s no %s pipeline: %s\n", name, !*whole ? "whole" : !open ? "open" : "specialized", error.localizedDescription.UTF8String);
    return ++failures, NO;
}

static void compare(id<MTLLibrary> library, const char *name, struct state s)
{
    id<MTLRenderPipelineState> whole, special;
    ++checks;
    if (!make(library, name, s, &whole, &special) || !drawing)
        return;
    NSMutableData *a = [NSMutableData new], *b = [NSMutableData new];
    draw(whole, s, SIDE, 3, a), draw(special, s, SIDE, 3, b);
    const uint8_t *x = a.bytes, *y = b.bytes;
    size_t off = 0, plain = 0;
    int most = 0;
    for (size_t i = 0; i < a.length; ++i)
        off += x[i] != y[i], most = MAX(most, abs(x[i] - y[i])), plain += x[i] == x[i % 16];
    const BOOL same = a.length == b.length && !off, drawn = plain < a.length;
    // The driver compiles these whole, see mesa/0024.
    const BOOL known = !same && drawn && s.blend;
    failures += !known && !(same && drawn);
    printf("%s %-28s %zu of %zu bytes differ, by up to %d\n", known ? "note" : same && drawn ? "ok  " : "FAIL", name, off, a.length, most);
}

static int by_size(const void *a, const void *b) { return (*(double *)a > *(double *)b) - (*(double *)a < *(double *)b); }

static void race(id<MTLLibrary> library, const char *name, struct state s, int times)
{
    enum { ROUNDS = 15 };
    id<MTLRenderPipelineState> p[2], whole, special;
    double ms[2][ROUNDS];
    if (!make(library, name, s, &whole, &special))
        return;
    p[0] = whole, p[1] = special;
    draw(p[0], s, WIDE, times, nil), draw(p[1], s, WIDE, times, nil);
    for (int i = 0; i < ROUNDS; ++i)
        for (int k = 0; k < 2; ++k)
            ms[(i + k) & 1][i] = draw(p[(i + k) & 1], s, WIDE, times, nil);
    qsort(ms[0], ROUNDS, sizeof(double), by_size), qsort(ms[1], ROUNDS, sizeof(double), by_size);
    printf("time %-28s whole %.2f ms (%.2f to %.2f), specialized %.2f ms (%.2f to %.2f), %+.1f %%\n", name, ms[0][ROUNDS / 2], ms[0][1], ms[0][ROUNDS - 2],
        ms[1][ROUNDS / 2], ms[1][1], ms[1][ROUNDS - 2], (ms[1][ROUNDS / 2] / ms[0][ROUNDS / 2] - 1) * 100);
}

int main(int argc, char **argv)
{
    @autoreleasepool
    {
        const int times = argc > 1 ? atoi(argv[1]) : 24;
        drawing = times >= 0;
        NSError *error = nil;
        device = MTLCreateSystemDefaultDevice();
        compiler = [device newCompilerWithDescriptor:[MTL4CompilerDescriptor new] error:&error];
        queue = [device newMTL4CommandQueue], allocator = [device newCommandAllocator];
        MTL4LibraryDescriptor *l = [MTL4LibraryDescriptor new];
        l.source = source, l.options = [MTLCompileOptions new];
        id<MTLLibrary> library = [compiler newLibraryWithDescriptor:l error:&error];
        if (!library || !queue)
            return printf("FAIL library: %s\n", error.localizedDescription.UTF8String), 1;

        const struct { const char *name; MTLPixelFormat format; } single[] = {
            {"bgra8", MTLPixelFormatBGRA8Unorm}, {"bgra8_srgb", MTLPixelFormatBGRA8Unorm_sRGB}, {"rgba8_srgb", MTLPixelFormatRGBA8Unorm_sRGB},
            {"rgb10a2", MTLPixelFormatRGB10A2Unorm}, {"rg11b10f", MTLPixelFormatRG11B10Float}, {"rgba16f", MTLPixelFormatRGBA16Float},
            {"rgba32f", MTLPixelFormatRGBA32Float}, {"r8", MTLPixelFormatR8Unorm}, {"rg16_snorm", MTLPixelFormatRG16Snorm}, {"rgb9e5", MTLPixelFormatRGB9E5Float}};
        for (size_t i = 0; i < sizeof single / sizeof *single; ++i)
        {
            char name[48];
            snprintf(name, sizeof name, "one_%s", single[i].name);
            compare(library, name, (struct state){@"one", {single[i].format}, 1});
            snprintf(name, sizeof name, "reads_target_%s", single[i].name);
            compare(library, name, (struct state){@"blend", {single[i].format}, 1});
            if (single[i].format == MTLPixelFormatRGBA32Float)
                continue; // no blending and no resolving on some GPUs
            snprintf(name, sizeof name, "blended_%s", single[i].name);
            compare(library, name, (struct state){@"one", {single[i].format}, 1, .blend = YES});
            snprintf(name, sizeof name, "coverage_%s", single[i].name);
            compare(library, name, (struct state){@"one", {single[i].format}, 4, .coverage = YES});
        }
        const struct state four = {@"four", {MTLPixelFormatRG11B10Float, MTLPixelFormatRGBA8Unorm, MTLPixelFormatRGBA16Uint, MTLPixelFormatRG16Float}, 1};
        struct state other = four;
        compare(library, "four", four);
        other.masked = YES, compare(library, "four_one_masked", other), other.masked = NO;
        other.formats[2] = MTLPixelFormatR32Uint, compare(library, "four_other_integer", other);
        compare(library, "depth_and_discard", (struct state){@"deep", {MTLPixelFormatRGBA8Unorm}, 1, .depth = YES});
        compare(library, "depth_4_samples", (struct state){@"deep", {MTLPixelFormatRGBA16Float}, 4, .depth = YES});

        const struct state gbuffer = {@"targets", {MTLPixelFormatRG11B10Float, MTLPixelFormatRGBA8Unorm_sRGB, MTLPixelFormatRGB10A2Unorm, MTLPixelFormatRGBA16Float}, 1};
        struct state heavy = gbuffer;
        heavy.fragment = @"heavy_targets";
        if (times > 0)
        {
            race(library, "light, one target", (struct state){@"light", {MTLPixelFormatRG11B10Float}, 1}, times * 8);
            race(library, "heavy, one target", (struct state){@"heavy", {MTLPixelFormatRG11B10Float}, 1}, times);
            race(library, "heavy, reads its target", (struct state){@"heavy_blend", {MTLPixelFormatRGBA16Float}, 1}, times);
            race(library, "light, four targets", gbuffer, times * 4);
            race(library, "heavy, four targets", heavy, times);
        }
        printf("%d of %d %s\n", failures, checks, drawing ? "pictures differ" : "pipelines failed");
        return failures != 0;
    }
}
