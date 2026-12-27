/* Does KosmicKrisp compile a pair of shaders once for all color formats it is drawn to, and do all
 * the pipelines draw what they should?
 *
 *   pipelines <libvulkan_kosmickrisp.dylib> [compile]    compile leaves the GPU alone
 *
 * Games draw with the same two shaders to many formats: Resident Evil Requiem makes 15,000 pipelines
 * of 4,500 pairs, for an hour. Metal can compile a pair without the formats and add them in a few
 * milliseconds. Also draws from an indirect command buffer, for which the driver compiles a pipeline
 * only when a draw wants it: the first draws have to be right without one, and the later ones with it.
 * Last, pipelines that draw often, which the driver may compile once more as a whole and swap. With
 * MESA_KK_DEBUG=memory it says "compiled 1 pipelines whole" when it does.
 * Ends with 0 if all is well, and prints what is not. */
#include <dlfcn.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan.h>
#define alignas(n)
#include "../shaders/vulkan.h"

enum { SIDE = 64, FORMATS = 6, SLOTS = SIDE * SIDE / 2, DRAWN = 1500, OFTEN = 40 };

static PFN_vkGetInstanceProcAddr get;
static VkInstance instance;
static VkPhysicalDevice physical;
static VkDevice device;
static VkQueue queue;
static VkCommandPool pool;
static VkPipelineLayout layout;
static VkShaderModule vertex, fragment;
static VkBuffer buffer;
static VkDeviceMemory buffer_memory;
static unsigned char *bytes;
static int failures;

#define CALL(name) ((PFN_##name)get(instance, #name))
#define CHECK(x) do { VkResult r_ = (x); if (r_ != VK_SUCCESS) { fprintf(stderr, "%s: %d\n", #x, r_); exit(2); } } while (0)
#define FAIL(...) (failures++, printf(__VA_ARGS__), putchar('\n'))

enum { INDIRECT = 1 << 20, COUNT = INDIRECT + SLOTS * 16, SIZE = COUNT + 16 };

/* Every channel is 0 or 1, so one of these is written to each */
static const struct { VkFormat format; int size; const char *name; } formats[FORMATS] = {
  {VK_FORMAT_R8G8B8A8_UNORM, 4, "rgba8"}, {VK_FORMAT_B8G8R8A8_UNORM, 4, "bgra8"}, {VK_FORMAT_R8G8B8A8_SRGB, 4, "rgba8_srgb"},
  {VK_FORMAT_A2B10G10R10_UNORM_PACK32, 4, "rgb10a2"}, {VK_FORMAT_R16G16B16A16_SFLOAT, 8, "rgba16f"}, {VK_FORMAT_R32G32B32A32_SFLOAT, 16, "rgba32f"}};

static void expect(VkFormat format, const int c[4], unsigned char *out) {
  uint32_t word = 0;
  switch (format) {
  case VK_FORMAT_B8G8R8A8_UNORM: out[0] = c[2] * 255, out[1] = c[1] * 255, out[2] = c[0] * 255, out[3] = c[3] * 255; break;
  case VK_FORMAT_A2B10G10R10_UNORM_PACK32: word = (uint32_t)c[3] * 3 << 30 | c[2] * 1023 << 20 | c[1] * 1023 << 10 | c[0] * 1023; memcpy(out, &word, 4); break;
  case VK_FORMAT_R16G16B16A16_SFLOAT: for (int i = 0; i < 4; i++) { uint16_t half = c[i] ? 0x3c00 : 0; memcpy(out + 2 * i, &half, 2); } break;
  case VK_FORMAT_R32G32B32A32_SFLOAT: for (int i = 0; i < 4; i++) { float one = c[i]; memcpy(out + 4 * i, &one, 4); } break;
  default: for (int i = 0; i < 4; i++) out[i] = c[i] * 255;
  }
}

static double now_ms(void) { return clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1e6; }

