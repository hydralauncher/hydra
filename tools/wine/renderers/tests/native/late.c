/* Do pipelines that are in use get a better one, and is that one right?
 *
 *   late <libvulkan_kosmickrisp.dylib>
 *
 * KosmicKrisp compiles a pipeline once more on a thread of its own when it keeps being used: whole where the
 * first one was specialized, and with a lean and a full body where the first has only the full one. This
 * draws until the log says that the thread is done, compares every picture with the first one bit for bit,
 * and the number of pipelines in the log with what MESA_KK_DEBUG lets expect (no_two_bodies,
 * direct_two_bodies, no_late_pipelines, no_specialization). Then it draws with a custom border, made only
 * now. Fragment shaders that write depth, pipelines with few draws, and those of a device that made such a
 * sampler first must not get two bodies later. Last it
 * destroys pipelines, and then the device, while they wait for the thread. Ends with 0 if all is
 * well. */
#include <dlfcn.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan.h>
#define alignas(n)
#include "../shaders/vulkan.h"

enum { SIDE = 32, TARGET = 128, SIZE = TARGET * TARGET * 16, KINDS = 3, DOOMED = 12, USES = 40 };

static PFN_vkGetInstanceProcAddr get;
static VkInstance instance;
static VkPhysicalDevice physical;
static VkDevice device;
static VkQueue queue;
static VkCommandPool pool;

#define CALL(name) ((PFN_##name)get(instance, #name))
#define CHECK(x) do { VkResult r_ = (x); if (r_ != VK_SUCCESS) { printf("%s: %d\n", #x, r_); exit(2); } } while (0)

static VkDeviceMemory allocate(VkMemoryRequirements needs, VkMemoryPropertyFlags wanted) {
  VkPhysicalDeviceMemoryProperties types;
  CALL(vkGetPhysicalDeviceMemoryProperties)(physical, &types);
  uint32_t type = 0;
  while (type < types.memoryTypeCount && !((needs.memoryTypeBits >> type & 1) && (types.memoryTypes[type].propertyFlags & wanted) == wanted)) type++;
  VkMemoryAllocateInfo info = {.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .allocationSize = needs.size, .memoryTypeIndex = type};
  VkDeviceMemory memory;
  CHECK(CALL(vkAllocateMemory)(device, &info, NULL, &memory));
  return memory;
}

static VkCommandBuffer begin(void) {
  VkCommandBufferAllocateInfo info = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pool, .commandBufferCount = 1};
  VkCommandBufferBeginInfo start = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT};
  VkCommandBuffer c;
  CHECK(CALL(vkAllocateCommandBuffers)(device, &info, &c));
  CHECK(CALL(vkBeginCommandBuffer)(c, &start));
  return c;
}

static void run(VkCommandBuffer c) {
  CHECK(CALL(vkEndCommandBuffer)(c));
  VkSubmitInfo info = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &c};
  CHECK(CALL(vkQueueSubmit)(queue, 1, &info, VK_NULL_HANDLE));
  CHECK(CALL(vkQueueWaitIdle)(queue));
}

static void everything(VkCommandBuffer c) {
  VkMemoryBarrier2 all = {.sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER_2, .srcStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT, .srcAccessMask = VK_ACCESS_2_MEMORY_WRITE_BIT,
    .dstStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT | VK_PIPELINE_STAGE_2_HOST_BIT, .dstAccessMask = VK_ACCESS_2_MEMORY_READ_BIT | VK_ACCESS_2_MEMORY_WRITE_BIT};
  VkDependencyInfo info = {.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .memoryBarrierCount = 1, .pMemoryBarriers = &all};
  CALL(vkCmdPipelineBarrier2)(c, &info);
}

static VkBuffer buffer;
static unsigned char *bytes;
static VkImage target;
static VkImageView target_view, depth_view;
static VkDescriptorSet set;
static VkPipelineLayout layout;
static int log_file;
static int failures;

