/* Does MESA_KK_DEBUG=passes count what a frame does, and is its GPU time the GPU's?
 *
 *   passes <libvulkan_kosmickrisp.dylib>
 *
 * Draws frames whose passes, breaks, loads and stores are known to a layer that no window shows, and
 * compares the driver's log with them. Also draws with 16-bit indices whose buffer ends inside a word
 * and past its end, and checks the pixels. Ends with 0 if all is well, and prints what is not. */
#import <Foundation/Foundation.h>
#import <QuartzCore/CAMetalLayer.h>
#include <dlfcn.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#define VK_NO_PROTOTYPES
#define VK_USE_PLATFORM_METAL_EXT
#include <vulkan/vulkan.h>
#define alignas(n)
#include "../shaders/vulkan.h"

enum { SMALL = 64, LARGE = 1024, SECONDS = 12 };

static PFN_vkGetInstanceProcAddr get;
static VkInstance instance;
static VkPhysicalDevice physical;
static VkDevice device;
static VkQueue queue;
static VkCommandPool pool;
static VkPipelineLayout layout;
static VkShaderModule vertex, fragment;
static VkBuffer buffer;
static unsigned char *bytes;
static int failures;

#define CALL(name) ((PFN_##name)get(instance, #name))
#define CHECK(x) do { VkResult r_ = (x); if (r_ != VK_SUCCESS) { fprintf(stderr, "%s: %d\n", #x, r_); exit(2); } } while (0)
#define FAIL(...) (failures++, printf(__VA_ARGS__), putchar('\n'))

/* Offsets in the buffer */
enum { DRAW = 0, COUNT = 64, INDEXED = 128, INDICES = 256, PIXELS = 4096, NUMBERS = 1 << 19, GROUPS = 64, FAR = 400000 /* indices after the first */, SIZE = 1 << 20 };

struct target { VkImage image; VkImageView view; int side; };

static struct target make_target(int side) {
  struct target t = {.side = side};
  VkImageCreateInfo info = {.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, .imageType = VK_IMAGE_TYPE_2D, .format = VK_FORMAT_R8G8B8A8_UNORM, .extent = {side, side, 1}, .mipLevels = 1, .arrayLayers = 1,
    .samples = VK_SAMPLE_COUNT_1_BIT, .usage = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT};
  CHECK(CALL(vkCreateImage)(device, &info, NULL, &t.image));
  VkMemoryRequirements needs;
  CALL(vkGetImageMemoryRequirements)(device, t.image, &needs);
  VkMemoryAllocateInfo memory_info = {.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .allocationSize = needs.size, .memoryTypeIndex = (uint32_t)__builtin_ctz(needs.memoryTypeBits)};
  VkDeviceMemory memory;
  CHECK(CALL(vkAllocateMemory)(device, &memory_info, NULL, &memory));
  CHECK(CALL(vkBindImageMemory)(device, t.image, memory, 0));
  VkImageViewCreateInfo view = {.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, .image = t.image, .viewType = VK_IMAGE_VIEW_TYPE_2D, .format = info.format, .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1}};
  CHECK(CALL(vkCreateImageView)(device, &view, NULL, &t.view));
  return t;
}