static VkPipeline make(int format, float salt) {
  VkSpecializationMapEntry entry = {0, 0, 4};
  VkSpecializationInfo special = {1, &entry, 4, &salt};
  VkPipelineShaderStageCreateInfo stages[] = {
    {.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, .stage = VK_SHADER_STAGE_VERTEX_BIT, .module = vertex, .pName = "main"},
    {.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, .stage = VK_SHADER_STAGE_FRAGMENT_BIT, .module = fragment, .pName = "main", .pSpecializationInfo = &special}};
  VkPipelineVertexInputStateCreateInfo input = {.sType = VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO};
  VkPipelineInputAssemblyStateCreateInfo assembly = {.sType = VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO, .topology = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP};
  VkViewport viewport = {0, 0, SIDE, SIDE, 0, 1};
  VkRect2D scissor = {{0, 0}, {SIDE, SIDE}};
  VkPipelineViewportStateCreateInfo view = {.sType = VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO, .viewportCount = 1, .pViewports = &viewport, .scissorCount = 1, .pScissors = &scissor};
  VkPipelineRasterizationStateCreateInfo raster = {.sType = VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO, .lineWidth = 1};
  VkPipelineMultisampleStateCreateInfo samples = {.sType = VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO, .rasterizationSamples = VK_SAMPLE_COUNT_1_BIT};
  VkPipelineColorBlendAttachmentState attachment = {.colorWriteMask = 15};
  VkPipelineColorBlendStateCreateInfo blend = {.sType = VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO, .attachmentCount = 1, .pAttachments = &attachment};
  VkPipelineRenderingCreateInfo rendering = {.sType = VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO, .colorAttachmentCount = 1, .pColorAttachmentFormats = &formats[format].format};
  VkGraphicsPipelineCreateInfo info = {.sType = VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO, .pNext = &rendering, .stageCount = 2, .pStages = stages, .pVertexInputState = &input,
    .pInputAssemblyState = &assembly, .pViewportState = &view, .pRasterizationState = &raster, .pMultisampleState = &samples, .pColorBlendState = &blend, .layout = layout};
  VkPipeline pipeline;
  CHECK(CALL(vkCreateGraphicsPipelines)(device, VK_NULL_HANDLE, 1, &info, NULL, &pipeline));
  return pipeline;
}

struct job { int format; float salt; VkPipeline pipeline; };
static void *make_one(void *argument) {
  struct job *job = argument;
  job->pipeline = make(job->format, job->salt);
  return NULL;
}

/* Draws the whole target, or a cell for each of DRAWN out of SLOTS indirect draws, and checks every
 * pixel and, with a query, the number of invocations. */