static VkImage make_image(VkFormat format, uint32_t side, VkImageUsageFlags usage, VkImageView *view) {
  const VkImageAspectFlags aspect = format == VK_FORMAT_D32_SFLOAT ? VK_IMAGE_ASPECT_DEPTH_BIT : VK_IMAGE_ASPECT_COLOR_BIT;
  VkImageCreateInfo info = {.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, .imageType = VK_IMAGE_TYPE_2D, .format = format, .extent = {side, side, 1}, .mipLevels = 1, .arrayLayers = 1, .samples = VK_SAMPLE_COUNT_1_BIT, .usage = usage};
  VkImage image;
  CHECK(CALL(vkCreateImage)(device, &info, NULL, &image));
  VkMemoryRequirements needs;
  CALL(vkGetImageMemoryRequirements)(device, image, &needs);
  CHECK(CALL(vkBindImageMemory)(device, image, allocate(needs, 0), 0));
  VkImageViewCreateInfo view_info = {.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, .image = image, .viewType = VK_IMAGE_VIEW_TYPE_2D, .format = format, .subresourceRange = {aspect, 0, 1, 0, 1}};
  CHECK(CALL(vkCreateImageView)(device, &view_info, NULL, view));
  VkCommandBuffer c = begin();
  VkImageMemoryBarrier2 first = {.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2, .dstStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT, .newLayout = VK_IMAGE_LAYOUT_GENERAL, .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
    .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED, .image = image, .subresourceRange = view_info.subresourceRange};
  VkDependencyInfo to = {.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .imageMemoryBarrierCount = 1, .pImageMemoryBarriers = &first};
  CALL(vkCmdPipelineBarrier2)(c, &to);
  run(c);
  return image;
}

/* Puts a plain sampler, or one with a custom border, into the set */
static void use_sampler(uint32_t slot, bool special) {
  VkSamplerCustomBorderColorCreateInfoEXT color = {.sType = VK_STRUCTURE_TYPE_SAMPLER_CUSTOM_BORDER_COLOR_CREATE_INFO_EXT, .customBorderColor = {.float32 = {1, 0.25f, 0.5f, 1}}, .format = VK_FORMAT_R8G8B8A8_UNORM};
  const VkSamplerAddressMode mode = special ? VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER : VK_SAMPLER_ADDRESS_MODE_REPEAT;
  VkSamplerCreateInfo info = {.sType = VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO, .pNext = special ? &color : NULL, .magFilter = VK_FILTER_LINEAR, .minFilter = VK_FILTER_LINEAR, .addressModeU = mode, .addressModeV = mode, .addressModeW = mode,
    .maxLod = VK_LOD_CLAMP_NONE, .borderColor = special ? VK_BORDER_COLOR_FLOAT_CUSTOM_EXT : VK_BORDER_COLOR_FLOAT_TRANSPARENT_BLACK};
  VkDescriptorImageInfo image = {0};
  CHECK(CALL(vkCreateSampler)(device, &info, NULL, &image.sampler));
  VkWriteDescriptorSet write = {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = set, .dstBinding = 1, .dstArrayElement = slot, .descriptorCount = 1, .descriptorType = VK_DESCRIPTOR_TYPE_SAMPLER, .pImageInfo = &image};
  CALL(vkUpdateDescriptorSets)(device, 1, &write, 0, NULL);
}

static VkPipelineShaderStageCreateInfo stage(VkShaderStageFlagBits bit, const uint32_t *code, size_t size) {
  VkShaderModuleCreateInfo info = {.sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, .codeSize = size, .pCode = code};
  VkPipelineShaderStageCreateInfo made = {.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, .stage = bit, .pName = "main"};
  CHECK(CALL(vkCreateShaderModule)(device, &info, NULL, &made.module));
  return made;
}