static VkPipeline make(VkPrimitiveTopology topology) {
  VkPipelineShaderStageCreateInfo stages[] = {
    {.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, .stage = VK_SHADER_STAGE_VERTEX_BIT, .module = vertex, .pName = "main"},
    {.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, .stage = VK_SHADER_STAGE_FRAGMENT_BIT, .module = fragment, .pName = "main"}};
  VkPipelineVertexInputStateCreateInfo input = {.sType = VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO};
  VkPipelineInputAssemblyStateCreateInfo assembly = {.sType = VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO, .topology = topology};
  VkPipelineViewportStateCreateInfo view = {.sType = VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO, .viewportCount = 1, .scissorCount = 1};
  VkPipelineRasterizationStateCreateInfo raster = {.sType = VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO, .lineWidth = 1};
  VkPipelineMultisampleStateCreateInfo samples = {.sType = VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO, .rasterizationSamples = VK_SAMPLE_COUNT_1_BIT};
  VkPipelineColorBlendAttachmentState attachment = {.colorWriteMask = 15};
  VkPipelineColorBlendStateCreateInfo blend = {.sType = VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO, .attachmentCount = 1, .pAttachments = &attachment};
  VkDynamicState states[] = {VK_DYNAMIC_STATE_VIEWPORT, VK_DYNAMIC_STATE_SCISSOR};
  VkPipelineDynamicStateCreateInfo dynamic = {.sType = VK_STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO, .dynamicStateCount = 2, .pDynamicStates = states};
  VkFormat format = VK_FORMAT_R8G8B8A8_UNORM;
  VkPipelineRenderingCreateInfo rendering = {.sType = VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO, .colorAttachmentCount = 1, .pColorAttachmentFormats = &format};
  VkGraphicsPipelineCreateInfo info = {.sType = VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO, .pNext = &rendering, .stageCount = 2, .pStages = stages, .pVertexInputState = &input,
    .pInputAssemblyState = &assembly, .pViewportState = &view, .pRasterizationState = &raster, .pMultisampleState = &samples, .pColorBlendState = &blend, .pDynamicState = &dynamic, .layout = layout};
  VkPipeline pipeline;
  CHECK(CALL(vkCreateGraphicsPipelines)(device, VK_NULL_HANDLE, 1, &info, NULL, &pipeline));
  return pipeline;
}

static VkPipeline strip, triangles;

static void begin_pass(VkCommandBuffer c, struct target *t, int clear, int part) {
  VkRenderingAttachmentInfo color = {.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, .imageView = t->view, .imageLayout = VK_IMAGE_LAYOUT_GENERAL,
    .loadOp = clear ? VK_ATTACHMENT_LOAD_OP_CLEAR : VK_ATTACHMENT_LOAD_OP_LOAD, .storeOp = VK_ATTACHMENT_STORE_OP_STORE};
  uint32_t side = part ? t->side / 2 : t->side;
  VkRenderingInfo pass = {.sType = VK_STRUCTURE_TYPE_RENDERING_INFO, .renderArea = {{0, 0}, {side, side}}, .layerCount = 1, .colorAttachmentCount = 1, .pColorAttachments = &color};
  CALL(vkCmdBeginRendering)(c, &pass);
  VkViewport viewport = {0, 0, t->side, t->side, 0, 1};
  VkRect2D scissor = {{0, 0}, {side, side}};
  CALL(vkCmdSetViewport)(c, 0, 1, &viewport);
  CALL(vkCmdSetScissor)(c, 0, 1, &scissor);
  float push[3] = {1, 1, 0};
  CALL(vkCmdPushConstants)(c, layout, VK_SHADER_STAGE_VERTEX_BIT | VK_SHADER_STAGE_FRAGMENT_BIT, 0, sizeof push, push);
  CALL(vkCmdBindPipeline)(c, VK_PIPELINE_BIND_POINT_GRAPHICS, strip);
}
static void plain(VkCommandBuffer c) { CALL(vkCmdDraw)(c, 4, 1, 0, 0); }
static void end_pass(VkCommandBuffer c) { CALL(vkCmdEndRendering)(c); }
static void barrier(VkCommandBuffer c) {
  VkMemoryBarrier all = {.sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER, .srcAccessMask = VK_ACCESS_MEMORY_WRITE_BIT, .dstAccessMask = VK_ACCESS_MEMORY_READ_BIT | VK_ACCESS_MEMORY_WRITE_BIT};
  CALL(vkCmdPipelineBarrier)(c, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, 0, 1, &all, 0, NULL, 0, NULL);
}
static void start(VkCommandBuffer c) {
  VkCommandBufferBeginInfo info = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT};
  CHECK(CALL(vkBeginCommandBuffer)(c, &info));
}

/* Three 16-bit indices from `first` on, of a buffer with `range` bytes from `offset` on. Returns how
 * many pixels of the target they draw. */