static void draw(const char *what, VkPipeline pipeline, int format, int indirect, int counted) {
  VkImageCreateInfo image_info = {.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, .imageType = VK_IMAGE_TYPE_2D, .format = formats[format].format, .extent = {SIDE, SIDE, 1}, .mipLevels = 1, .arrayLayers = 1,
    .samples = VK_SAMPLE_COUNT_1_BIT, .usage = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT};
  VkImage image;
  CHECK(CALL(vkCreateImage)(device, &image_info, NULL, &image));
  VkMemoryRequirements needs;
  CALL(vkGetImageMemoryRequirements)(device, image, &needs);
  VkMemoryAllocateInfo memory_info = {.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .allocationSize = needs.size, .memoryTypeIndex = (uint32_t)__builtin_ctz(needs.memoryTypeBits)};
  VkDeviceMemory memory;
  CHECK(CALL(vkAllocateMemory)(device, &memory_info, NULL, &memory));
  CHECK(CALL(vkBindImageMemory)(device, image, memory, 0));
  VkImageSubresourceRange whole = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1};
  VkImageViewCreateInfo view_info = {.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, .image = image, .viewType = VK_IMAGE_VIEW_TYPE_2D, .format = image_info.format, .subresourceRange = whole};
  VkImageView view;
  CHECK(CALL(vkCreateImageView)(device, &view_info, NULL, &view));
  VkQueryPoolCreateInfo query_info = {.sType = VK_STRUCTURE_TYPE_QUERY_POOL_CREATE_INFO, .queryType = VK_QUERY_TYPE_PIPELINE_STATISTICS, .queryCount = 1, .pipelineStatistics = VK_QUERY_PIPELINE_STATISTIC_FRAGMENT_SHADER_INVOCATIONS_BIT};
  VkQueryPool query;
  CHECK(CALL(vkCreateQueryPool)(device, &query_info, NULL, &query));

  VkCommandBufferAllocateInfo allocate = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pool, .commandBufferCount = 1};
  VkCommandBuffer commands;
  CHECK(CALL(vkAllocateCommandBuffers)(device, &allocate, &commands));
  VkCommandBufferBeginInfo begin = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
  CHECK(CALL(vkBeginCommandBuffer)(commands, &begin));
  CALL(vkCmdResetQueryPool)(commands, query, 0, 1);
  VkImageMemoryBarrier first = {.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER, .dstAccessMask = VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT, .newLayout = VK_IMAGE_LAYOUT_GENERAL, .image = image, .subresourceRange = whole};
  CALL(vkCmdPipelineBarrier)(commands, VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT, 0, 0, NULL, 0, NULL, 1, &first);
  VkRenderingAttachmentInfo color = {.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, .imageView = view, .imageLayout = VK_IMAGE_LAYOUT_GENERAL, .loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR, .storeOp = VK_ATTACHMENT_STORE_OP_STORE};
  VkRenderingInfo pass = {.sType = VK_STRUCTURE_TYPE_RENDERING_INFO, .renderArea = {{0, 0}, {SIDE, SIDE}}, .layerCount = 1, .colorAttachmentCount = 1, .pColorAttachments = &color};
  if (counted) CALL(vkCmdBeginQuery)(commands, query, 0, 0);
  CALL(vkCmdBeginRendering)(commands, &pass);
  CALL(vkCmdBindPipeline)(commands, VK_PIPELINE_BIND_POINT_GRAPHICS, pipeline);
  float push[3] = {indirect ? SIDE : 1, indirect ? SIDE : 1, 0};
  CALL(vkCmdPushConstants)(commands, layout, VK_SHADER_STAGE_VERTEX_BIT | VK_SHADER_STAGE_FRAGMENT_BIT, 0, sizeof push, push);
  if (indirect) CALL(vkCmdDrawIndirectCount)(commands, buffer, INDIRECT, buffer, COUNT, SLOTS, 16);
  else CALL(vkCmdDraw)(commands, 4, 1, 0, 0);
  CALL(vkCmdEndRendering)(commands);
  if (counted) CALL(vkCmdEndQuery)(commands, query, 0);
  VkMemoryBarrier drawn = {.sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER, .srcAccessMask = VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT, .dstAccessMask = VK_ACCESS_TRANSFER_READ_BIT};
  CALL(vkCmdPipelineBarrier)(commands, VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT, 0, 1, &drawn, 0, NULL, 0, NULL);
  VkBufferImageCopy region = {.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1}, .imageExtent = {SIDE, SIDE, 1}};
  CALL(vkCmdCopyImageToBuffer)(commands, image, VK_IMAGE_LAYOUT_GENERAL, buffer, 1, &region);
  VkMemoryBarrier copied = {.sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER, .srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT, .dstAccessMask = VK_ACCESS_HOST_READ_BIT};
  CALL(vkCmdPipelineBarrier)(commands, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_HOST_BIT, 0, 1, &copied, 0, NULL, 0, NULL);
  CHECK(CALL(vkEndCommandBuffer)(commands));
  memset(bytes, 0x55, INDIRECT);
  VkSubmitInfo submit = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &commands};
  CHECK(CALL(vkQueueSubmit)(queue, 1, &submit, VK_NULL_HANDLE));
  CHECK(CALL(vkQueueWaitIdle)(queue));

  int wrong = 0, size = formats[format].size;
  for (int i = 0; i < SIDE * SIDE; i++) {
    int x = i % SIDE, y = i / SIDE, drawn_here = !indirect || i < DRAWN;
    int c[4] = {drawn_here && x & 1, drawn_here && y & 1, drawn_here && (x ^ y) >> 1 & 1, drawn_here};
    unsigned char want[16];
    expect(formats[format].format, c, want);
    wrong += memcmp(want, bytes + i * size, size) != 0;
  }
  if (wrong) FAIL("%s, %s: %d of %d pixels are wrong", what, formats[format].name, wrong, SIDE * SIDE);
  if (counted) {
    uint64_t count = 0, want = indirect ? DRAWN : SIDE * SIDE;
    CHECK(CALL(vkGetQueryPoolResults)(device, query, 0, 1, 8, &count, 8, VK_QUERY_RESULT_64_BIT | VK_QUERY_RESULT_WAIT_BIT));
    if (count != want) FAIL("%s, %s: %llu invocations counted of %llu", what, formats[format].name, count, want);
  }
  CALL(vkFreeCommandBuffers)(device, pool, 1, &commands);
  CALL(vkDestroyQueryPool)(device, query, NULL);
  CALL(vkDestroyImageView)(device, view, NULL);
  CALL(vkDestroyImage)(device, image, NULL);
  CALL(vkFreeMemory)(device, memory, NULL);
}