static void open_device(void) {
  float priority = 1;
  VkDeviceQueueCreateInfo queue_info = {.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueCount = 1, .pQueuePriorities = &priority};
  VkPhysicalDeviceCustomBorderColorFeaturesEXT borders = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_CUSTOM_BORDER_COLOR_FEATURES_EXT, .customBorderColors = VK_TRUE, .customBorderColorWithoutFormat = VK_TRUE};
  VkPhysicalDeviceVulkan13Features f13 = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES, .pNext = &borders, .synchronization2 = VK_TRUE, .dynamicRendering = VK_TRUE};
  VkPhysicalDeviceFeatures2 features = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, .pNext = &f13, .features = {.shaderSampledImageArrayDynamicIndexing = VK_TRUE}};
  const char *extension = "VK_EXT_custom_border_color";
  VkDeviceCreateInfo device_info = {.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .pNext = &features, .queueCreateInfoCount = 1, .pQueueCreateInfos = &queue_info, .enabledExtensionCount = 1, .ppEnabledExtensionNames = &extension};
  CHECK(CALL(vkCreateDevice)(physical, &device_info, NULL, &device));
  CALL(vkGetDeviceQueue)(device, 0, 0, &queue);
  VkCommandPoolCreateInfo pool_info = {.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO};
  CHECK(CALL(vkCreateCommandPool)(device, &pool_info, NULL, &pool));

  VkBufferCreateInfo buffer_info = {.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = SIZE, .usage = VK_BUFFER_USAGE_TRANSFER_SRC_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT | VK_BUFFER_USAGE_STORAGE_BUFFER_BIT};
  CHECK(CALL(vkCreateBuffer)(device, &buffer_info, NULL, &buffer));
  VkMemoryRequirements needs;
  CALL(vkGetBufferMemoryRequirements)(device, buffer, &needs);
  VkDeviceMemory memory = allocate(needs, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT);
  CHECK(CALL(vkBindBufferMemory)(device, buffer, memory, 0));
  CHECK(CALL(vkMapMemory)(device, memory, 0, VK_WHOLE_SIZE, 0, (void **)&bytes));

  VkDescriptorImageInfo picture = {.imageLayout = VK_IMAGE_LAYOUT_GENERAL};
  VkImage image = make_image(VK_FORMAT_R8G8B8A8_UNORM, SIDE, VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT, &picture.imageView);
  target = make_image(VK_FORMAT_R32G32B32A32_SFLOAT, TARGET, VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT, &target_view);
  make_image(VK_FORMAT_D32_SFLOAT, TARGET, VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT, &depth_view);
  uint32_t random = 1;
  for (uint32_t i = 0; i < SIDE * SIDE; i++) random = random * 1664525 + 1013904223, memcpy(bytes + i * 4, &random, 4);
  VkCommandBuffer c = begin();
  VkBufferImageCopy copy = {.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1}, .imageExtent = {SIDE, SIDE, 1}};
  CALL(vkCmdCopyBufferToImage)(c, buffer, image, VK_IMAGE_LAYOUT_GENERAL, 1, &copy);
  everything(c);
  run(c);

  VkDescriptorSetLayoutBinding bindings[] = {{0, VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, 1, VK_SHADER_STAGE_ALL, NULL}, {1, VK_DESCRIPTOR_TYPE_SAMPLER, 2, VK_SHADER_STAGE_ALL, NULL}, {2, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, VK_SHADER_STAGE_ALL, NULL}};
  VkDescriptorSetLayoutCreateInfo set_info = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, .bindingCount = 3, .pBindings = bindings};
  VkDescriptorSetLayout set_layout;
  CHECK(CALL(vkCreateDescriptorSetLayout)(device, &set_info, NULL, &set_layout));
  VkPipelineLayoutCreateInfo layout_info = {.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, .setLayoutCount = 1, .pSetLayouts = &set_layout};
  CHECK(CALL(vkCreatePipelineLayout)(device, &layout_info, NULL, &layout));
  VkDescriptorPoolSize sizes[] = {{VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, 1}, {VK_DESCRIPTOR_TYPE_SAMPLER, 2}, {VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1}};
  VkDescriptorPoolCreateInfo sets_info = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, .maxSets = 1, .poolSizeCount = 3, .pPoolSizes = sizes};
  VkDescriptorPool sets;
  CHECK(CALL(vkCreateDescriptorPool)(device, &sets_info, NULL, &sets));
  VkDescriptorSetAllocateInfo set_allocate = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, .descriptorPool = sets, .descriptorSetCount = 1, .pSetLayouts = &set_layout};
  CHECK(CALL(vkAllocateDescriptorSets)(device, &set_allocate, &set));
  VkWriteDescriptorSet write = {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = set, .descriptorCount = 1, .descriptorType = VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, .pImageInfo = &picture};
  CALL(vkUpdateDescriptorSets)(device, 1, &write, 0, NULL);
  VkDescriptorBufferInfo results = {buffer, 0, VK_WHOLE_SIZE};
  write.dstBinding = 2, write.descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, write.pBufferInfo = &results;
  CALL(vkUpdateDescriptorSets)(device, 1, &write, 0, NULL);
  use_sampler(0, false);
  use_sampler(1, false);
}

