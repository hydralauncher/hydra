#include "common.h"
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan.h>
#include <algorithm>
#include <cmath>
#include <vector>
#include "../shaders/vulkan.h"
// What Red Dead Redemption 2's Vulkan renderer and vkd3d-proton lean on in the Vulkan
// driver, checked by values: 1000 views in a table of 199,001 descriptors, made after the
// commands that read them; inline uniform blocks with a buffer's address; 8192 timestamps;
// pipeline statistics; a sparse image; 200 submits in the order of a timeline semaphore;
// 1200 pipelines from 4 threads; and linear images that Vulkan does not promise but that
// game creates. All on one queue, which is all that KosmicKrisp has. Then the rules of
// subgroups in every stage before the rasterizer, loads of neighbouring words at the end of a
// buffer, and which games get wide lines reported.
static PFN_vkGetInstanceProcAddr gip;
static VkInstance inst;
static VkPhysicalDevice pd;
static VkDevice dev;
static VkQueue q;
static VkCommandPool cpool;
static VkPhysicalDeviceMemoryProperties mp;
#define FUNCS(X)                                                                                                       \
    X(vkCreateInstance)                                                                                                \
    X(vkEnumeratePhysicalDevices)                                                                                      \
    X(vkCreateDevice) X(vkGetDeviceQueue) X(vkGetPhysicalDeviceMemoryProperties) X(vkCreateBuffer)                     \
        X(vkGetBufferMemoryRequirements) X(vkAllocateMemory) X(vkBindBufferMemory) X(vkMapMemory) X(vkCreateImage)     \
            X(vkGetImageMemoryRequirements) X(vkBindImageMemory) X(vkCreateImageView) X(vkCreateShaderModule)          \
                X(vkCreateDescriptorSetLayout) X(vkCreatePipelineLayout) X(vkCreateComputePipelines)                   \
                    X(vkCreateDescriptorPool) X(vkAllocateDescriptorSets) X(vkUpdateDescriptorSets)                    \
                        X(vkCreateCommandPool) X(vkAllocateCommandBuffers) X(vkBeginCommandBuffer)                     \
                            X(vkEndCommandBuffer) X(vkCmdBindPipeline) X(vkCmdBindDescriptorSets)                      \
                                X(vkCmdPushConstants) X(vkCmdDispatch) X(vkCmdPipelineBarrier)                         \
                                    X(vkCmdCopyBufferToImage) X(vkCmdCopyImageToBuffer) X(vkCmdClearColorImage)        \
                                        X(vkQueueSubmit) X(vkQueueWaitIdle) X(vkQueueBindSparse)                       \
                                            X(vkGetImageSparseMemoryRequirements) X(vkCreateSemaphore)                 \
                                                X(vkWaitSemaphores) X(vkCreateQueryPool) X(vkCmdResetQueryPool)        \
                                                    X(vkCmdWriteTimestamp) X(vkCmdBeginQuery) X(vkCmdEndQuery)         \
                                                        X(vkGetQueryPoolResults) X(vkCmdPushDescriptorSetKHR)          \
                                                            X(vkGetBufferDeviceAddress)                                \
    X(vkCreateRenderPass) X(vkCreateFramebuffer) X(vkCreateGraphicsPipelines) X(vkCmdBeginRenderPass)                  \
    X(vkCmdEndRenderPass) X(vkCmdDraw) X(vkGetPhysicalDeviceProperties2) X(vkCmdFillBuffer) X(vkCmdCopyBuffer)