int main(int argc, char **argv) {
  void *driver = argc > 1 ? dlopen(argv[1], RTLD_NOW) : NULL;
  get = driver ? (PFN_vkGetInstanceProcAddr)dlsym(driver, "vk_icdGetInstanceProcAddr") : NULL;
  if (!get) return fprintf(stderr, "usage: pipelines <libvulkan_kosmickrisp.dylib>\n"), 64;
  VkApplicationInfo app = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_3};
  VkInstanceCreateInfo instance_info = {.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app};
  CHECK(CALL(vkCreateInstance)(&instance_info, NULL, &instance));
  uint32_t one = 1;
  CHECK(CALL(vkEnumeratePhysicalDevices)(instance, &one, &physical));
  float priority = 1;
  VkDeviceQueueCreateInfo queue_info = {.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueCount = 1, .pQueuePriorities = &priority};
  VkPhysicalDeviceVulkan13Features f13 = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES, .dynamicRendering = VK_TRUE};
  VkPhysicalDeviceVulkan12Features f12 = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_FEATURES, .pNext = &f13, .drawIndirectCount = VK_TRUE};
  VkPhysicalDeviceFeatures2 features = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, .pNext = &f12, .features = {.multiDrawIndirect = VK_TRUE, .drawIndirectFirstInstance = VK_TRUE, .pipelineStatisticsQuery = VK_TRUE}};
  VkDeviceCreateInfo device_info = {.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .pNext = &features, .queueCreateInfoCount = 1, .pQueueCreateInfos = &queue_info};
  CHECK(CALL(vkCreateDevice)(physical, &device_info, NULL, &device));
  CALL(vkGetDeviceQueue)(device, 0, 0, &queue);
  VkCommandPoolCreateInfo pool_info = {.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO};
  CHECK(CALL(vkCreateCommandPool)(device, &pool_info, NULL, &pool));
  VkPushConstantRange range = {VK_SHADER_STAGE_VERTEX_BIT | VK_SHADER_STAGE_FRAGMENT_BIT, 0, 12};
  VkPipelineLayoutCreateInfo layout_info = {.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, .pushConstantRangeCount = 1, .pPushConstantRanges = &range};
  CHECK(CALL(vkCreatePipelineLayout)(device, &layout_info, NULL, &layout));
  VkShaderModuleCreateInfo module = {.sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, .codeSize = sizeof spirv_formats_vert, .pCode = spirv_formats_vert};
  CHECK(CALL(vkCreateShaderModule)(device, &module, NULL, &vertex));
  module.codeSize = sizeof spirv_formats_frag, module.pCode = spirv_formats_frag;
  CHECK(CALL(vkCreateShaderModule)(device, &module, NULL, &fragment));

  VkBufferCreateInfo buffer_info = {.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = SIZE, .usage = VK_BUFFER_USAGE_TRANSFER_DST_BIT | VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT};
  CHECK(CALL(vkCreateBuffer)(device, &buffer_info, NULL, &buffer));
  VkMemoryRequirements needs;
  CALL(vkGetBufferMemoryRequirements)(device, buffer, &needs);
  VkPhysicalDeviceMemoryProperties types;
  CALL(vkGetPhysicalDeviceMemoryProperties)(physical, &types);
  uint32_t type = 0;
  VkMemoryPropertyFlags wanted = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
  while (type < types.memoryTypeCount && (types.memoryTypes[type].propertyFlags & wanted) != wanted) type++;
  VkMemoryAllocateInfo memory_info = {.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .allocationSize = needs.size, .memoryTypeIndex = type};
  CHECK(CALL(vkAllocateMemory)(device, &memory_info, NULL, &buffer_memory));
  CHECK(CALL(vkBindBufferMemory)(device, buffer, buffer_memory, 0));
  CHECK(CALL(vkMapMemory)(device, buffer_memory, 0, VK_WHOLE_SIZE, 0, (void **)&bytes));
  VkDrawIndirectCommand *draws = (void *)(bytes + INDIRECT);
  for (uint32_t i = 0; i < SLOTS; i++) draws[i] = (VkDrawIndirectCommand){4, 1, 0, i};
  *(uint32_t *)(bytes + COUNT) = DRAWN;

  /* Metal keeps what it compiled on the disk, so the shaders are new each time */
  float salt = 1 + (float)(clock_gettime_nsec_np(CLOCK_REALTIME) / 1000 % 1000000) / 1000000;
  VkPipeline pipelines[FORMATS];
  double start = now_ms();
  pipelines[0] = make(0, salt);
  double whole = now_ms() - start;
  for (int i = 1; i < FORMATS; i++) pipelines[i] = make(i, salt);
  double others = now_ms() - start - whole;
  if (others > whole / 2) FAIL("the first format took %.0f ms to compile and the %d others %.0f ms", whole, FORMATS - 1, others);

  pthread_t threads[FORMATS];
  struct job jobs[FORMATS];
  for (int i = 0; i < FORMATS; i++) jobs[i] = (struct job){i, salt + 1, VK_NULL_HANDLE}, pthread_create(&threads[i], NULL, make_one, &jobs[i]);
  for (int i = 0; i < FORMATS; i++) pthread_join(threads[i], NULL);
  double together = now_ms() - start - whole - others;
  fprintf(stderr, "first format %.0f ms, %d others %.0f ms; %d at the same time %.0f ms\n", whole, FORMATS - 1, others, FORMATS, together);
  if (argc > 2) {
    for (int i = 0; i < FORMATS; i++) CALL(vkDestroyPipeline)(device, pipelines[i], NULL), CALL(vkDestroyPipeline)(device, jobs[i].pipeline, NULL);
    CALL(vkDestroyDevice)(device, NULL);
    return failures != 0;
  }

  for (int i = 0; i < FORMATS; i++) {
    draw("one after the other", pipelines[i], i, 0, 0);
    draw("counted", pipelines[i], i, 0, 1);
    draw("at the same time", jobs[i].pipeline, i, 0, 0);
  }
  for (int i = 0; i < FORMATS; i++) draw("first indirect draws", pipelines[i], i, 1, 0);
  /* The driver compiles their pipelines now. Some are thrown away meanwhile. */
  draw("indirect draws of a pipeline that goes", jobs[0].pipeline, 0, 1, 0);
  for (int i = 0; i < FORMATS; i++) CALL(vkDestroyPipeline)(device, jobs[i].pipeline, NULL);
  usleep((useconds_t)(1000 * (whole * FORMATS + 500)));
  for (int i = 0; i < FORMATS; i++) {
    draw("later indirect draws", pipelines[i], i, 1, 0);
    draw("counted indirect draws", pipelines[i], i, 1, 1);
    draw("a draw after them", pipelines[i], i, 0, 0);
  }

  for (int n = 0; n < OFTEN; n++)
    for (int i = 0; i < FORMATS; i++) draw("many draws", pipelines[i], i, 0, 0);
  /* The whole ones compile now. One that goes meanwhile must not take the driver with it. */
  CALL(vkDestroyPipeline)(device, pipelines[FORMATS - 1], NULL);
  for (int i = 0; i < FORMATS - 1; i++) draw("a draw during the whole compile", pipelines[i], i, 0, 0);
  usleep((useconds_t)(1000 * (whole * FORMATS * 2 + 500)));
  for (int i = 0; i < FORMATS - 1; i++) {
    draw("a draw after the whole compile", pipelines[i], i, 0, 0);
    draw("counted after the whole compile", pipelines[i], i, 0, 1);
    draw("indirect draws after the whole compile", pipelines[i], i, 1, 0);
    CALL(vkDestroyPipeline)(device, pipelines[i], NULL);
  }
  CALL(vkDestroyDevice)(device, NULL);
  CALL(vkDestroyInstance)(instance, NULL);
  return failures != 0;
}