static VkPipeline make_pipeline(uint32_t kind, bool depth) {
  VkPipelineShaderStageCreateInfo stages[] = {stage(VK_SHADER_STAGE_VERTEX_BIT, spirv_late_vert, sizeof spirv_late_vert),
    depth ? stage(VK_SHADER_STAGE_FRAGMENT_BIT, spirv_late_frag2, sizeof spirv_late_frag2) : stage(VK_SHADER_STAGE_FRAGMENT_BIT, spirv_late_frag, sizeof spirv_late_frag)};
  VkSpecializationMapEntry entry = {0, 0, 4};
  VkSpecializationInfo constant = {1, &entry, 4, &kind};
  stages[1].pSpecializationInfo = &constant;
  VkPipelineVertexInputStateCreateInfo input = {.sType = VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO};
  VkPipelineInputAssemblyStateCreateInfo assembly = {.sType = VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO, .topology = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST};
  VkViewport viewport = {0, 0, TARGET, TARGET, 0, 1};
  VkRect2D scissor = {{0, 0}, {TARGET, TARGET}};
  VkPipelineViewportStateCreateInfo view = {.sType = VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO, .viewportCount = 1, .pViewports = &viewport, .scissorCount = 1, .pScissors = &scissor};
  VkPipelineRasterizationStateCreateInfo raster = {.sType = VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO, .lineWidth = 1};
  VkPipelineMultisampleStateCreateInfo samples = {.sType = VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO, .rasterizationSamples = VK_SAMPLE_COUNT_1_BIT};
  VkPipelineColorBlendAttachmentState attachment = {.colorWriteMask = 15};
  VkPipelineColorBlendStateCreateInfo blend = {.sType = VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO, .attachmentCount = 1, .pAttachments = &attachment};
  VkFormat format = VK_FORMAT_R32G32B32A32_SFLOAT;
  VkPipelineRenderingCreateInfo rendering = {.sType = VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO, .colorAttachmentCount = 1, .pColorAttachmentFormats = &format, .depthAttachmentFormat = VK_FORMAT_D32_SFLOAT};
  VkPipelineDepthStencilStateCreateInfo test = {.sType = VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO, .depthTestEnable = VK_TRUE, .depthWriteEnable = VK_TRUE, .depthCompareOp = VK_COMPARE_OP_ALWAYS};
  VkGraphicsPipelineCreateInfo info = {.sType = VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO, .pNext = &rendering, .stageCount = 2, .pStages = stages, .pVertexInputState = &input, .pInputAssemblyState = &assembly,
    .pViewportState = &view, .pRasterizationState = &raster, .pMultisampleState = &samples, .pDepthStencilState = &test, .pColorBlendState = &blend, .layout = layout};
  VkPipeline pipeline;
  CHECK(CALL(vkCreateGraphicsPipelines)(device, VK_NULL_HANDLE, 1, &info, NULL, &pipeline));
  return pipeline;
}