static int indexed(VkCommandBuffer c, struct target *t, uint32_t offset, uint32_t range, uint32_t first) {
  *(VkDrawIndexedIndirectCommand *)(bytes + INDEXED) = (VkDrawIndexedIndirectCommand){3, 1, first, 0, 0};
  CHECK(CALL(vkResetCommandBuffer)(c, 0));
  start(c);
  begin_pass(c, t, 1, 0);
  CALL(vkCmdBindPipeline)(c, VK_PIPELINE_BIND_POINT_GRAPHICS, triangles);
  ((PFN_vkCmdBindIndexBuffer2KHR)CALL(vkGetDeviceProcAddr)(device, "vkCmdBindIndexBuffer2KHR"))(c, buffer, INDICES + offset, range, VK_INDEX_TYPE_UINT16);
  CALL(vkCmdDrawIndexedIndirect)(c, buffer, INDEXED, 1, 20);
  end_pass(c);
  barrier(c);
  VkBufferImageCopy region = {.bufferOffset = PIXELS, .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1}, .imageExtent = {t->side, t->side, 1}};
  CALL(vkCmdCopyImageToBuffer)(c, t->image, VK_IMAGE_LAYOUT_GENERAL, buffer, 1, &region);
  barrier(c);
  CHECK(CALL(vkEndCommandBuffer)(c));
  memset(bytes + PIXELS, 0x55, SMALL * SMALL * 4);
  VkSubmitInfo submit = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &c};
  CHECK(CALL(vkQueueSubmit)(queue, 1, &submit, VK_NULL_HANDLE));
  CHECK(CALL(vkQueueWaitIdle)(queue));
  int drawn = 0;
  for (int i = 0; i < SMALL * SMALL; i++) drawn += bytes[PIXELS + i * 4 + 3] == 255;
  return drawn;
}

static double number(const char *log, const char *before) {
  const char *at = NULL;
  for (const char *p = log; (p = strstr(p, before)); p++) at = p;  /* the last report */
  return at ? atof(at + strlen(before)) : -1;
}
static void expect(const char *log, const char *before, double want) {
  double is = number(log, before);
  if (is < want - 0.15 || is > want + 0.15) FAIL("\"%s\": %.1f instead of %.1f", before, is, want);
}
/* The number in front of the text, in the last report */
static void expect_of(const char *log, const char *after, double want) {
  const char *at = NULL;
  for (const char *p = log; (p = strstr(p, after)); p++) at = p;
  while (at && at > log && (at[-1] == ' ')) at--;
  while (at && at > log && strchr("0123456789.", at[-1])) at--;
  double is = at ? atof(at) : -1;
  if (is < want - 0.15 || is > want + 0.15) FAIL("\"%s\": %.1f instead of %.1f", after, is, want);
}