#define X(n) static PFN_##n n;
FUNCS(X)
#undef X
#define T(s, name) name = {VK_STRUCTURE_TYPE_##s}
#define OK(x)                                                                                                          \
    do                                                                                                                 \
    {                                                                                                                  \
        VkResult r_ = (x);                                                                                             \
        if (r_)                                                                                                        \
        {                                                                                                              \
            check(#x, false, "%d", r_);                                                                                \
            return;                                                                                                    \
        }                                                                                                              \
    } while (0)
struct buf
{
    VkBuffer b;
    VkDeviceMemory m;
    uint32_t *p;
};
static VkDeviceMemory memory(VkMemoryRequirements r)
{
    VkMemoryAllocateFlagsInfo T(MEMORY_ALLOCATE_FLAGS_INFO, f);
    f.flags = VK_MEMORY_ALLOCATE_DEVICE_ADDRESS_BIT;
    VkMemoryAllocateInfo T(MEMORY_ALLOCATE_INFO, a);
    a.pNext = &f;
    a.allocationSize = r.size;
    while (!(r.memoryTypeBits >> a.memoryTypeIndex & 1))
        ++a.memoryTypeIndex;
    VkDeviceMemory m = VK_NULL_HANDLE;
    vkAllocateMemory(dev, &a, nullptr, &m);
    return m;
}
static buf make(size_t n)
{
    buf b = {};
    VkBufferCreateInfo T(BUFFER_CREATE_INFO, c);
    c.size = n;
    c.usage = VK_BUFFER_USAGE_STORAGE_BUFFER_BIT | VK_BUFFER_USAGE_TRANSFER_SRC_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT |
              VK_BUFFER_USAGE_SHADER_DEVICE_ADDRESS_BIT;
    vkCreateBuffer(dev, &c, nullptr, &b.b);
    VkMemoryRequirements r;
    vkGetBufferMemoryRequirements(dev, b.b, &r);
    b.m = memory(r);
    vkBindBufferMemory(dev, b.b, b.m, 0);
    vkMapMemory(dev, b.m, 0, VK_WHOLE_SIZE, 0, (void **)&b.p);
    memset(b.p, 0, n);
    return b;
}
static VkCommandBuffer begin()
{
    VkCommandBufferAllocateInfo T(COMMAND_BUFFER_ALLOCATE_INFO, a);
    a.commandPool = cpool;
    a.commandBufferCount = 1;
    VkCommandBuffer c;
    vkAllocateCommandBuffers(dev, &a, &c);
    VkCommandBufferBeginInfo T(COMMAND_BUFFER_BEGIN_INFO, b);
    vkBeginCommandBuffer(c, &b);
    return c;
}
static void all(VkCommandBuffer c)
{
    VkMemoryBarrier T(MEMORY_BARRIER, b);
    b.srcAccessMask = VK_ACCESS_MEMORY_WRITE_BIT;
    b.dstAccessMask = VK_ACCESS_MEMORY_READ_BIT | VK_ACCESS_MEMORY_WRITE_BIT;
    vkCmdPipelineBarrier(c, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, 0, 1, &b, 0,
                         nullptr, 0, nullptr);
}
static bool run(VkCommandBuffer c)
{
    all(c);
    vkEndCommandBuffer(c);
    VkSubmitInfo T(SUBMIT_INFO, s);
    s.commandBufferCount = 1;
    s.pCommandBuffers = &c;
    VkResult r = vkQueueSubmit(q, 1, &s, VK_NULL_HANDLE);
    return !r && !vkQueueWaitIdle(q);
}
static void layout(VkCommandBuffer c, VkImage i)
{
    VkImageMemoryBarrier T(IMAGE_MEMORY_BARRIER, b);
    b.newLayout = VK_IMAGE_LAYOUT_GENERAL;
    b.dstAccessMask = VK_ACCESS_MEMORY_READ_BIT | VK_ACCESS_MEMORY_WRITE_BIT;
    b.srcQueueFamilyIndex = b.dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED;
    b.image = i;
    b.subresourceRange = {1, 0, VK_REMAINING_MIP_LEVELS, 0, VK_REMAINING_ARRAY_LAYERS};
    vkCmdPipelineBarrier(c, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, 0, 0, nullptr, 0,
                         nullptr, 1, &b);
}
static VkDescriptorSetLayout setl(VkDescriptorType t, uint32_t n, bool push, bool open)
{
    VkDescriptorSetLayoutBinding b = {0, t, n, VK_SHADER_STAGE_COMPUTE_BIT};
    VkDescriptorBindingFlags fl =
        VK_DESCRIPTOR_BINDING_PARTIALLY_BOUND_BIT | VK_DESCRIPTOR_BINDING_UPDATE_AFTER_BIND_BIT;
    VkDescriptorSetLayoutBindingFlagsCreateInfo T(DESCRIPTOR_SET_LAYOUT_BINDING_FLAGS_CREATE_INFO, f);
    f.bindingCount = 1;
    f.pBindingFlags = &fl;
    VkDescriptorSetLayoutCreateInfo T(DESCRIPTOR_SET_LAYOUT_CREATE_INFO, c);
    c.bindingCount = 1;
    c.pBindings = &b;
    if (open)
        c.pNext = &f, c.flags = VK_DESCRIPTOR_SET_LAYOUT_CREATE_UPDATE_AFTER_BIND_POOL_BIT;
    if (push)
        c.flags = VK_DESCRIPTOR_SET_LAYOUT_CREATE_PUSH_DESCRIPTOR_BIT_KHR;
    VkDescriptorSetLayout l = VK_NULL_HANDLE;
    vkCreateDescriptorSetLayout(dev, &c, nullptr, &l);
    return l;
}
static VkPipelineLayout pipel(VkDescriptorSetLayout a, VkDescriptorSetLayout b)
{
    VkDescriptorSetLayout s[2] = {a, b};
    VkPushConstantRange r = {VK_SHADER_STAGE_COMPUTE_BIT, 0, 8};
    VkPipelineLayoutCreateInfo T(PIPELINE_LAYOUT_CREATE_INFO, c);
    c.setLayoutCount = b ? 2 : 1;
    c.pSetLayouts = s;
    c.pushConstantRangeCount = 1;
    c.pPushConstantRanges = &r;
    VkPipelineLayout l = VK_NULL_HANDLE;
    vkCreatePipelineLayout(dev, &c, nullptr, &l);
    return l;
}
static VkShaderModule module(const uint32_t *code, size_t n)
{
    VkShaderModuleCreateInfo T(SHADER_MODULE_CREATE_INFO, c);
    c.codeSize = n;
    c.pCode = code;
    VkShaderModule m = VK_NULL_HANDLE;
    vkCreateShaderModule(dev, &c, nullptr, &m);
    return m;
}
static VkPipeline pipe(VkShaderModule m, VkPipelineLayout l, uint32_t k = 1, uint32_t loops = 1)
{
    uint32_t v[2] = {k, loops};
    VkSpecializationMapEntry e[2] = {{0, 0, 4}, {1, 4, 4}};
    VkSpecializationInfo s = {2, e, 8, v};
    VkComputePipelineCreateInfo T(COMPUTE_PIPELINE_CREATE_INFO, c);
    T(PIPELINE_SHADER_STAGE_CREATE_INFO, c.stage);
    c.stage.stage = VK_SHADER_STAGE_COMPUTE_BIT;
    c.stage.module = m;
    c.stage.pName = "main";
    c.stage.pSpecializationInfo = &s;
    c.layout = l;
    VkPipeline p = VK_NULL_HANDLE;
    vkCreateComputePipelines(dev, VK_NULL_HANDLE, 1, &c, nullptr, &p);
    return p;
}
#define MODULE(s) module(spirv_##s, sizeof(spirv_##s))
static VkDescriptorSet set(VkDescriptorSetLayout l, VkDescriptorType t, uint32_t n, bool open)
{
    VkDescriptorPoolSize z = {t, n};
    VkDescriptorPoolInlineUniformBlockCreateInfo T(DESCRIPTOR_POOL_INLINE_UNIFORM_BLOCK_CREATE_INFO, in);
    in.maxInlineUniformBlockBindings = 1;
    VkDescriptorPoolCreateInfo T(DESCRIPTOR_POOL_CREATE_INFO, c);
    c.pNext = &in;
    c.maxSets = 1;
    c.poolSizeCount = 1;
    c.pPoolSizes = &z;
    c.flags = open ? VK_DESCRIPTOR_POOL_CREATE_UPDATE_AFTER_BIND_BIT : 0;
    VkDescriptorPool p;
    if (vkCreateDescriptorPool(dev, &c, nullptr, &p))
        return VK_NULL_HANDLE;
    VkDescriptorSetAllocateInfo T(DESCRIPTOR_SET_ALLOCATE_INFO, a);
    a.descriptorPool = p;
    a.descriptorSetCount = 1;
    a.pSetLayouts = &l;
    VkDescriptorSet s = VK_NULL_HANDLE;
    vkAllocateDescriptorSets(dev, &a, &s);
    return s;
}
static void push(VkCommandBuffer c, VkPipelineLayout l, buf &b)
{
    VkDescriptorBufferInfo i = {b.b, 0, VK_WHOLE_SIZE};
    VkWriteDescriptorSet T(WRITE_DESCRIPTOR_SET, w);
    w.descriptorCount = 1;
    w.descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER;
    w.pBufferInfo = &i;
    vkCmdPushDescriptorSetKHR(c, VK_PIPELINE_BIND_POINT_COMPUTE, l, 0, 1, &w);
}
static VkResult image(VkImageType t, VkExtent3D e, uint32_t mips, uint32_t layers, VkImageTiling tiling,
                      VkImageCreateFlags fl, VkImage *i)
{
    VkImageCreateInfo T(IMAGE_CREATE_INFO, c);
    c.flags = fl;
    c.imageType = t;
    c.format = VK_FORMAT_R8G8B8A8_UNORM;
    c.extent = e;
    c.mipLevels = mips;
    c.arrayLayers = layers;
    c.samples = VK_SAMPLE_COUNT_1_BIT;
    c.tiling = tiling;
    c.usage = VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT;
    return vkCreateImage(dev, &c, nullptr, i);
}
static VkImageView view(VkImage i)
{
    VkImageViewCreateInfo T(IMAGE_VIEW_CREATE_INFO, c);
    c.image = i;
    c.viewType = VK_IMAGE_VIEW_TYPE_2D;
    c.format = VK_FORMAT_R8G8B8A8_UNORM;
    c.subresourceRange = {1, 0, 1, 0, 1};
    VkImageView v = VK_NULL_HANDLE;
    vkCreateImageView(dev, &c, nullptr, &v);
    return v;
}
static VkDescriptorSetLayout out;

static void indexing()
{
    const uint32_t images = 1000, stride = 199, count = images * stride + 1;
    auto l = setl(VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, count, false, true);
    auto s = set(l, VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, count, true);
    auto pl = pipel(out, l);
    auto p = pipe(MODULE(index), pl);
    if (!s || !p)
    {
        check("descriptor_indexing", false, "no set or pipeline");
        return;
    }
    auto o = make(images * 4 + 256);
    auto c = begin();
    std::vector<VkImage> im(images);
    vkCmdBindPipeline(c, VK_PIPELINE_BIND_POINT_COMPUTE, p);
    vkCmdBindDescriptorSets(c, VK_PIPELINE_BIND_POINT_COMPUTE, pl, 1, 1, &s, 0, nullptr);
    for (uint32_t i = 0; i < images; ++i)
    {
        OK(image(VK_IMAGE_TYPE_2D, {1, 1, 1}, 1, 1, VK_IMAGE_TILING_OPTIMAL, 0, &im[i]));
        VkMemoryRequirements r;
        vkGetImageMemoryRequirements(dev, im[i], &r);
        OK(vkBindImageMemory(dev, im[i], memory(r), 0));
        layout(c, im[i]);
        VkClearColorValue v = {{(i & 255) / 255.f, (i >> 8) / 255.f, 0, 1}};
        VkImageSubresourceRange g = {1, 0, 1, 0, 1};
        vkCmdClearColorImage(c, im[i], VK_IMAGE_LAYOUT_GENERAL, &v, 1, &g);
    }
    all(c);
    push(c, pl, o);
    uint32_t k[2] = {images, stride};
    vkCmdPushConstants(c, pl, VK_SHADER_STAGE_COMPUTE_BIT, 0, 8, k);
    vkCmdDispatch(c, images / 64 + 1, 1, 1);
    // Only now, with everything recorded.
    for (uint32_t i = 0; i < images; ++i)
    {
        VkDescriptorImageInfo d = {VK_NULL_HANDLE, view(im[i]), VK_IMAGE_LAYOUT_GENERAL};
        VkWriteDescriptorSet T(WRITE_DESCRIPTOR_SET, w);
        w.dstSet = s;
        w.dstArrayElement = i * stride;
        w.descriptorCount = 1;
        w.descriptorType = VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE;
        w.pImageInfo = &d;
        vkUpdateDescriptorSets(dev, 1, &w, 0, nullptr);
    }
    bool done = run(c);
    uint32_t bad = 0;
    for (uint32_t i = 0; i < images; ++i)
        bad += o.p[i] != i;
    check("descriptor_indexing", done && !bad, "%u of %u wrong", bad, images);
}

static void inline_block()
{
    auto l = setl(VK_DESCRIPTOR_TYPE_INLINE_UNIFORM_BLOCK, 248, false, false);
    auto s = set(l, VK_DESCRIPTOR_TYPE_INLINE_UNIFORM_BLOCK, 248, false);
    auto pl = pipel(out, l);
    auto p = pipe(MODULE(inline_block), pl);
    if (!s || !p)
    {
        check("inline_block_and_address", false, "no set or pipeline");
        return;
    }
    auto o = make(256), src = make(256);
    uint32_t data[62];
    for (uint32_t i = 0; i < 60; ++i)
        data[i] = i * 1000, src.p[i] = i + 5;
    VkBufferDeviceAddressInfo T(BUFFER_DEVICE_ADDRESS_INFO, a);
    a.buffer = src.b;
    VkDeviceAddress ad = vkGetBufferDeviceAddress(dev, &a);
    memcpy(data + 60, &ad, 8);
    VkWriteDescriptorSetInlineUniformBlock T(WRITE_DESCRIPTOR_SET_INLINE_UNIFORM_BLOCK, in);
    in.dataSize = 248;
    in.pData = data;
    VkWriteDescriptorSet T(WRITE_DESCRIPTOR_SET, w);
    w.pNext = &in;
    w.dstSet = s;
    w.descriptorCount = 248;
    w.descriptorType = VK_DESCRIPTOR_TYPE_INLINE_UNIFORM_BLOCK;
    vkUpdateDescriptorSets(dev, 1, &w, 0, nullptr);
    auto c = begin();
    vkCmdBindPipeline(c, VK_PIPELINE_BIND_POINT_COMPUTE, p);
    vkCmdBindDescriptorSets(c, VK_PIPELINE_BIND_POINT_COMPUTE, pl, 1, 1, &s, 0, nullptr);
    push(c, pl, o);
    vkCmdDispatch(c, 1, 1, 1);
    bool done = run(c);
    uint32_t bad = 0;
    for (uint32_t i = 0; i < 64; ++i)
        bad += o.p[i] != (i < 60 ? i * 1001 + 5 : 7);
    check("inline_block_and_address", done && !bad, "%u of 64 wrong", bad);
}

static void queries()
{
    VkQueryPoolCreateInfo T(QUERY_POOL_CREATE_INFO, c);
    c.queryType = VK_QUERY_TYPE_TIMESTAMP;
    c.queryCount = 8192;
    VkQueryPool t, s;
    OK(vkCreateQueryPool(dev, &c, nullptr, &t));
    c.queryType = VK_QUERY_TYPE_PIPELINE_STATISTICS;
    c.queryCount = 4;
    c.pipelineStatistics = VK_QUERY_PIPELINE_STATISTIC_COMPUTE_SHADER_INVOCATIONS_BIT;
    OK(vkCreateQueryPool(dev, &c, nullptr, &s));
    auto pl = pipel(out, VK_NULL_HANDLE);
    auto p = pipe(MODULE(add), pl, 1, 1000);
    auto o = make(64 * 4 * 100);
    auto b = begin();
    vkCmdResetQueryPool(b, t, 0, 8192);
    vkCmdResetQueryPool(b, s, 0, 4);
    vkCmdWriteTimestamp(b, VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, t, 0);
    vkCmdBeginQuery(b, s, 0, 0);
    vkCmdBindPipeline(b, VK_PIPELINE_BIND_POINT_COMPUTE, p);
    push(b, pl, o);
    vkCmdDispatch(b, 100, 1, 1);
    vkCmdEndQuery(b, s, 0);
    all(b);
    vkCmdWriteTimestamp(b, VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT, t, 8191);
    bool done = run(b);
    uint64_t a[2] = {}, n = 0;
    VkResult r0 = vkGetQueryPoolResults(dev, t, 0, 1, 8, a, 8, VK_QUERY_RESULT_64_BIT),
             r1 = vkGetQueryPoolResults(dev, t, 8191, 1, 8, a + 1, 8, VK_QUERY_RESULT_64_BIT),
             r2 = vkGetQueryPoolResults(dev, s, 0, 1, 8, &n, 8, VK_QUERY_RESULT_64_BIT);
    check("timestamps_8192", done && !r0 && !r1 && a[1] > a[0], "%d %d, %llu then %llu", r0, r1, a[0], a[1]);
    check("pipeline_statistics", !r2 && n == 6400, "%d, %llu invocations of 6400", r2, n);
}

static void sparse()
{
    VkImage i;
    OK(image(VK_IMAGE_TYPE_2D, {2048, 2048, 1}, 1, 1, VK_IMAGE_TILING_OPTIMAL,
             VK_IMAGE_CREATE_SPARSE_BINDING_BIT | VK_IMAGE_CREATE_SPARSE_RESIDENCY_BIT, &i));
    VkMemoryRequirements r;
    vkGetImageMemoryRequirements(dev, i, &r);
    uint32_t n = 1;
    VkSparseImageMemoryRequirements sr = {};
    vkGetImageSparseMemoryRequirements(dev, i, &n, &sr);
    auto g = sr.formatProperties.imageGranularity;
    if (!g.width)
    {
        check("sparse_image", false, "no granularity");
        return;
    }
    VkMemoryRequirements half = r;
    half.size = r.alignment * 32;
    auto m = memory(half);
    std::vector<VkSparseImageMemoryBind> b;
    for (uint32_t y = 0; y < 4; ++y)
        for (uint32_t x = 0; x < 16; x += 2)
        {
            VkSparseImageMemoryBind k = {};
            k.subresource = {1, 0, 0};
            k.offset = {(int)(x * 128 / g.width * g.width), (int)(y * 128 / g.height * g.height), 0};
            k.extent = {g.width, g.height, 1};
            k.memory = m;
            k.memoryOffset = b.size() * r.alignment;
            if (b.size() < 32)
                b.push_back(k);
        }
    VkSparseImageMemoryBindInfo bi = {i, (uint32_t)b.size(), b.data()};
    VkBindSparseInfo T(BIND_SPARSE_INFO, s);
    s.imageBindCount = 1;
    s.pImageBinds = &bi;
    OK(vkQueueBindSparse(q, 1, &s, VK_NULL_HANDLE));
    vkQueueWaitIdle(q);
    auto l = setl(VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, 1, false, false);
    auto ds = set(l, VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, 1, false);
    auto pl = pipel(out, l);
    auto p = pipe(MODULE(sparse), pl);
    VkDescriptorImageInfo d = {VK_NULL_HANDLE, view(i), VK_IMAGE_LAYOUT_GENERAL};
    VkWriteDescriptorSet T(WRITE_DESCRIPTOR_SET, w);
    w.dstSet = ds;
    w.descriptorCount = 1;
    w.descriptorType = VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE;
    w.pImageInfo = &d;
    vkUpdateDescriptorSets(dev, 1, &w, 0, nullptr);
    auto src = make(g.width * g.height * 4 * b.size()), o = make(256 * 4);
    auto c = begin();
    layout(c, i);
    std::vector<VkBufferImageCopy> cp;
    for (size_t k = 0; k < b.size(); ++k)
    {
        for (uint32_t t = 0; t < g.width * g.height; ++t)
            src.p[k * g.width * g.height + t] = 0xff000000 | (uint32_t)(k + 1);
        cp.push_back({k * g.width * g.height * 4, 0, 0, {1, 0, 0, 1}, b[k].offset, b[k].extent});
    }
    vkCmdCopyBufferToImage(c, src.b, i, VK_IMAGE_LAYOUT_GENERAL, cp.size(), cp.data());
    all(c);
    vkCmdBindPipeline(c, VK_PIPELINE_BIND_POINT_COMPUTE, p);
    vkCmdBindDescriptorSets(c, VK_PIPELINE_BIND_POINT_COMPUTE, pl, 1, 1, &ds, 0, nullptr);
    push(c, pl, o);
    uint32_t k[2] = {256, 128};
    vkCmdPushConstants(c, pl, VK_SHADER_STAGE_COMPUTE_BIT, 0, 8, k);
    vkCmdDispatch(c, 4, 1, 1);
    bool done = run(c);
    uint32_t bad = 0, bound = 0;
    for (uint32_t t = 0; t < 256; ++t)
    {
        int x = t % 16 * 128 + 3, y = t / 16 * 128 + 5;
        uint32_t want = 0;
        for (size_t e = 0; e < b.size(); ++e)
            if (x >= b[e].offset.x && x < b[e].offset.x + (int)g.width && y >= b[e].offset.y &&
                y < b[e].offset.y + (int)g.height)
                want = 0xff000000 | (uint32_t)(e + 1);
        bound += want != 0;
        bad += o.p[t] != want;
    }
    check("sparse_image", done && !bad && bound >= 32, "%u of 256 wrong, %u bound, tile %ux%u", bad, bound, g.width,
          g.height);
}

static void chain()
{
    VkSemaphoreTypeCreateInfo T(SEMAPHORE_TYPE_CREATE_INFO, t);
    t.semaphoreType = VK_SEMAPHORE_TYPE_TIMELINE;
    VkSemaphoreCreateInfo T(SEMAPHORE_CREATE_INFO, c);
    c.pNext = &t;
    VkSemaphore s;
    OK(vkCreateSemaphore(dev, &c, nullptr, &s));
    auto pl = pipel(out, VK_NULL_HANDLE);
    auto m = MODULE(add);
    VkPipeline p[2] = {pipe(m, pl, 1, 1), pipe(m, pl, 7, 1)};
    auto o = make(65536 * 4);
    uint32_t want = 0;
    const int n = 200;
    for (int i = 0; i < n; ++i)
    {
        want = want * 3 + (i & 1 ? 7 : 1);
        auto b = begin();
        vkCmdBindPipeline(b, VK_PIPELINE_BIND_POINT_COMPUTE, p[i & 1]);
        push(b, pl, o);
        vkCmdDispatch(b, 1024, 1, 1);
        all(b);
        vkEndCommandBuffer(b);
        uint64_t wait = i, sig = i + 1;
        VkTimelineSemaphoreSubmitInfo T(TIMELINE_SEMAPHORE_SUBMIT_INFO, ts);
        ts.waitSemaphoreValueCount = ts.signalSemaphoreValueCount = 1;
        ts.pWaitSemaphoreValues = &wait;
        ts.pSignalSemaphoreValues = &sig;
        VkPipelineStageFlags st = VK_PIPELINE_STAGE_ALL_COMMANDS_BIT;
        VkSubmitInfo T(SUBMIT_INFO, si);
        si.pNext = &ts;
        si.waitSemaphoreCount = si.signalSemaphoreCount = si.commandBufferCount = 1;
        si.pWaitSemaphores = si.pSignalSemaphores = &s;
        si.pWaitDstStageMask = &st;
        si.pCommandBuffers = &b;
        OK(vkQueueSubmit(q, 1, &si, VK_NULL_HANDLE));
    }
    uint64_t last = n;
    VkSemaphoreWaitInfo T(SEMAPHORE_WAIT_INFO, w);
    w.semaphoreCount = 1;
    w.pSemaphores = &s;
    w.pValues = &last;
    VkResult r = vkWaitSemaphores(dev, &w, 10000000000ull);
    uint32_t bad = 0;
    for (int i = 0; i < 65536; ++i)
        bad += o.p[i] != want;
    check("timeline_chain", !r && !bad, "%d, %u of 65536 wrong", r, bad);
}

static VkPipelineLayout many_l;
static VkShaderModule many_m;
static VkPipeline many_p[1200];
static LONG next_p;
static DWORD WINAPI worker(void *)
{
    LONG i;
    while ((i = InterlockedIncrement(&next_p) - 1) < 1200)
        many_p[i] = pipe(many_m, many_l, i + 1, 1 + i % 13);
    return 0;
}
static void many()
{
    many_l = pipel(out, VK_NULL_HANDLE);
    many_m = MODULE(add);
    double t = now_us();
    HANDLE h[4];
    for (auto &x : h)
        x = CreateThread(nullptr, 0, worker, nullptr, 0, nullptr);
    WaitForMultipleObjects(4, h, TRUE, INFINITE);
    info("1200_pipelines_ms", "%.0f", (now_us() - t) / 1e3);
    auto o = make(256);
    auto c = begin();
    uint32_t want = 0;
    bool made = true;
    for (int i = 0; i < 1200; ++i)
    {
        made &= many_p[i] != VK_NULL_HANDLE;
        if (!made)
            break;
        vkCmdBindPipeline(c, VK_PIPELINE_BIND_POINT_COMPUTE, many_p[i]);
        push(c, many_l, o);
        vkCmdDispatch(c, 1, 1, 1);
        all(c);
        for (int j = 0; j < 1 + i % 13; ++j)
            want = want * 3 + i + 1;
    }
    bool done = made && run(c);
    uint32_t bad = 0;
    for (int i = 0; i < 64; ++i)
        bad += o.p[i] != want;
    check("many_pipelines", done && !bad, "made %d, %u of 64 wrong", made, bad);
}

static void linear(const char *name, VkImageType t, VkExtent3D e, uint32_t mips, uint32_t layers)
{
    VkImage i = VK_NULL_HANDLE;
    VkResult r = image(t, e, mips, layers, VK_IMAGE_TILING_LINEAR, 0, &i);
    if (r)
    {
        check(name, false, "vkCreateImage %d", r);
        return;
    }
    VkMemoryRequirements q_;
    vkGetImageMemoryRequirements(dev, i, &q_);
    auto m = memory(q_);
    r = vkBindImageMemory(dev, i, m, 0);
    if (r)
    {
        check(name, false, "bind %d", r);
        return;
    }
    auto a = make(1 << 20), b = make(1 << 20);
    std::vector<VkBufferImageCopy> cp;
    uint32_t at = 0;
    for (uint32_t k = 0; k < mips; ++k)
    {
        VkExtent3D x = {e.width >> k, e.height >> k, e.depth > 1 ? e.depth >> k : 1};
        cp.push_back({at * 4, 0, 0, {1, k, 0, layers}, {}, x});
        at += x.width * x.height * x.depth * layers;
    }
    for (uint32_t k = 0; k < at; ++k)
        a.p[k] = k * 2654435761u;
    auto c = begin();
    layout(c, i);
    vkCmdCopyBufferToImage(c, a.b, i, VK_IMAGE_LAYOUT_GENERAL, cp.size(), cp.data());
    all(c);
    vkCmdCopyImageToBuffer(c, i, VK_IMAGE_LAYOUT_GENERAL, b.b, cp.size(), cp.data());
    bool done = run(c);
    uint32_t bad = 0;
    for (uint32_t k = 0; k < at; ++k)
        bad += a.p[k] != b.p[k];
    check(name, done && !bad, "%u of %u texels wrong", bad, at);
}

// Draws a quad through the vertex shader alone, or through all stages, and counts pixels.
static void draw(bool every_stage)
{
    const char *name = every_stage ? "subgroups_all_stages" : "subgroups_vertex";
    const VkShaderStageFlags stages = VK_SHADER_STAGE_COMPUTE_BIT | VK_SHADER_STAGE_ALL_GRAPHICS;
    VkDescriptorSetLayoutBinding b = {0, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, stages};
    VkDescriptorSetLayoutCreateInfo T(DESCRIPTOR_SET_LAYOUT_CREATE_INFO, lc);
    lc.bindingCount = 1, lc.pBindings = &b;
    VkDescriptorSetLayout l;
    OK(vkCreateDescriptorSetLayout(dev, &lc, nullptr, &l));
    auto s = set(l, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, false);
    VkPipelineLayoutCreateInfo T(PIPELINE_LAYOUT_CREATE_INFO, pc);
    pc.setLayoutCount = 1, pc.pSetLayouts = &l;
    VkPipelineLayout pl;
    OK(vkCreatePipelineLayout(dev, &pc, nullptr, &pl));
    auto o = make(256), pixels = make(64 * 64 * 4);
    for (int i = 0; i < 6; ++i)
        o.p[i * 4 + 1] = ~0u;
    VkDescriptorBufferInfo bi = {o.b, 0, VK_WHOLE_SIZE};
    VkWriteDescriptorSet T(WRITE_DESCRIPTOR_SET, w);
    w.dstSet = s, w.descriptorCount = 1, w.descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, w.pBufferInfo = &bi;
    vkUpdateDescriptorSets(dev, 1, &w, 0, nullptr);

    VkImageCreateInfo T(IMAGE_CREATE_INFO, ic);
    ic.imageType = VK_IMAGE_TYPE_2D, ic.format = VK_FORMAT_R8G8B8A8_UNORM, ic.extent = {64, 64, 1};
    ic.mipLevels = ic.arrayLayers = 1, ic.samples = VK_SAMPLE_COUNT_1_BIT;
    ic.usage = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT;
    VkImage im;
    OK(vkCreateImage(dev, &ic, nullptr, &im));
    VkMemoryRequirements mr;
    vkGetImageMemoryRequirements(dev, im, &mr);
    OK(vkBindImageMemory(dev, im, memory(mr), 0));
    VkImageView v = view(im);
    VkAttachmentDescription ad = {};
    ad.format = ic.format, ad.samples = VK_SAMPLE_COUNT_1_BIT, ad.loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR;
    ad.finalLayout = VK_IMAGE_LAYOUT_GENERAL;
    VkAttachmentReference ar = {0, VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL};
    VkSubpassDescription sd = {};
    sd.colorAttachmentCount = 1, sd.pColorAttachments = &ar;
    VkRenderPassCreateInfo T(RENDER_PASS_CREATE_INFO, rc);
    rc.attachmentCount = 1, rc.pAttachments = &ad, rc.subpassCount = 1, rc.pSubpasses = &sd;
    VkRenderPass rp;
    OK(vkCreateRenderPass(dev, &rc, nullptr, &rp));
    VkFramebufferCreateInfo T(FRAMEBUFFER_CREATE_INFO, fc);
    fc.renderPass = rp, fc.attachmentCount = 1, fc.pAttachments = &v, fc.width = fc.height = 64, fc.layers = 1;
    VkFramebuffer fb;
    OK(vkCreateFramebuffer(dev, &fc, nullptr, &fb));

    VkPipelineShaderStageCreateInfo st[5] = {};
    const VkShaderStageFlagBits bit[5] = {VK_SHADER_STAGE_VERTEX_BIT, VK_SHADER_STAGE_FRAGMENT_BIT, VK_SHADER_STAGE_TESSELLATION_CONTROL_BIT,
                                          VK_SHADER_STAGE_TESSELLATION_EVALUATION_BIT, VK_SHADER_STAGE_GEOMETRY_BIT};
    const VkShaderModule mod[5] = {MODULE(subgroups_vert), MODULE(subgroups_frag), MODULE(subgroups_tesc), MODULE(subgroups_tese), MODULE(subgroups_geom)};
    for (int i = 0; i < 5; ++i)
        T(PIPELINE_SHADER_STAGE_CREATE_INFO, st[i]), st[i].stage = bit[i], st[i].module = mod[i], st[i].pName = "main";
    VkPipelineVertexInputStateCreateInfo T(PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO, vi);
    VkPipelineInputAssemblyStateCreateInfo T(PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO, ia);
    ia.topology = every_stage ? VK_PRIMITIVE_TOPOLOGY_PATCH_LIST : VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP;
    VkPipelineTessellationStateCreateInfo T(PIPELINE_TESSELLATION_STATE_CREATE_INFO, ts);
    ts.patchControlPoints = 4;
    VkViewport vp = {0, 0, 64, 64, 0, 1};
    VkRect2D sc = {{0, 0}, {64, 64}};
    VkPipelineViewportStateCreateInfo T(PIPELINE_VIEWPORT_STATE_CREATE_INFO, vs);
    vs.viewportCount = vs.scissorCount = 1, vs.pViewports = &vp, vs.pScissors = &sc;
    VkPipelineRasterizationStateCreateInfo T(PIPELINE_RASTERIZATION_STATE_CREATE_INFO, rs);
    rs.lineWidth = 1;
    VkPipelineMultisampleStateCreateInfo T(PIPELINE_MULTISAMPLE_STATE_CREATE_INFO, ms);
    ms.rasterizationSamples = VK_SAMPLE_COUNT_1_BIT;
    VkPipelineColorBlendAttachmentState ba = {};
    ba.colorWriteMask = 15;
    VkPipelineColorBlendStateCreateInfo T(PIPELINE_COLOR_BLEND_STATE_CREATE_INFO, cb);
    cb.attachmentCount = 1, cb.pAttachments = &ba;
    VkGraphicsPipelineCreateInfo T(GRAPHICS_PIPELINE_CREATE_INFO, gc);
    gc.stageCount = every_stage ? 5 : 2, gc.pStages = st, gc.pVertexInputState = &vi, gc.pInputAssemblyState = &ia;
    gc.pTessellationState = &ts, gc.pViewportState = &vs, gc.pRasterizationState = &rs, gc.pMultisampleState = &ms;
    gc.pColorBlendState = &cb, gc.layout = pl, gc.renderPass = rp;
    VkPipeline p;
    OK(vkCreateGraphicsPipelines(dev, VK_NULL_HANDLE, 1, &gc, nullptr, &p));
    VkComputePipelineCreateInfo T(COMPUTE_PIPELINE_CREATE_INFO, cc);
    T(PIPELINE_SHADER_STAGE_CREATE_INFO, cc.stage);
    cc.stage.stage = VK_SHADER_STAGE_COMPUTE_BIT, cc.stage.module = MODULE(subgroups_comp), cc.stage.pName = "main", cc.layout = pl;
    VkPipeline cp;
    OK(vkCreateComputePipelines(dev, VK_NULL_HANDLE, 1, &cc, nullptr, &cp));

    auto c = begin();
    vkCmdBindPipeline(c, VK_PIPELINE_BIND_POINT_COMPUTE, cp);
    vkCmdBindDescriptorSets(c, VK_PIPELINE_BIND_POINT_COMPUTE, pl, 0, 1, &s, 0, nullptr);
    vkCmdDispatch(c, 4, 1, 1);
    VkClearValue clear = {};
    VkRenderPassBeginInfo T(RENDER_PASS_BEGIN_INFO, rb);
    rb.renderPass = rp, rb.framebuffer = fb, rb.renderArea = sc, rb.clearValueCount = 1, rb.pClearValues = &clear;
    vkCmdBeginRenderPass(c, &rb, VK_SUBPASS_CONTENTS_INLINE);
    vkCmdBindPipeline(c, VK_PIPELINE_BIND_POINT_GRAPHICS, p);
    vkCmdBindDescriptorSets(c, VK_PIPELINE_BIND_POINT_GRAPHICS, pl, 0, 1, &s, 0, nullptr);
    vkCmdDraw(c, 4, 1, 0, 0);
    vkCmdEndRenderPass(c);
    all(c);
    VkBufferImageCopy cr = {0, 0, 0, {1, 0, 0, 1}, {0, 0, 0}, {64, 64, 1}};
    vkCmdCopyImageToBuffer(c, im, VK_IMAGE_LAYOUT_GENERAL, pixels.b, 1, &cr);
    if (!check(name, run(c), "the queue failed"))
        return;
    static const char *const stage[] = {"compute", "vertex", "control", "evaluation", "geometry"};
    for (int i = 0; i < (every_stage ? 5 : 2); ++i)
    {
        char which[64];
        snprintf(which, sizeof which, "%s_%s", name, stage[i]);
        const uint32_t *r = o.p + i * 4, want = (1u << 23) - 1;
        info(which, "%u invocations, up to %u in a subgroup", r[0], r[2]);
        // Every invocation is in exactly one subgroup, so the elected ones account for all.
        check(which, r[0] && r[1] == want && r[3] == r[0], "%u invocations, rules %#x of %#x, %u accounted for", r[0], r[1], want, r[3]);
    }
    uint32_t bad = 0;
    for (int i = 0; i < 64 * 64; ++i)
        bad += pixels.p[i] != 0xff996633;
    char which[64];
    snprintf(which, sizeof which, "%s_picture", name);
    check(which, !bad, "%u pixels are wrong, the first is %#x", bad, pixels.p[0]);
}

// Groups that wait for each other at a queue in device memory, as Unreal 5 culls: with too many of
// them at a time the one that has work never runs, and the GPU hangs.
static void group_queue()
{
    auto l = pipel(out, VK_NULL_HANDLE);
    auto p = pipe(MODULE(queue), l, 0, 0);
    if (!check("group_queue_pipeline", p != VK_NULL_HANDLE))
        return;
    const uint32_t words = 4 + 8192;
    auto o = make(words * 4);
    double longest = 0;
    uint32_t bad = 0;
    for (int round = 0; round < 10; ++round)
    {
        memset(o.p, 0, words * 4);
        o.p[1] = o.p[2] = o.p[4] = 1; // the first node
        auto c = begin();
        vkCmdBindPipeline(c, VK_PIPELINE_BIND_POINT_COMPUTE, p);
        push(c, l, o);
        vkCmdDispatch(c, 1440, 1, 1);
        double t = now_us();
        if (!run(c))
        {
            check("group_queue", false, "the queue failed in round %d", round);
            return;
        }
        const double took = now_us() - t;
        longest = took > longest ? took : longest;
        bad += o.p[3] != 5461; // 4^0 + ... + 4^6
    }
    info("group_queue_ms", "%.1f", longest / 1e3);
    check("group_queue", !bad, "%u of 10 rounds left nodes out", bad);
}

// Loads of neighbouring words that a driver may join: at and past the end of a buffer each word
// still has to come out as it would alone, and a load must not move across a store.
static void joined_loads()
{
    VkDescriptorSetLayoutBinding b[4] = {};
    for (uint32_t i = 0; i < 4; ++i)
        b[i] = {i, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, VK_SHADER_STAGE_COMPUTE_BIT, nullptr};
    VkDescriptorSetLayoutCreateInfo T(DESCRIPTOR_SET_LAYOUT_CREATE_INFO, lc);
    lc.flags = VK_DESCRIPTOR_SET_LAYOUT_CREATE_PUSH_DESCRIPTOR_BIT_KHR;
    lc.bindingCount = 4, lc.pBindings = b;
    VkDescriptorSetLayout dl;
    OK(vkCreateDescriptorSetLayout(dev, &lc, nullptr, &dl));
    auto l = pipel(dl, VK_NULL_HANDLE);
    auto p = pipe(MODULE(loads), l);
    if (!check("joined_loads_pipeline", p != VK_NULL_HANDLE))
        return;
    const uint32_t threads = 512, words = 24, data = 8192, many = 1 << 18;
    auto o = make(many * 4), d = make(data * 4), w = make(threads * 16);
    const auto value = [](uint32_t i) { return i * 2654435761u + 1; };
    for (uint32_t i = 0; i < data; ++i)
        d.p[i] = value(i);
    const auto dispatch = [&](uint32_t size, uint32_t rounds, uint32_t groups) {
        auto c = begin();
        vkCmdBindPipeline(c, VK_PIPELINE_BIND_POINT_COMPUTE, p);
        VkDescriptorBufferInfo i[4] = {{o.b, 0, VK_WHOLE_SIZE}, {d.b, 0, size}, {d.b, 0, size}, {w.b, 0, VK_WHOLE_SIZE}};
        VkWriteDescriptorSet s[4];
        for (uint32_t n = 0; n < 4; ++n)
            T(WRITE_DESCRIPTOR_SET, s[n]), s[n].dstBinding = n, s[n].descriptorCount = 1,
                s[n].descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, s[n].pBufferInfo = &i[n];
        vkCmdPushDescriptorSetKHR(c, VK_PIPELINE_BIND_POINT_COMPUTE, l, 0, 4, s);
        const uint32_t k[2] = {rounds, 0};
        vkCmdPushConstants(c, l, VK_SHADER_STAGE_COMPUTE_BIT, 0, 8, k);
        vkCmdDispatch(c, groups, 1, 1);
        return run(c);
    };
    uint32_t apart = 0, wrong = 0, order = 0;
    for (uint32_t end = 100; end < 108; ++end)
    {
        memset(o.p, 0xee, threads * words * 4);
        for (uint32_t i = 0; i < threads * 4; ++i)
            w.p[i] = i * 100;
        if (!check("joined_loads_run", dispatch(end * 4, 0, threads / 64), "with %u words", end))
            return;
        for (uint32_t i = 0; i < threads; ++i)
        {
            const uint32_t *r = o.p + i * words;
            for (uint32_t n = 0; n < 6; ++n)
                apart += r[n] != r[6 + n];
            for (uint32_t n = 0; n < 4; ++n)
                apart += r[12 + n] != r[16 + n], wrong += r[12 + n] != (i * 4 + n < end ? value(i * 4 + n) : 0);
            for (uint32_t n = 0; i && i < 256 && n < 6; ++n)
            {
                const uint32_t at = i - 1 + n + (n == 5);
                wrong += r[n] != (at < end ? value(at) : 0);
            }
            const uint32_t z = i * 400;
            order += r[20] != z || r[21] != z + 1 || r[22] != z + 2 || r[23] != z + 300;
        }
    }
    check("joined_loads_values", !wrong, "%u wrong", wrong);
    check("joined_loads_like_single_ones", !apart, "%u differ", apart);
    check("joined_loads_order", !order, "%u read an old value", order);

    double best = 1e9;
    for (int i = 0; i < 5; ++i)
    {
        const double t = now_us();
        if (!check("joined_loads_time", dispatch(data * 4, 256, many / 64)))
            return;
        best = std::min(best, now_us() - t);
    }
    // The same sum as on the CPU, for some of them
    uint32_t bad = 0;
    for (uint32_t i = 0; i < many; i += 1021)
    {
        uint32_t sum = 0, at = i * 97;
        for (int r = 0; r < 256; ++r, at = at * 5 + 4)
        {
            const uint32_t *v = d.p + (at & 8188);
            sum += v[0] ^ (v[1] + v[2]) ^ v[3];
        }
        bad += o.p[i] != sum;
    }
    check("joined_loads_sum", !bad, "%u wrong", bad);
    info("joined_loads_ms", "%.2f", best / 1e3);
}

// What a shader with an output and an input buffer gives, for numbers from a buffer
struct calculation
{
    static const uint32_t many = 1 << 16;
    VkPipelineLayout l;
    VkPipeline p;
    buf o, d;
    bool run(uint32_t rounds, uint32_t what)
    {
        auto c = begin();
        vkCmdBindPipeline(c, VK_PIPELINE_BIND_POINT_COMPUTE, p);
        VkDescriptorBufferInfo i[2] = {{o.b, 0, VK_WHOLE_SIZE}, {d.b, 0, VK_WHOLE_SIZE}};
        VkWriteDescriptorSet s[2];
        for (uint32_t n = 0; n < 2; ++n)
            T(WRITE_DESCRIPTOR_SET, s[n]), s[n].dstBinding = n, s[n].descriptorCount = 1,
                s[n].descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, s[n].pBufferInfo = &i[n];
        vkCmdPushDescriptorSetKHR(c, VK_PIPELINE_BIND_POINT_COMPUTE, l, 0, 2, s);
        const uint32_t k[2] = {rounds, what};
        vkCmdPushConstants(c, l, VK_SHADER_STAGE_COMPUTE_BIT, 0, 8, k);
        vkCmdDispatch(c, many / 64, 1, 1);
        return ::run(c);
    }
};

static bool prepare(calculation &with, const char *name, VkShaderModule shader, uint32_t words)
{
    VkDescriptorSetLayoutBinding b[2] = {};
    for (uint32_t i = 0; i < 2; ++i)
        b[i] = {i, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, VK_SHADER_STAGE_COMPUTE_BIT, nullptr};
    VkDescriptorSetLayoutCreateInfo T(DESCRIPTOR_SET_LAYOUT_CREATE_INFO, lc);
    lc.flags = VK_DESCRIPTOR_SET_LAYOUT_CREATE_PUSH_DESCRIPTOR_BIT_KHR;
    lc.bindingCount = 2, lc.pBindings = b;
    VkDescriptorSetLayout dl;
    vkCreateDescriptorSetLayout(dev, &lc, nullptr, &dl);
    with.l = pipel(dl, VK_NULL_HANDLE), with.p = pipe(shader, with.l);
    if (!check(name, with.p != VK_NULL_HANDLE))
        return false;
    with.o = make(calculation::many * words * 4), with.d = make(calculation::many * 16);
    uint32_t seed = 1;
    const auto next = [&] { return seed = seed * 1664525 + 1013904223; };
    for (uint32_t i = 0; i < calculation::many; ++i)
    {
        const float x = float(next() >> 8) / 65536.0f - 100.0f, y = float(next() >> 8) / 1048576.0f - 8.1f;
        with.d.p[i * 4] = next() >> 8, with.d.p[i * 4 + 1] = next() >> 8;
        memcpy(with.d.p + i * 4 + 2, &x, 4), memcpy(with.d.p + i * 4 + 3, &y, 4);
    }
    return true;
}

// 64-bit floats, of which the driver says that it has none. Expected is what the CPU gives.
static void doubles()
{
    calculation with;
    const uint32_t words = 48;
    if (!prepare(with, "doubles_pipeline", MODULE(double), words) || !check("doubles_run", with.run(0, 0)))
        return;
    static const char *const names[] = {"product", "add", "subtract", "multiply", "divide", "sqrt", "min", "max", "floor", "ceil",
        "trunc", "abs", "negate", "sign", "from_int", "from_uint", "vector", "to_int64", "to_int", "compare"};
    const uint32_t kinds = sizeof names / sizeof *names;
    uint32_t bad[kinds] = {};
    double off = 0;
    for (uint32_t i = 0; i < with.many; ++i)
    {
        const uint32_t *in = with.d.p + i * 4, *r = with.o.p + i * words;
        float x, y;
        memcpy(&x, in + 2, 4), memcpy(&y, in + 3, 4);
        const double wide = double(x) * y, a = double(x) + double(in[0]) / 4294967296.0, b = y;
        const float narrow = float(wide);
        uint32_t bits;
        memcpy(&bits, &narrow, 4);
        bad[0] += r[0] != bits || r[1] != uint32_t(fabs(wide));
        const double vx = a * a + 1, vy = b * b + 2, vz = 0.25 + 3;
        const double want[] = {a + b, a - b, a * b, a / b, sqrt(fabs(a)), std::min(a, b), std::max(a, b), floor(a), ceil(a), trunc(a),
            fabs(a), -a, double((a > 0) - (a < 0)), double(int32_t(in[0])), double(in[1]), vx + vy * vz};
        for (uint32_t n = 0; n < 16; ++n)
        {
            double got;
            memcpy(&got, r + 2 + n * 2, 8);
            // Mesa divides and takes roots in steps that end a few units off; a sum may be fused.
            const double error = want[n] == got ? 0 : fabs(got / want[n] - 1) * 4503599627370496.0;
            const bool loose = n == 3 || n == 4 || n == 15;
            if (loose)
                off = std::max(off, error);
            bad[n + 1] += !(error <= (loose ? 8 : 0));
        }
        const int64_t whole = int64_t(a * 65536.0);
        bad[17] += r[34] != uint32_t(whole) || r[35] != uint32_t(whole >> 32);
        bad[18] += r[36] != uint32_t(int32_t(a));
        bad[19] += r[37] != (uint32_t(a < b) | uint32_t(a <= b) << 1 | uint32_t(a == b) << 2 | 8);
    }
    for (uint32_t n = 0; n < kinds; ++n)
    {
        char name[32];
        snprintf(name, sizeof name, "doubles_%s", names[n]);
        check(name, !bad[n], "%u of %u wrong", bad[n], with.many);
    }
    info("doubles_units_off", "%.1f", off);
}

// Arithmetic: 16-bit shifts, the bits of a NaN, powers and divisions, as Vulkan defines them
static void arithmetic()
{
    calculation with;
    if (!prepare(with, "arithmetic_pipeline", MODULE(math), 8) || !check("arithmetic_run", with.run(0, 0)))
        return;
    const uint32_t many = with.many;
    const buf &o = with.o, &d = with.d;
    const auto f = [](uint32_t v) { float r; memcpy(&r, &v, 4); return r; };
    uint32_t shifts = 0, nans = 0, powers = 0, quotients = 0, lows = 0;
    double off = 0;
    for (uint32_t i = 0; i < many; ++i)
    {
        const uint32_t *r = o.p + i * 8, s = d.p[i * 4] & 0xffff, by = d.p[i * 4 + 1] & 15;
        const float x = f(d.p[i * 4 + 2]), y = f(d.p[i * 4 + 3]);
        shifts += (r[0] & 0xffff) != ((s << by) & 0xffff) || r[1] != s >> by || r[2] != uint32_t(int32_t(int16_t(s)) >> by);
        nans += d.p[i * 4 + 1] & 1 ? r[6] != 0x7fc12345 : f(r[6]) != x * 2;
        lows += f(r[7]) != std::min(x, 0.0f) * 2;
        const double power = pow(fabs(double(x)), y), size = fabs(double(y) * log2(fabs(double(x)) + 1e-30));
        if (power > 1e-30 && power < 1e30)
            powers += fabs(f(r[3]) / power - 1) > 4e-7 * (4 + size);
        for (int n = 4; n < 6 && x && y; ++n)
        {
            const double e = fabs(f(r[n]) / (double(x) / y) - 1) * 8388608;
            off = std::max(off, e), quotients += e > 2.5;
        }
    }
    check("arithmetic_shifts", !shifts, "%u wrong", shifts);
    check("arithmetic_nan", !nans, "%u wrong", nans);
    check("arithmetic_min", !lows, "%u wrong", lows);
    check("arithmetic_pow", !powers, "%u too far off", powers);
    check("arithmetic_division", !quotients, "%u too far off, up to %.2f units", quotients, off);
    for (uint32_t what = 0; what < 2; ++what)
    {
        double best = 1e9;
        for (int i = 0; i < 5; ++i)
        {
            const double t = now_us();
            if (!check("arithmetic_time", with.run(2000, what)))
                return;
            best = std::min(best, now_us() - t);
        }
        info(what ? "arithmetic_division_ms" : "arithmetic_pow_ms", "%.2f", best / 1e3);
    }
}

// Clustered lighting: a render pass without attachments whose fragments elect who writes.
static void clusters(VkSampleCountFlagBits samples)
{
    char name[32];
    snprintf(name, sizeof name, "clusters_%u_samples", samples);
    const uint32_t cells = 128 * 128 * 33, rounds = 20, size = (cells * 2 + 1) * 4;
    VkDescriptorSetLayoutBinding b = {0, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, VK_SHADER_STAGE_FRAGMENT_BIT};
    VkDescriptorSetLayoutCreateInfo T(DESCRIPTOR_SET_LAYOUT_CREATE_INFO, lc);
    lc.bindingCount = 1, lc.pBindings = &b;
    VkDescriptorSetLayout l;
    OK(vkCreateDescriptorSetLayout(dev, &lc, nullptr, &l));
    auto s = set(l, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, false);
    VkPushConstantRange range = {VK_SHADER_STAGE_ALL_GRAPHICS, 0, 4};
    VkPipelineLayoutCreateInfo T(PIPELINE_LAYOUT_CREATE_INFO, pc);
    pc.setLayoutCount = 1, pc.pSetLayouts = &l, pc.pushConstantRangeCount = 1, pc.pPushConstantRanges = &range;
    VkPipelineLayout pl;
    OK(vkCreatePipelineLayout(dev, &pc, nullptr, &pl));
    auto o = make(size), copy = make(size);
    VkDescriptorBufferInfo bi = {o.b, 0, VK_WHOLE_SIZE};
    VkWriteDescriptorSet T(WRITE_DESCRIPTOR_SET, w);
    w.dstSet = s, w.descriptorCount = 1, w.descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, w.pBufferInfo = &bi;
    vkUpdateDescriptorSets(dev, 1, &w, 0, nullptr);
    VkSubpassDescription sd = {};
    VkRenderPassCreateInfo T(RENDER_PASS_CREATE_INFO, rc);
    rc.subpassCount = 1, rc.pSubpasses = &sd;
    VkRenderPass rp;
    OK(vkCreateRenderPass(dev, &rc, nullptr, &rp));
    VkFramebufferCreateInfo T(FRAMEBUFFER_CREATE_INFO, fc);
    fc.renderPass = rp, fc.width = fc.height = 512, fc.layers = 1;
    VkFramebuffer fb;
    OK(vkCreateFramebuffer(dev, &fc, nullptr, &fb));
    VkPipelineShaderStageCreateInfo st[2] = {};
    const VkShaderModule mod[2] = {MODULE(clusters_vert), MODULE(clusters_frag)};
    for (int i = 0; i < 2; ++i)
        T(PIPELINE_SHADER_STAGE_CREATE_INFO, st[i]), st[i].stage = i ? VK_SHADER_STAGE_FRAGMENT_BIT : VK_SHADER_STAGE_VERTEX_BIT, st[i].module = mod[i], st[i].pName = "main";
    VkPipelineVertexInputStateCreateInfo T(PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO, vi);
    VkPipelineInputAssemblyStateCreateInfo T(PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO, ia);
    ia.topology = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST;
    VkViewport vp = {0, 0, 512, 512, 0, 1};
    VkRect2D sc = {{0, 0}, {512, 512}};
    VkPipelineViewportStateCreateInfo T(PIPELINE_VIEWPORT_STATE_CREATE_INFO, vs);
    vs.viewportCount = vs.scissorCount = 1, vs.pViewports = &vp, vs.pScissors = &sc;
    VkPipelineRasterizationStateCreateInfo T(PIPELINE_RASTERIZATION_STATE_CREATE_INFO, rs);
    rs.lineWidth = 1;
    VkPipelineMultisampleStateCreateInfo T(PIPELINE_MULTISAMPLE_STATE_CREATE_INFO, ms);
    ms.rasterizationSamples = samples;
    VkPipelineColorBlendStateCreateInfo T(PIPELINE_COLOR_BLEND_STATE_CREATE_INFO, cb);
    VkGraphicsPipelineCreateInfo T(GRAPHICS_PIPELINE_CREATE_INFO, gc);
    gc.stageCount = 2, gc.pStages = st, gc.pVertexInputState = &vi, gc.pInputAssemblyState = &ia, gc.pViewportState = &vs;
    gc.pRasterizationState = &rs, gc.pMultisampleState = &ms, gc.pColorBlendState = &cb, gc.layout = pl, gc.renderPass = rp;
    VkPipeline p;
    OK(vkCreateGraphicsPipelines(dev, VK_NULL_HANDLE, 1, &gc, nullptr, &p));
    uint32_t lost = 0, extra = 0, touched = 0, bad_rounds = 0, endless = 0;
    for (uint32_t round = 0; round < rounds; ++round)
    {
        auto c = begin();
        vkCmdFillBuffer(c, o.b, 0, VK_WHOLE_SIZE, 0);
        all(c);
        VkRenderPassBeginInfo T(RENDER_PASS_BEGIN_INFO, rb);
        rb.renderPass = rp, rb.framebuffer = fb, rb.renderArea = sc;
        vkCmdBeginRenderPass(c, &rb, VK_SUBPASS_CONTENTS_INLINE);
        vkCmdBindPipeline(c, VK_PIPELINE_BIND_POINT_GRAPHICS, p);
        vkCmdBindDescriptorSets(c, VK_PIPELINE_BIND_POINT_GRAPHICS, pl, 0, 1, &s, 0, nullptr);
        for (uint32_t i = 0; i < 32; ++i)
        {
            const uint32_t draw = round * 32 + i;
            vkCmdPushConstants(c, pl, VK_SHADER_STAGE_ALL_GRAPHICS, 0, 4, &draw);
            vkCmdDraw(c, 3, 1, 0, 0);
        }
        vkCmdEndRenderPass(c);
        all(c);
        VkBufferCopy cr = {0, 0, size};
        vkCmdCopyBuffer(c, o.b, copy.b, 1, &cr);
        if (!run(c))
        {
            check(name, false, "the queue failed");
            return;
        }
        // The depths of an election may be those of the whole subgroup, so more of them are fine.
        const uint32_t before = lost + extra;
        for (uint32_t i = 0; i < cells; ++i)
        {
            const uint32_t got = copy.p[i], want = copy.p[cells + i];
            touched += want != 0;
            lost += (want & ~got) != 0;
            extra += i % 33 == 0 && (got & ~want);
        }
        bad_rounds += lost + extra != before;
        endless += copy.p[2 * cells];
    }
    check(name, touched && !lost && !extra && !endless, "of %u words %u lack bits and %u have too many, in %u of %u rounds; %u fragments found no end of the loop",
          touched, lost, extra, bad_rounds, rounds, endless);
}

// KosmicKrisp has no wide lines, but claims them for two games that ask.
static void claims()
{
    static const struct { const char *app; VkBool32 wide; } games[] = {
        {"DOOMEternal", VK_TRUE}, {"No Man's Sky", VK_TRUE}, {"DOOM", VK_FALSE}, {"Red Dead Redemption 2", VK_FALSE}, {nullptr, VK_FALSE}};
    for (auto &game : games)
    {
        VkApplicationInfo T(APPLICATION_INFO, ai);
        ai.pApplicationName = game.app;
        ai.apiVersion = VK_API_VERSION_1_1;
        VkInstanceCreateInfo T(INSTANCE_CREATE_INFO, ci);
        ci.pApplicationInfo = &ai;
        VkInstance i;
        OK(vkCreateInstance(&ci, nullptr, &i));
        auto devices = (PFN_vkEnumeratePhysicalDevices)gip(i, "vkEnumeratePhysicalDevices");
        auto features = (PFN_vkGetPhysicalDeviceFeatures)gip(i, "vkGetPhysicalDeviceFeatures");
        VkPhysicalDevice d = VK_NULL_HANDLE;
        uint32_t n = 1;
        devices(i, &n, &d);
        VkPhysicalDeviceFeatures f = {};
        features(d, &f);
        check("wide_lines", f.wideLines == game.wide, "%u for %s", f.wideLines, game.app ? game.app : "a program without a name");
        ((PFN_vkDestroyInstance)gip(i, "vkDestroyInstance"))(i, nullptr);
    }
}

int main(int argc, char **argv)
{
    start("features-vulkan", argc, argv);
    HMODULE m = LoadLibraryA("vulkan-1.dll");
    if (!check("loader", m != nullptr))
        return finish(3);
    gip = (PFN_vkGetInstanceProcAddr)(void *)GetProcAddress(m, "vkGetInstanceProcAddr");
    vkCreateInstance = (PFN_vkCreateInstance)gip(nullptr, "vkCreateInstance");
    VkApplicationInfo T(APPLICATION_INFO, ai);
    ai.apiVersion = VK_API_VERSION_1_2;
    VkInstanceCreateInfo T(INSTANCE_CREATE_INFO, ci);
    ci.pApplicationInfo = &ai;
    if (!check("instance", !vkCreateInstance(&ci, nullptr, &inst)))
        return finish(3);
#define X(n) n = (PFN_##n)gip(inst, #n);
    auto keep = vkCreateInstance;
    FUNCS(X) vkCreateInstance = keep;
    uint32_t n = 1;
    vkEnumeratePhysicalDevices(inst, &n, &pd);
    vkGetPhysicalDeviceMemoryProperties(pd, &mp);
    float pr = 1;
    VkDeviceQueueCreateInfo T(DEVICE_QUEUE_CREATE_INFO, qi);
    qi.queueCount = 1;
    qi.pQueuePriorities = &pr;
    VkPhysicalDeviceInlineUniformBlockFeatures T(PHYSICAL_DEVICE_INLINE_UNIFORM_BLOCK_FEATURES, fi);
    fi.inlineUniformBlock = 1;
    VkPhysicalDeviceVulkan12Features T(PHYSICAL_DEVICE_VULKAN_1_2_FEATURES, f12);
    f12.vulkanMemoryModel = 1;
    VkPhysicalDeviceRobustness2FeaturesEXT T(PHYSICAL_DEVICE_ROBUSTNESS_2_FEATURES_EXT, r2);
    r2.robustBufferAccess2 = 1; // as vkd3d-proton asks for
    fi.pNext = &r2;
    f12.pNext = &fi;
    f12.timelineSemaphore = f12.bufferDeviceAddress = f12.scalarBlockLayout = f12.descriptorIndexing =
        f12.runtimeDescriptorArray = f12.descriptorBindingPartiallyBound =
            f12.shaderSampledImageArrayNonUniformIndexing = f12.descriptorBindingSampledImageUpdateAfterBind = 1;
    VkPhysicalDeviceFeatures2 T(PHYSICAL_DEVICE_FEATURES_2, f);
    f.pNext = &f12;
    f.features.robustBufferAccess = f.features.shaderInt16 = 1;
    f.features.tessellationShader = f.features.geometryShader = f.features.vertexPipelineStoresAndAtomics =
        f.features.fragmentStoresAndAtomics = 1;
    f.features.sparseBinding = f.features.sparseResidencyImage2D = f.features.pipelineStatisticsQuery = 1;
    const char *ex[] = {"VK_KHR_push_descriptor", "VK_EXT_inline_uniform_block", "VK_EXT_robustness2"};
    VkDeviceCreateInfo T(DEVICE_CREATE_INFO, dc);
    dc.pNext = &f;
    dc.queueCreateInfoCount = 1;
    dc.pQueueCreateInfos = &qi;
    dc.enabledExtensionCount = 3;
    dc.ppEnabledExtensionNames = ex;
    VkResult r = vkCreateDevice(pd, &dc, nullptr, &dev);
    if (!check("device", !r, "%d", r))
        return finish(3);
    vkGetDeviceQueue(dev, 0, 0, &q);
    VkCommandPoolCreateInfo T(COMMAND_POOL_CREATE_INFO, cc);
    vkCreateCommandPool(dev, &cc, nullptr, &cpool);
    out = setl(VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, true, false);
    indexing();
    inline_block();
    queries();
    sparse();
    chain();
    many();
    VkPhysicalDeviceSubgroupProperties T(PHYSICAL_DEVICE_SUBGROUP_PROPERTIES, sp);
    VkPhysicalDeviceProperties2 T(PHYSICAL_DEVICE_PROPERTIES_2, p2);
    p2.pNext = &sp;
    vkGetPhysicalDeviceProperties2(pd, &p2);
    if (check("subgroup_stages", (sp.supportedStages & VK_SHADER_STAGE_ALL_GRAPHICS) == VK_SHADER_STAGE_ALL_GRAPHICS, "%#x", sp.supportedStages))
        draw(false), draw(true);
    clusters(VK_SAMPLE_COUNT_1_BIT);
    clusters(VK_SAMPLE_COUNT_2_BIT);
    clusters(VK_SAMPLE_COUNT_4_BIT);
    claims();
    linear("linear_2d", VK_IMAGE_TYPE_2D, {64, 64, 1}, 1, 1);
    linear("linear_mips", VK_IMAGE_TYPE_2D, {64, 64, 1}, 4, 1);
    linear("linear_array", VK_IMAGE_TYPE_2D, {64, 64, 1}, 1, 4);
    linear("linear_3d", VK_IMAGE_TYPE_3D, {16, 16, 16}, 1, 1);
    joined_loads();
    arithmetic();
    doubles();
    group_queue();
    return finish(0);
}