static VkPipeline make_compute(uint32_t kind) {
  VkComputePipelineCreateInfo info = {.sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO, .stage = stage(VK_SHADER_STAGE_COMPUTE_BIT, spirv_late_comp, sizeof spirv_late_comp), .layout = layout};
  VkSpecializationMapEntry entry = {0, 0, 4};
  VkSpecializationInfo constant = {1, &entry, 4, &kind};
  info.stage.pSpecializationInfo = &constant;
  VkPipeline pipeline;
  CHECK(CALL(vkCreateComputePipelines)(device, VK_NULL_HANDLE, 1, &info, NULL, &pipeline));
  return pipeline;
}

/* As draw, with a compute pipeline */
static void dispatch(VkPipeline pipeline) {
  VkCommandBuffer c = begin();
  CALL(vkCmdBindPipeline)(c, VK_PIPELINE_BIND_POINT_COMPUTE, pipeline);
  CALL(vkCmdBindDescriptorSets)(c, VK_PIPELINE_BIND_POINT_COMPUTE, layout, 0, 1, &set, 0, NULL);
  CALL(vkCmdDispatch)(c, TARGET / 8, TARGET / 8, 1);
  everything(c);
  run(c);
  CALL(vkFreeCommandBuffers)(device, pool, 1, &c);
}

static void start_pass(VkCommandBuffer c) {
  VkRenderingAttachmentInfo color = {.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, .imageView = target_view, .imageLayout = VK_IMAGE_LAYOUT_GENERAL, .loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR, .storeOp = VK_ATTACHMENT_STORE_OP_STORE};
  VkRenderingAttachmentInfo depth = {.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, .imageView = depth_view, .imageLayout = VK_IMAGE_LAYOUT_GENERAL, .loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR, .storeOp = VK_ATTACHMENT_STORE_OP_STORE};
  VkRenderingInfo pass = {.sType = VK_STRUCTURE_TYPE_RENDERING_INFO, .renderArea = {{0, 0}, {TARGET, TARGET}}, .layerCount = 1, .colorAttachmentCount = 1, .pColorAttachments = &color, .pDepthAttachment = &depth};
  CALL(vkCmdBeginRendering)(c, &pass);
  CALL(vkCmdBindDescriptorSets)(c, VK_PIPELINE_BIND_POINT_GRAPHICS, layout, 0, 1, &set, 0, NULL);
}

/* One use of a pipeline; the picture ends up in bytes */
static void draw(VkPipeline pipeline) {
  VkCommandBuffer c = begin();
  start_pass(c);
  CALL(vkCmdBindPipeline)(c, VK_PIPELINE_BIND_POINT_GRAPHICS, pipeline);
  CALL(vkCmdDraw)(c, 3, 1, 0, 0);
  CALL(vkCmdEndRendering)(c);
  everything(c);
  VkBufferImageCopy back = {.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1}, .imageExtent = {TARGET, TARGET, 1}};
  CALL(vkCmdCopyImageToBuffer)(c, target, VK_IMAGE_LAYOUT_GENERAL, buffer, 1, &back);
  everything(c);
  run(c);
  CALL(vkFreeCommandBuffers)(device, pool, 1, &c);
}

/* Submits until the log has a new line about the thread, or for seconds. Adds up nothing: each line has the
 * counts since the device was made. */