int main(int argc, char **argv) {
  setenv("MESA_KK_DEBUG", "passes", 1);
  void *driver = argc > 1 ? dlopen(argv[1], RTLD_NOW) : NULL;
  get = driver ? (PFN_vkGetInstanceProcAddr)dlsym(driver, "vk_icdGetInstanceProcAddr") : NULL;
  if (!get) return fprintf(stderr, "usage: passes <libvulkan_kosmickrisp.dylib> [vkd3d]\n"), 64;
  /* The driver has its own settings for vkd3d-proton, one of them for indices. */
  const bool vkd3d = argc > 2 && !strcmp(argv[2], "vkd3d");
  char path[] = "/tmp/passes-XXXXXX";
  int file = mkstemp(path), old = dup(2);
  unlink(path);
  dup2(file, 2);

  VkApplicationInfo app = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .pEngineName = vkd3d ? "vkd3d" : NULL, .apiVersion = VK_API_VERSION_1_3};
  const char *instance_extensions[] = {"VK_KHR_surface", "VK_EXT_metal_surface"};
  VkInstanceCreateInfo instance_info = {.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app, .enabledExtensionCount = 2, .ppEnabledExtensionNames = instance_extensions};
  CHECK(CALL(vkCreateInstance)(&instance_info, NULL, &instance));
  uint32_t one = 1;
  CHECK(CALL(vkEnumeratePhysicalDevices)(instance, &one, &physical));
  float priority = 1;
  VkDeviceQueueCreateInfo queue_info = {.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueCount = 1, .pQueuePriorities = &priority};
  /* As vkd3d-proton has it */
  VkPhysicalDeviceRobustness2FeaturesEXT robust = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ROBUSTNESS_2_FEATURES_EXT, .robustBufferAccess2 = VK_TRUE, .nullDescriptor = VK_TRUE};
  VkPhysicalDeviceMaintenance5FeaturesKHR five = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_MAINTENANCE_5_FEATURES_KHR, .pNext = &robust, .maintenance5 = VK_TRUE};
  VkPhysicalDeviceVulkan13Features f13 = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES, .pNext = &five, .dynamicRendering = VK_TRUE, .synchronization2 = VK_TRUE};
  VkPhysicalDeviceVulkan12Features f12 = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_FEATURES, .pNext = &f13, .drawIndirectCount = VK_TRUE};
  VkPhysicalDeviceFeatures2 features = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, .pNext = &f12, .features = {.robustBufferAccess = VK_TRUE, .multiDrawIndirect = VK_TRUE, .drawIndirectFirstInstance = VK_TRUE}};
  const char *extensions[] = {"VK_KHR_swapchain", "VK_EXT_robustness2", "VK_KHR_maintenance5"};
  VkDeviceCreateInfo device_info = {.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .pNext = &features, .queueCreateInfoCount = 1, .pQueueCreateInfos = &queue_info, .enabledExtensionCount = 3, .ppEnabledExtensionNames = extensions};
  CHECK(CALL(vkCreateDevice)(physical, &device_info, NULL, &device));
  CALL(vkGetDeviceQueue)(device, 0, 0, &queue);
  VkCommandPoolCreateInfo pool_info = {.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, .flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT};
  CHECK(CALL(vkCreateCommandPool)(device, &pool_info, NULL, &pool));
  VkPushConstantRange range = {VK_SHADER_STAGE_VERTEX_BIT | VK_SHADER_STAGE_FRAGMENT_BIT, 0, 12};
  VkPipelineLayoutCreateInfo layout_info = {.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, .pushConstantRangeCount = 1, .pPushConstantRanges = &range};
  CHECK(CALL(vkCreatePipelineLayout)(device, &layout_info, NULL, &layout));
  VkShaderModuleCreateInfo module = {.sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, .codeSize = sizeof spirv_formats_vert, .pCode = spirv_formats_vert};
  CHECK(CALL(vkCreateShaderModule)(device, &module, NULL, &vertex));
  module.codeSize = sizeof spirv_formats_frag, module.pCode = spirv_formats_frag;
  CHECK(CALL(vkCreateShaderModule)(device, &module, NULL, &fragment));
  /* A compute shader, to run after a pass in the same command buffer */
  VkDescriptorSetLayoutBinding binding = {.descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, .descriptorCount = 1, .stageFlags = VK_SHADER_STAGE_COMPUTE_BIT};
  VkDescriptorSetLayoutCreateInfo set_info = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, .bindingCount = 1, .pBindings = &binding};
  VkDescriptorSetLayout set_layout;
  CHECK(CALL(vkCreateDescriptorSetLayout)(device, &set_info, NULL, &set_layout));
  VkPipelineLayoutCreateInfo compute_layout_info = {.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, .setLayoutCount = 1, .pSetLayouts = &set_layout};
  VkPipelineLayout compute_layout;
  CHECK(CALL(vkCreatePipelineLayout)(device, &compute_layout_info, NULL, &compute_layout));
  VkShaderModule compute_module;
  module.codeSize = sizeof spirv_add, module.pCode = spirv_add;
  CHECK(CALL(vkCreateShaderModule)(device, &module, NULL, &compute_module));
  const uint32_t loops = 1024;
  VkSpecializationMapEntry entry = {1, 0, 4};
  VkSpecializationInfo constants = {1, &entry, 4, &loops};
  VkComputePipelineCreateInfo compute_info = {.sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO, .layout = compute_layout,
    .stage = {.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, .stage = VK_SHADER_STAGE_COMPUTE_BIT, .module = compute_module, .pName = "main", .pSpecializationInfo = &constants}};
  VkPipeline compute;
  CHECK(CALL(vkCreateComputePipelines)(device, VK_NULL_HANDLE, 1, &compute_info, NULL, &compute));
  strip = make(VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP), triangles = make(VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST);

  VkBufferCreateInfo buffer_info = {.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = SIZE, .usage = VK_BUFFER_USAGE_TRANSFER_DST_BIT | VK_BUFFER_USAGE_INDIRECT_BUFFER_BIT | VK_BUFFER_USAGE_INDEX_BUFFER_BIT | VK_BUFFER_USAGE_STORAGE_BUFFER_BIT};
  CHECK(CALL(vkCreateBuffer)(device, &buffer_info, NULL, &buffer));
  VkMemoryRequirements needs;
  CALL(vkGetBufferMemoryRequirements)(device, buffer, &needs);
  VkPhysicalDeviceMemoryProperties types;
  CALL(vkGetPhysicalDeviceMemoryProperties)(physical, &types);
  uint32_t type = 0;
  VkMemoryPropertyFlags wanted = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
  while (type < types.memoryTypeCount && (types.memoryTypes[type].propertyFlags & wanted) != wanted) type++;
  VkMemoryAllocateInfo memory_info = {.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .allocationSize = needs.size, .memoryTypeIndex = type};
  VkDeviceMemory memory;
  CHECK(CALL(vkAllocateMemory)(device, &memory_info, NULL, &memory));
  CHECK(CALL(vkBindBufferMemory)(device, buffer, memory, 0));
  CHECK(CALL(vkMapMemory)(device, memory, 0, VK_WHOLE_SIZE, 0, (void **)&bytes));

  VkDescriptorPoolSize pool_size = {VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1};
  VkDescriptorPoolCreateInfo sets_info = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, .maxSets = 1, .poolSizeCount = 1, .pPoolSizes = &pool_size};
  VkDescriptorPool sets;
  CHECK(CALL(vkCreateDescriptorPool)(device, &sets_info, NULL, &sets));
  VkDescriptorSetAllocateInfo set_allocate = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, .descriptorPool = sets, .descriptorSetCount = 1, .pSetLayouts = &set_layout};
  VkDescriptorSet set;
  CHECK(CALL(vkAllocateDescriptorSets)(device, &set_allocate, &set));
  VkDescriptorBufferInfo numbers = {buffer, NUMBERS, GROUPS * 64 * 4};
  VkWriteDescriptorSet write = {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = set, .descriptorCount = 1, .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, .pBufferInfo = &numbers};
  CALL(vkUpdateDescriptorSets)(device, 1, &write, 0, NULL);

  struct target small = make_target(SMALL), other = make_target(SMALL), large = make_target(LARGE);
  VkCommandBufferAllocateInfo allocate = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pool, .commandBufferCount = 12};
  VkCommandBuffer all[12];
  CHECK(CALL(vkAllocateCommandBuffers)(device, &allocate, all));

  /* Index values: three good ones, then three that draw the other half of the target. Those must not
   * be seen when the range ends before them: they then read as 0, and three equal corners draw
   * nothing. */
  static const uint16_t values[] = {0, 1, 2, 3, 2, 1, 0, 1, 2, 3, 2, 1};
  memcpy(bytes + INDICES, values, sizeof values);
  /* The far ones have something to find as well. */
  memcpy(bytes + INDICES + FAR * 2, values, sizeof values);
  const int half = SMALL * SMALL / 2, slack = SMALL;
  static const struct { uint32_t offset, range, first; int draws; const char *what; } cases[] = {
    {0, 6, 0, 1, "three indices, a range of 6"}, {0, 12, 3, 1, "the second three of 12 bytes"}, {2, 6, 0, 1, "from byte 2 on, a range of 6"},
    {0, 6, 3, 0, "past a range of 6"}, {0, 8, 4, 0, "past a range of 8"}, {2, 6, 3, 0, "past a range of 6 from byte 2 on"}, {0, 12, 6, 0, "past a range of 12"}, {2, 10, 5, 0, "past a range of 10 from byte 2 on"},
    {0, 6, FAR, 0, "far past a range of 6"}, {2, 6, FAR - 1, 0, "far past a range of 6 from byte 2 on"}};
  for (unsigned i = 0; i < sizeof cases / sizeof *cases; i++) {
    int drawn = indexed(all[0], &small, cases[i].offset, cases[i].range, cases[i].first);
    int good = cases[i].draws ? drawn > half - slack && drawn < half + slack : drawn == 0;
    printf("  indices: %s: %d pixels%s\n", cases[i].what, drawn, good ? "" : ", WRONG");
    if (!good) failures++;
  }
  /* The one index that shares a word with the end of the range: { 0, 1, 2 | 3 } drawn from 1 on uses
   * 1, 2 and the next one. Exact, it reads as 0: corners 1, 2, 0 draw the first half. With the setting
   * for vkd3d-proton it is read: 1, 2, 3 draw the other half, and there is no copy. */
  int drawn = indexed(all[0], &small, 0, 6, 1), first_half = 0;
  for (int i = 0; i < SMALL * SMALL; i++) first_half += bytes[PIXELS + i * 4 + 3] == 255 && i % SMALL + i / SMALL < SMALL;
  printf("  indices: the one behind a range of 6: %d pixels, %d in the first half\n", drawn, first_half);
  const int in_half = vkd3d ? drawn - first_half : first_half;
  if (in_half < half - slack || drawn > half + slack) FAIL("that index is not read as it should be");

  CAMetalLayer *layer = [CAMetalLayer layer];
  layer.drawableSize = CGSizeMake(SMALL, SMALL);
  VkMetalSurfaceCreateInfoEXT surface_info = {.sType = VK_STRUCTURE_TYPE_METAL_SURFACE_CREATE_INFO_EXT, .pLayer = layer};
  VkSurfaceKHR surface;
  CHECK(CALL(vkCreateMetalSurfaceEXT)(instance, &surface_info, NULL, &surface));
  VkSwapchainCreateInfoKHR swap = {.sType = VK_STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR, .surface = surface, .minImageCount = 3, .imageFormat = VK_FORMAT_B8G8R8A8_UNORM, .imageExtent = {SMALL, SMALL}, .imageArrayLayers = 1,
    .imageUsage = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT, .preTransform = VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR, .compositeAlpha = VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR, .presentMode = VK_PRESENT_MODE_FIFO_KHR};
  VkSwapchainKHR swapchain;
  CHECK(CALL(vkCreateSwapchainKHR)(device, &swap, NULL, &swapchain));
  VkSemaphoreCreateInfo semaphore_info = {.sType = VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO};
  VkSemaphore ready, done;
  CHECK(CALL(vkCreateSemaphore)(device, &semaphore_info, NULL, &ready));
  CHECK(CALL(vkCreateSemaphore)(device, &semaphore_info, NULL, &done));

  *(VkDrawIndirectCommand *)(bytes + DRAW) = (VkDrawIndirectCommand){4, 1, 0, 0};
  *(uint32_t *)(bytes + COUNT) = 1;
  *(VkDrawIndexedIndirectCommand *)(bytes + INDEXED) = (VkDrawIndexedIndirectCommand){3, 1, 0, 0, 0};

  uint64_t end = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) + SECONDS * 1000000000ull;
  int frames = 0;
  for (; clock_gettime_nsec_np(CLOCK_UPTIME_RAW) < end; frames++) @autoreleasepool {
    CHECK(CALL(vkDeviceWaitIdle)(device));
    VkCommandBuffer *c = all + 1;
    for (int i = 0; i < 5; i++) { CHECK(CALL(vkResetCommandBuffer)(c[i], 0)); start(c[i]); }
    /* 0: the large target, cleared */
    begin_pass(c[0], &large, 1, 0), plain(c[0]), end_pass(c[0]);
    begin_pass(c[0], &small, 1, 0), plain(c[0]), plain(c[0]), end_pass(c[0]);
    /* 1: goes on with it, twice; then with a draw that has a count, which breaks the pass; then one
     * whose indices are copied, which breaks it again */
    begin_pass(c[1], &small, 0, 0), plain(c[1]), end_pass(c[1]);
    begin_pass(c[1], &small, 0, 0), plain(c[1]);
    CALL(vkCmdDrawIndirectCount)(c[1], buffer, DRAW, buffer, COUNT, 1, 16);
    CALL(vkCmdBindPipeline)(c[1], VK_PIPELINE_BIND_POINT_GRAPHICS, triangles);
    ((PFN_vkCmdBindIndexBuffer2KHR)CALL(vkGetDeviceProcAddr)(device, "vkCmdBindIndexBuffer2KHR"))(c[1], buffer, INDICES, 6, VK_INDEX_TYPE_UINT16);
    CALL(vkCmdDrawIndexedIndirect)(c[1], buffer, INDEXED, 1, 20);
    end_pass(c[1]);
    /* 2: nothing. 3: a copy, then the same targets */
    CALL(vkCmdFillBuffer)(c[3], buffer, PIXELS, 64, 0);
    begin_pass(c[3], &small, 0, 0), plain(c[3]), end_pass(c[3]);
    /* 4, a later submit: the same, then a part of another one */
    begin_pass(c[4], &small, 0, 0), plain(c[4]), end_pass(c[4]);
    begin_pass(c[4], &other, 1, 1), plain(c[4]), end_pass(c[4]);
    for (int i = 0; i < 5; i++) CHECK(CALL(vkEndCommandBuffer)(c[i]));
    VkSubmitInfo submits[] = {{.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 4, .pCommandBuffers = c},
                              {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = c + 4}};
    CHECK(CALL(vkQueueSubmit)(queue, 1, &submits[0], VK_NULL_HANDLE));
    CHECK(CALL(vkQueueSubmit)(queue, 1, &submits[1], VK_NULL_HANDLE));

    uint32_t index;
    CHECK(CALL(vkAcquireNextImageKHR)(device, swapchain, UINT64_MAX, ready, VK_NULL_HANDLE, &index));
    VkImage images[8];
    uint32_t count = 8;
    CALL(vkGetSwapchainImagesKHR)(device, swapchain, &count, images);
    VkCommandBuffer p = all[6];
    CHECK(CALL(vkResetCommandBuffer)(p, 0));
    start(p);
    /* Two draws, then one dispatch: each has to be logged with its own shader and count. */
    begin_pass(p, &other, 1, 0), plain(p), plain(p), end_pass(p);
    barrier(p);
    CALL(vkCmdBindPipeline)(p, VK_PIPELINE_BIND_POINT_COMPUTE, compute);
    CALL(vkCmdBindDescriptorSets)(p, VK_PIPELINE_BIND_POINT_COMPUTE, compute_layout, 0, 1, &set, 0, NULL);
    CALL(vkCmdDispatch)(p, GROUPS, 1, 1);
    VkClearColorValue color = {.float32 = {0, 0, 1, 1}};
    VkImageSubresourceRange whole = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1};
    VkImageMemoryBarrier to = {.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER, .dstAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT, .newLayout = VK_IMAGE_LAYOUT_GENERAL, .image = images[index], .subresourceRange = whole};
    CALL(vkCmdPipelineBarrier)(p, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT, 0, 0, NULL, 0, NULL, 1, &to);
    CALL(vkCmdClearColorImage)(p, images[index], VK_IMAGE_LAYOUT_GENERAL, &color, 1, &whole);
    to.oldLayout = VK_IMAGE_LAYOUT_GENERAL, to.newLayout = VK_IMAGE_LAYOUT_PRESENT_SRC_KHR;
    CALL(vkCmdPipelineBarrier)(p, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, 0, 0, NULL, 0, NULL, 1, &to);
    CHECK(CALL(vkEndCommandBuffer)(p));
    VkPipelineStageFlags at = VK_PIPELINE_STAGE_ALL_COMMANDS_BIT;
    VkSubmitInfo last = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .waitSemaphoreCount = 1, .pWaitSemaphores = &ready, .pWaitDstStageMask = &at, .commandBufferCount = 1, .pCommandBuffers = &p, .signalSemaphoreCount = 1, .pSignalSemaphores = &done};
    CHECK(CALL(vkQueueSubmit)(queue, 1, &last, VK_NULL_HANDLE));
    VkPresentInfoKHR present = {.sType = VK_STRUCTURE_TYPE_PRESENT_INFO_KHR, .waitSemaphoreCount = 1, .pWaitSemaphores = &done, .swapchainCount = 1, .pSwapchains = &swapchain, .pImageIndices = &index};
    VkResult presented = CALL(vkQueuePresentKHR)(queue, &present);
    if (presented != VK_SUCCESS && presented != VK_SUBOPTIMAL_KHR) CHECK(presented);
  }
  CHECK(CALL(vkDeviceWaitIdle)(device));
  fflush(stderr);
  dup2(old, 2);
  off_t size = lseek(file, 0, SEEK_END);
  char *log = calloc(1, (size_t)size + 1);
  pread(file, log, (size_t)size, 0);
  printf("%d frames\n%s", frames, log);

  expect(log, "same targets as the pass before: ", 1);          /* the second pass of 1 */
  expect_of(log, "in the next one of the submit", 1);            /* 1 after 0 */
  expect_of(log, "in a later submit", 1);                        /* 4 after 3 */
  expect_of(log, "with compute or copies between", 1);           /* 3 after its copy */
  expect_of(log, "count draw", 1);
  if (vkd3d) {
    if (!strstr(log, "index or vertex copies: none")) FAIL("indices are copied for vkd3d-proton");
  } else expect(log, "index or vertex copies: ", 1);
  expect_of(log, "after a break", vkd3d ? 1 : 2);
  expect_of(log, "passes with a partial area", 1);
  char *top = strstr(log, "ms, ends at");
  if (!top) FAIL("no pass has a time");
  else {
    char *line = strndup(top, strcspn(top, "\n"));
    if (!strstr(line, "render 1024x1024")) FAIL("the longest pass is not the large one: %s", line);
    free(line);
    double pass = atof(top - 7), busy = number(log, "GPU busy ");
    printf("the large pass took %.2f ms, all of a frame %.2f ms\n", pass, busy);
    if (pass > busy * 1.1 || pass < busy * 0.5) FAIL("the large pass's time does not fit the frame's");
  }
  /* The shader of a compute encoder must be none that a render encoder had. */
  char drawn_with[512][17];
  int shaders = 0, dispatches = 0;
  static const char LAST[] = "last shader ";
  for (int compute_lines = 0; compute_lines < 2; compute_lines++) {
    for (const char *p = log; (p = strstr(p, "ms, ends at")); p++) {
      char *line = strndup(p, strcspn(p, "\n")), *shader = strstr(line, LAST), *work = strstr(line, ", compute, ");
      if (shader && !work && !compute_lines && shaders < 512) snprintf(drawn_with[shaders++], 17, "%s", shader + sizeof LAST - 1);
      if (shader && work && compute_lines) {
        int count = atoi(work + 11);
        if (count == 1) dispatches++;
        if (count > 1) FAIL("a compute encoder has more than its one dispatch: %s", line);
        for (int i = 0; i < shaders && count; i++)
          if (!strncmp(drawn_with[i], shader + sizeof LAST - 1, 16)) { FAIL("a compute encoder has the shader of a pass: %s", line); break; }
      }
      free(line);
    }
  }
  if (!dispatches) FAIL("the dispatch is not among the longest passes");
  if (!strstr(log, "r8g8b8a8_unorm, ")) FAIL("no attachment format is listed");
  return failures != 0;
}