static void wait_for_log(off_t from, double seconds, unsigned *compiled, unsigned *bodies) {
  *compiled = *bodies = 0;
  for (int i = 0; i < seconds * 10; i++) {
    run(begin());
    fflush(stderr);
    char text[4096] = {0};
    const off_t size = lseek(log_file, 0, SEEK_END), at = size - from > 4095 ? size - 4095 : from;
    pread(log_file, text, sizeof text - 1, at);
    for (char *line = text; (line = strstr(line, "left to improve")); line++) {
      unsigned c, b, refused;
      if (sscanf(line, "left to improve for 3 s: %u were compiled once more, %u of them with two bodies, %u refused", &c, &b, &refused) != 3) continue;
      *compiled = c, *bodies = b;
      if (refused) failures++, printf("WRONG: Metal refused %u pipelines\n", refused);
      return;
    }
    usleep(100000);
  }
}

static void expect(const char *what, unsigned compiled, unsigned bodies, unsigned want_compiled, unsigned want_bodies, int differ) {
  const bool right = compiled == want_compiled && bodies == want_bodies && !differ;
  failures += !right;
  printf("%s %s: %u compiled later, %u with two bodies (expected %u, %u), %d pictures differ\n", right ? "ok   " : "WRONG", what, compiled, bodies, want_compiled, want_bodies, differ);
}

/* Draws with KINDS pipelines, or dispatches with as many, for a while, waits for the thread, and draws again. With border, last with a
 * custom border: those pictures are kept or compared. */
static void in_use(const char *what, bool special_first, bool depth, bool compute, int draws, unsigned want_compiled, unsigned want_bodies, unsigned char *border, bool keep) {
  const off_t from = lseek(log_file, 0, SEEK_END);
  open_device();
  void (*use)(VkPipeline) = compute ? dispatch : draw;
  if (special_first) use_sampler(1, true), use_sampler(1, false);
  unsigned char *first = malloc(KINDS * SIZE);
  VkPipeline pipelines[KINDS];
  int differ = 0;
  for (uint32_t k = 0; k < KINDS; k++) pipelines[k] = compute ? make_compute(k) : make_pipeline(k, depth);
  for (int i = 0; i < draws; i++)
    for (int k = 0; k < KINDS; k++) {
      use(pipelines[k]);
      if (i == 0) memcpy(first + k * SIZE, bytes, SIZE);
      differ += memcmp(first + k * SIZE, bytes, SIZE) != 0;
    }
  unsigned compiled, bodies;
  wait_for_log(from, want_compiled ? 60 : 8, &compiled, &bodies);
  for (int k = 0; k < KINDS && draws >= USES; k++) use(pipelines[k]), differ += memcmp(first + k * SIZE, bytes, SIZE) != 0;
  for (int k = 0; k < KINDS && border; k++) {
    if (k == 0) use_sampler(1, true);
    use(pipelines[k]);
    differ += memcmp(first + k * SIZE, bytes, SIZE) == 0;
    if (keep) memcpy(border + k * SIZE, bytes, SIZE);
    else differ += memcmp(border + k * SIZE, bytes, SIZE) != 0;
  }
  expect(what, compiled, bodies, want_compiled, want_bodies, differ);
  free(first);
  CHECK(CALL(vkDeviceWaitIdle)(device));
}

/* All of them reach the number of uses at once, so most have to wait. Recording a draw is a use, and what
 * was recorded never runs. */
static void queue_all(const VkPipeline *pipelines) {
  VkCommandBuffer c = begin();
  start_pass(c);
  for (int i = 0; i < USES; i++)
    for (int k = 0; k < DOOMED; k++) CALL(vkCmdBindPipeline)(c, VK_PIPELINE_BIND_POINT_GRAPHICS, pipelines[k]), CALL(vkCmdDraw)(c, 3, 1, 0, 0);
  CALL(vkCmdEndRendering)(c);
  CHECK(CALL(vkEndCommandBuffer)(c));
  CALL(vkFreeCommandBuffers)(device, pool, 1, &c);
}

int main(int argc, char **argv) {
  setenv("MESA_SHADER_CACHE_DISABLE", "true", 1);
  void *driver = argc > 1 ? dlopen(argv[1], RTLD_NOW) : NULL;
  get = driver ? (PFN_vkGetInstanceProcAddr)dlsym(driver, "vk_icdGetInstanceProcAddr") : NULL;
  if (!get) return fprintf(stderr, "usage: late <libvulkan_kosmickrisp.dylib>\n"), 64;
  setvbuf(stdout, NULL, _IOLBF, 0);
  char path[] = "/tmp/late-XXXXXX";
  log_file = mkstemp(path);
  unlink(path);
  dup2(log_file, 2);
  VkApplicationInfo app = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_3};
  VkInstanceCreateInfo info = {.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app};
  CHECK(CALL(vkCreateInstance)(&info, NULL, &instance));
  uint32_t one = 1;
  CHECK(CALL(vkEnumeratePhysicalDevices)(instance, &one, &physical));

  const char *debug = getenv("MESA_KK_DEBUG") ? getenv("MESA_KK_DEBUG") : "";
  const bool late = !strstr(debug, "no_late_pipelines"), specialized = !strstr(debug, "no_specialization"), two = !strstr(debug, "no_two_bodies"), direct = strstr(debug, "direct_two_bodies");
  const unsigned better = late && (specialized || (two && !direct)) ? KINDS : 0, bodies = late && two && (specialized || !direct) ? KINDS : 0;
  const unsigned whole = late && specialized ? KINDS : 0, whole_bodies = direct && two ? whole : 0;
  unsigned char *border = malloc(KINDS * SIZE);
  in_use("a custom border first", true, false, false, 100, whole, whole_bodies, border, true);
  in_use("in use", false, false, false, 100, better, bodies, border, false);
  in_use("writes depth", false, true, false, 100, 0, 0, NULL, false);
  in_use("few draws", false, false, false, 8, 0, 0, NULL, false);
  /* Compute pipelines are whole from the start, so there are only the two bodies to gain */
  const unsigned lean = late && two && !direct && !strstr(debug, "no_compute_bodies") ? KINDS : 0;
  in_use("compute, a custom border first", true, false, true, 100, 0, 0, border, true);
  in_use("compute in use", false, false, true, 100, lean, lean, border, false);
  in_use("few dispatches", false, false, true, 8, 0, 0, NULL, false);

  /* The driver keeps the shaders of these, so the thread still compiles all, and says when it is done */
  const off_t from = lseek(log_file, 0, SEEK_END);
  open_device();
  VkPipeline doomed[DOOMED];
  for (uint32_t k = 0; k < DOOMED; k++) doomed[k] = make_pipeline(KINDS + k, false);
  queue_all(doomed);
  for (int k = 0; k < DOOMED; k++) CALL(vkDestroyPipeline)(device, doomed[k], NULL);
  VkPipeline last = make_pipeline(0, false);
  for (int i = 0; i < USES; i++) draw(last);
  unsigned compiled, with_bodies;
  wait_for_log(from, better ? 60 : 4, &compiled, &with_bodies);
  const bool told = better ? compiled == DOOMED + 1 : compiled == 0;
  failures += !told;
  printf("%s destroyed while they wait: %u of %d compiled\n", told ? "ok   " : "WRONG", compiled, DOOMED + 1);
  /* A device that goes while they wait, without its pipelines being destroyed, as games do. Others than before,
   * or the thread has compiled them already. */
  for (uint32_t k = 0; k < DOOMED; k++) doomed[k] = make_pipeline(KINDS + DOOMED + k, false);
  VkPipeline waits = make_compute(KINDS);
  for (int i = 0; i < USES; i++) dispatch(waits);
  queue_all(doomed);
  CALL(vkDestroyDevice)(device, NULL);
  printf("ok    a device goes while they wait\n");
  printf("%d failures\n", failures);
  return failures != 0;
}
