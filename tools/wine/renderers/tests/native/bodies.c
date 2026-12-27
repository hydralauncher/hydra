/* Do the lean and the full body of a shader give the same with plain samplers?
 *
 *   bodies <libvulkan_kosmickrisp.dylib>
 *
 * KosmicKrisp's fragment and compute shaders have a body without the emulation of min/max reduction and custom
 * borders, which they take until the device has made a sampler that needs it. This draws the same with
 * plain samplers on two devices: one that never makes another kind, so it takes the lean body, and one
 * that makes one first and never uses it, so it takes the full one. Every bit has to be the same. It
 * covers 2D, array, cube, 3D and depth textures, implicit and explicit levels, bias, gradients,
 * offsets, gathers and comparisons, with six samplers, all in a fragment and in a compute shader. Both bodies
 * are there from the start only with MESA_KK_DEBUG=direct_two_bodies. The log has to say which device made such a
 * sampler, or the test would compare a body with itself. Ends with 0 if all is well. */
#include <dlfcn.h>
#include <fcntl.h>
#include <math.h>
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

enum { SIDE = 32, LEVELS = 6, LAYERS = 6, TARGET = 256, TARGETS = 4, SAMPLES = 20, SAMPLERS = 6, TEXTURES = 5,
  PICTURE = TARGET * TARGET * 16, UPLOAD = 8 * SIDE * SIDE * SIDE * 4, SIZE = PICTURE * TARGETS > UPLOAD ? PICTURE * TARGETS : UPLOAD };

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

static VkImage make_image(VkImageViewType kind, VkFormat format, uint32_t side, uint32_t levels, VkImageUsageFlags usage, VkImageView *view) {
  const VkImageAspectFlags aspect = format == VK_FORMAT_D32_SFLOAT ? VK_IMAGE_ASPECT_DEPTH_BIT : VK_IMAGE_ASPECT_COLOR_BIT;
  const bool deep = kind == VK_IMAGE_VIEW_TYPE_3D;
  const uint32_t layers = kind == VK_IMAGE_VIEW_TYPE_2D || deep ? 1 : LAYERS;
  VkImageCreateInfo info = {.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, .flags = kind == VK_IMAGE_VIEW_TYPE_CUBE ? VK_IMAGE_CREATE_CUBE_COMPATIBLE_BIT : 0, .imageType = deep ? VK_IMAGE_TYPE_3D : VK_IMAGE_TYPE_2D, .format = format,
    .extent = {side, side, deep ? side : 1}, .mipLevels = levels, .arrayLayers = layers, .samples = VK_SAMPLE_COUNT_1_BIT, .usage = usage};
  VkImage image;
  CHECK(CALL(vkCreateImage)(device, &info, NULL, &image));
  VkMemoryRequirements needs;
  CALL(vkGetImageMemoryRequirements)(device, image, &needs);
  CHECK(CALL(vkBindImageMemory)(device, image, allocate(needs, 0), 0));
  VkImageViewCreateInfo view_info = {.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, .image = image, .viewType = kind, .format = format, .subresourceRange = {aspect, 0, levels, 0, layers}};
  CHECK(CALL(vkCreateImageView)(device, &view_info, NULL, view));
  VkCommandBuffer c = begin();
  VkImageMemoryBarrier2 first = {.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2, .dstStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT, .newLayout = VK_IMAGE_LAYOUT_GENERAL, .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
    .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED, .image = image, .subresourceRange = view_info.subresourceRange};
  VkDependencyInfo to = {.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .imageMemoryBarrierCount = 1, .pImageMemoryBarriers = &first};
  CALL(vkCmdPipelineBarrier2)(c, &to);
  run(c);
  return image;
}

static VkSampler make_sampler(int i) {
  static const VkSamplerAddressMode modes[] = {VK_SAMPLER_ADDRESS_MODE_REPEAT, VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE, VK_SAMPLER_ADDRESS_MODE_MIRRORED_REPEAT, VK_SAMPLER_ADDRESS_MODE_REPEAT, VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER,
    VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER, VK_SAMPLER_ADDRESS_MODE_REPEAT, VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER};
  /* 6 compares, 7 is the one that needs the emulation */
  VkSamplerCustomBorderColorCreateInfoEXT color = {.sType = VK_STRUCTURE_TYPE_SAMPLER_CUSTOM_BORDER_COLOR_CREATE_INFO_EXT, .customBorderColor = {.float32 = {1, 0, 1, 1}}, .format = VK_FORMAT_R8G8B8A8_UNORM};
  const VkFilter filter = i == 1 ? VK_FILTER_NEAREST : VK_FILTER_LINEAR;
  VkSamplerCreateInfo info = {.sType = VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO, .pNext = i == 7 ? &color : NULL, .magFilter = filter, .minFilter = filter, .mipmapMode = i == 1 ? VK_SAMPLER_MIPMAP_MODE_NEAREST : VK_SAMPLER_MIPMAP_MODE_LINEAR,
    .addressModeU = modes[i], .addressModeV = modes[i], .addressModeW = modes[i], .mipLodBias = i == 3 ? 0.7f : 0, .anisotropyEnable = i == 2, .maxAnisotropy = i == 2 ? 8 : 1, .compareEnable = i == 6, .compareOp = VK_COMPARE_OP_LESS,
    .minLod = i == 5 ? 0.5f : 0, .maxLod = i == 5 ? 2.5f : VK_LOD_CLAMP_NONE,
    .borderColor = i == 7 ? VK_BORDER_COLOR_FLOAT_CUSTOM_EXT : i == 5 ? VK_BORDER_COLOR_FLOAT_OPAQUE_WHITE : VK_BORDER_COLOR_FLOAT_TRANSPARENT_BLACK};
  VkSampler made;
  CHECK(CALL(vkCreateSampler)(device, &info, NULL, &made));
  return made;
}

static VkPipelineShaderStageCreateInfo stage(VkShaderStageFlagBits bit, const uint32_t *code, size_t size) {
  VkShaderModuleCreateInfo info = {.sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, .codeSize = size, .pCode = code};
  VkPipelineShaderStageCreateInfo made = {.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, .stage = bit, .pName = "main"};
  CHECK(CALL(vkCreateShaderModule)(device, &info, NULL, &made.module));
  return made;
}

/* Everything on a device of its own; results: a picture for each sampler and sample */
static void draw_all(bool special, float *results) {
  float priority = 1;
  VkDeviceQueueCreateInfo queue_info = {.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueCount = 1, .pQueuePriorities = &priority};
  VkPhysicalDeviceCustomBorderColorFeaturesEXT borders = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_CUSTOM_BORDER_COLOR_FEATURES_EXT, .customBorderColors = VK_TRUE, .customBorderColorWithoutFormat = VK_TRUE};
  VkPhysicalDeviceVulkan13Features f13 = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES, .pNext = &borders, .synchronization2 = VK_TRUE, .dynamicRendering = VK_TRUE};
  VkPhysicalDeviceVulkan12Features f12 = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_FEATURES, .pNext = &f13, .samplerFilterMinmax = VK_TRUE};
  VkPhysicalDeviceFeatures2 features = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, .pNext = &f12, .features = {.shaderSampledImageArrayDynamicIndexing = VK_TRUE, .samplerAnisotropy = VK_TRUE}};
  const char *extension = "VK_EXT_custom_border_color";
  VkDeviceCreateInfo device_info = {.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .pNext = &features, .queueCreateInfoCount = 1, .pQueueCreateInfos = &queue_info, .enabledExtensionCount = 1, .ppEnabledExtensionNames = &extension};
  CHECK(CALL(vkCreateDevice)(physical, &device_info, NULL, &device));
  CALL(vkGetDeviceQueue)(device, 0, 0, &queue);
  VkCommandPoolCreateInfo pool_info = {.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO};
  CHECK(CALL(vkCreateCommandPool)(device, &pool_info, NULL, &pool));
  if (special) make_sampler(7);

  VkBufferCreateInfo buffer_info = {.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = SIZE, .usage = VK_BUFFER_USAGE_TRANSFER_SRC_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT | VK_BUFFER_USAGE_STORAGE_BUFFER_BIT};
  VkBuffer buffer;
  CHECK(CALL(vkCreateBuffer)(device, &buffer_info, NULL, &buffer));
  VkMemoryRequirements needs;
  CALL(vkGetBufferMemoryRequirements)(device, buffer, &needs);
  VkDeviceMemory memory = allocate(needs, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT);
  CHECK(CALL(vkBindBufferMemory)(device, buffer, memory, 0));
  unsigned char *bytes;
  CHECK(CALL(vkMapMemory)(device, memory, 0, VK_WHOLE_SIZE, 0, (void **)&bytes));

  static const VkImageViewType kinds[TEXTURES] = {VK_IMAGE_VIEW_TYPE_2D, VK_IMAGE_VIEW_TYPE_2D_ARRAY, VK_IMAGE_VIEW_TYPE_CUBE, VK_IMAGE_VIEW_TYPE_3D, VK_IMAGE_VIEW_TYPE_2D};
  VkImageView views[TEXTURES], target_views[TARGETS];
  uint32_t random = 1;
  for (int t = 0; t < TEXTURES; t++) {
    const bool depth = t == TEXTURES - 1, deep = kinds[t] == VK_IMAGE_VIEW_TYPE_3D;
    const uint32_t layers = kinds[t] == VK_IMAGE_VIEW_TYPE_2D || deep ? 1 : LAYERS;
    VkImage image = make_image(kinds[t], depth ? VK_FORMAT_D32_SFLOAT : VK_FORMAT_R8G8B8A8_UNORM, SIDE, LEVELS, VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT, &views[t]);
    VkBufferImageCopy copies[LEVELS];
    VkDeviceSize at = 0;
    for (uint32_t level = 0; level < LEVELS; level++) {
      const uint32_t side = SIDE >> level, texels = side * side * (deep ? side : layers);
      copies[level] = (VkBufferImageCopy){.bufferOffset = at, .imageSubresource = {depth ? VK_IMAGE_ASPECT_DEPTH_BIT : VK_IMAGE_ASPECT_COLOR_BIT, level, 0, layers}, .imageExtent = {side, side, deep ? side : 1}};
      for (uint32_t i = 0; i < texels; i++, at += 4) {
        random = random * 1664525 + 1013904223;
        const float value = (float)(random >> 8) / 16777216.0f;
        if (depth) memcpy(bytes + at, &value, 4);
        else memcpy(bytes + at, &random, 4);
      }
    }
    VkCommandBuffer c = begin();
    CALL(vkCmdCopyBufferToImage)(c, buffer, image, VK_IMAGE_LAYOUT_GENERAL, LEVELS, copies);
    everything(c);
    run(c);
  }
  VkImage targets[TARGETS];
  for (int i = 0; i < TARGETS; i++) targets[i] = make_image(VK_IMAGE_VIEW_TYPE_2D, VK_FORMAT_R32G32B32A32_SFLOAT, TARGET, 1, VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT, &target_views[i]);

  VkDescriptorSetLayoutBinding bindings[TEXTURES + 3];
  for (uint32_t i = 0; i < TEXTURES + 2; i++) bindings[i] = (VkDescriptorSetLayoutBinding){i, i < TEXTURES ? VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE : VK_DESCRIPTOR_TYPE_SAMPLER, i == TEXTURES ? SAMPLERS : 1, VK_SHADER_STAGE_ALL, NULL};
  bindings[TEXTURES + 2] = (VkDescriptorSetLayoutBinding){TEXTURES + 2, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, VK_SHADER_STAGE_ALL, NULL};
  VkDescriptorSetLayoutCreateInfo set_info = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, .bindingCount = TEXTURES + 3, .pBindings = bindings};
  VkDescriptorSetLayout set_layout;
  CHECK(CALL(vkCreateDescriptorSetLayout)(device, &set_info, NULL, &set_layout));
  VkPushConstantRange range = {VK_SHADER_STAGE_ALL, 0, 8};
  VkPipelineLayoutCreateInfo layout_info = {.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, .setLayoutCount = 1, .pSetLayouts = &set_layout, .pushConstantRangeCount = 1, .pPushConstantRanges = &range};
  VkPipelineLayout layout;
  CHECK(CALL(vkCreatePipelineLayout)(device, &layout_info, NULL, &layout));
  VkDescriptorPoolSize sizes[] = {{VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, TEXTURES}, {VK_DESCRIPTOR_TYPE_SAMPLER, SAMPLERS + 1}, {VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1}};
  VkDescriptorPoolCreateInfo sets_info = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, .maxSets = 1, .poolSizeCount = 3, .pPoolSizes = sizes};
  VkDescriptorPool sets;
  CHECK(CALL(vkCreateDescriptorPool)(device, &sets_info, NULL, &sets));
  VkDescriptorSetAllocateInfo set_allocate = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, .descriptorPool = sets, .descriptorSetCount = 1, .pSetLayouts = &set_layout};
  VkDescriptorSet set;
  CHECK(CALL(vkAllocateDescriptorSets)(device, &set_allocate, &set));
  VkDescriptorImageInfo infos[TEXTURES + SAMPLERS + 1] = {0};
  for (int i = 0; i < TEXTURES + SAMPLERS + 1; i++) {
    if (i < TEXTURES) infos[i] = (VkDescriptorImageInfo){.imageView = views[i], .imageLayout = VK_IMAGE_LAYOUT_GENERAL};
    else infos[i].sampler = make_sampler(i - TEXTURES);
  }
  VkWriteDescriptorSet writes[TEXTURES + 3];
  for (uint32_t i = 0; i < TEXTURES + 2; i++)
    writes[i] = (VkWriteDescriptorSet){.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = set, .dstBinding = i, .descriptorCount = bindings[i].descriptorCount, .descriptorType = bindings[i].descriptorType, .pImageInfo = &infos[i <= TEXTURES ? i : TEXTURES + SAMPLERS]};
  VkDescriptorBufferInfo whole = {buffer, 0, VK_WHOLE_SIZE};
  writes[TEXTURES + 2] = (VkWriteDescriptorSet){.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = set, .dstBinding = TEXTURES + 2, .descriptorCount = 1, .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, .pBufferInfo = &whole};
  CALL(vkUpdateDescriptorSets)(device, TEXTURES + 3, writes, 0, NULL);

  VkPipelineShaderStageCreateInfo stages[] = {stage(VK_SHADER_STAGE_VERTEX_BIT, spirv_bodies_vert, sizeof spirv_bodies_vert), stage(VK_SHADER_STAGE_FRAGMENT_BIT, spirv_bodies_frag, sizeof spirv_bodies_frag)};
  VkPipelineVertexInputStateCreateInfo input = {.sType = VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO};
  VkPipelineInputAssemblyStateCreateInfo assembly = {.sType = VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO, .topology = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST};
  VkViewport viewport = {0, 0, TARGET, TARGET, 0, 1};
  VkRect2D scissor = {{0, 0}, {TARGET, TARGET}};
  VkPipelineViewportStateCreateInfo view = {.sType = VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO, .viewportCount = 1, .pViewports = &viewport, .scissorCount = 1, .pScissors = &scissor};
  VkPipelineRasterizationStateCreateInfo raster = {.sType = VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO, .lineWidth = 1};
  VkPipelineMultisampleStateCreateInfo samples = {.sType = VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO, .rasterizationSamples = VK_SAMPLE_COUNT_1_BIT};
  VkPipelineColorBlendAttachmentState attachments[TARGETS];
  VkFormat formats[TARGETS];
  for (int i = 0; i < TARGETS; i++) attachments[i] = (VkPipelineColorBlendAttachmentState){.colorWriteMask = 15}, formats[i] = VK_FORMAT_R32G32B32A32_SFLOAT;
  VkPipelineColorBlendStateCreateInfo blend = {.sType = VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO, .attachmentCount = TARGETS, .pAttachments = attachments};
  VkPipelineRenderingCreateInfo rendering = {.sType = VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO, .colorAttachmentCount = TARGETS, .pColorAttachmentFormats = formats};
  VkGraphicsPipelineCreateInfo info = {.sType = VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO, .pNext = &rendering, .stageCount = 2, .pStages = stages, .pVertexInputState = &input, .pInputAssemblyState = &assembly,
    .pViewportState = &view, .pRasterizationState = &raster, .pMultisampleState = &samples, .pColorBlendState = &blend, .layout = layout};
  VkPipeline pipeline, compute;
  CHECK(CALL(vkCreateGraphicsPipelines)(device, VK_NULL_HANDLE, 1, &info, NULL, &pipeline));
  VkComputePipelineCreateInfo compute_info = {.sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO, .stage = stage(VK_SHADER_STAGE_COMPUTE_BIT, spirv_bodies_comp, sizeof spirv_bodies_comp), .layout = layout};
  CHECK(CALL(vkCreateComputePipelines)(device, VK_NULL_HANDLE, 1, &compute_info, NULL, &compute));

  for (uint32_t which = 0; which < SAMPLERS; which++)
    for (uint32_t first = 0; first < SAMPLES; first += TARGETS) {
      const uint32_t push[2] = {first, which};
      VkCommandBuffer c = begin();
      VkRenderingAttachmentInfo colors[TARGETS];
      for (int i = 0; i < TARGETS; i++) colors[i] = (VkRenderingAttachmentInfo){.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, .imageView = target_views[i], .imageLayout = VK_IMAGE_LAYOUT_GENERAL, .loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR, .storeOp = VK_ATTACHMENT_STORE_OP_STORE};
      VkRenderingInfo pass = {.sType = VK_STRUCTURE_TYPE_RENDERING_INFO, .renderArea = scissor, .layerCount = 1, .colorAttachmentCount = TARGETS, .pColorAttachments = colors};
      CALL(vkCmdBeginRendering)(c, &pass);
      CALL(vkCmdBindPipeline)(c, VK_PIPELINE_BIND_POINT_GRAPHICS, pipeline);
      CALL(vkCmdBindDescriptorSets)(c, VK_PIPELINE_BIND_POINT_GRAPHICS, layout, 0, 1, &set, 0, NULL);
      CALL(vkCmdPushConstants)(c, layout, VK_SHADER_STAGE_ALL, 0, sizeof push, push);
      CALL(vkCmdDraw)(c, 3, 1, 0, 0);
      CALL(vkCmdEndRendering)(c);
      everything(c);
      for (int i = 0; i < TARGETS; i++) {
        VkBufferImageCopy back = {.bufferOffset = (VkDeviceSize)i * PICTURE, .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1}, .imageExtent = {TARGET, TARGET, 1}};
        CALL(vkCmdCopyImageToBuffer)(c, targets[i], VK_IMAGE_LAYOUT_GENERAL, buffer, 1, &back);
      }
      everything(c);
      run(c);
      memcpy((char *)results + (size_t)(which * SAMPLES + first) * PICTURE, bytes, (size_t)PICTURE * TARGETS);

      c = begin();
      CALL(vkCmdBindPipeline)(c, VK_PIPELINE_BIND_POINT_COMPUTE, compute);
      CALL(vkCmdBindDescriptorSets)(c, VK_PIPELINE_BIND_POINT_COMPUTE, layout, 0, 1, &set, 0, NULL);
      CALL(vkCmdPushConstants)(c, layout, VK_SHADER_STAGE_ALL, 0, sizeof push, push);
      CALL(vkCmdDispatch)(c, TARGET / 8, TARGET / 8, 1);
      everything(c);
      run(c);
      memcpy((char *)results + (size_t)((SAMPLERS + which) * SAMPLES + first) * PICTURE, bytes, (size_t)PICTURE * TARGETS);
    }
  CHECK(CALL(vkDeviceWaitIdle)(device));
}

int main(int argc, char **argv) {
  /* One shader for all draws, from its text: no cache on the disk */
  setenv("MESA_SHADER_CACHE_DISABLE", "true", 1);
  void *driver = argc > 1 ? dlopen(argv[1], RTLD_NOW) : NULL;
  get = driver ? (PFN_vkGetInstanceProcAddr)dlsym(driver, "vk_icdGetInstanceProcAddr") : NULL;
  if (!get) return fprintf(stderr, "usage: bodies <libvulkan_kosmickrisp.dylib>\n"), 64;
  char path[] = "/tmp/bodies-XXXXXX";
  const int log_file = mkstemp(path);
  unlink(path);
  dup2(log_file, 2);
  VkApplicationInfo app = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_3};
  VkInstanceCreateInfo info = {.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app};
  CHECK(CALL(vkCreateInstance)(&info, NULL, &instance));
  uint32_t one = 1;
  CHECK(CALL(vkEnumeratePhysicalDevices)(instance, &one, &physical));

  const size_t size = (size_t)2 * SAMPLERS * SAMPLES * PICTURE;
  float *lean = malloc(size), *full = malloc(size);
  bool told[2];
  for (int special = 0; special < 2; special++) {
    draw_all(special, special ? full : lean);
    fflush(stderr);
    char text[65536] = {0};
    pread(log_file, text, sizeof text - 1, 0);
    told[special] = strstr(text, "The first sampler with a min/max filter") != NULL;
  }
  int failures = 0;
  if (told[0] || !told[1]) failures++, printf("WRONG: the word was set %s\n", told[0] ? "without such a sampler" : "never");
  uint64_t differ = 0, flat = 0;
  float most = 0;
  for (int s = 0; s < 2 * SAMPLERS * SAMPLES; s++) {
    const float *a = lean + (size_t)s * PICTURE / 4, *b = full + (size_t)s * PICTURE / 4;
    int wrong = 0;
    bool varies = false;
    for (int i = 0; i < PICTURE / 4; i++) {
      varies |= a[i] != a[i % 4];
      if (!memcmp(&a[i], &b[i], 4)) continue;
      wrong++;
      if (!(fabsf(a[i] - b[i]) <= most)) most = fabsf(a[i] - b[i]);
    }
    flat += !varies;
    if (wrong) printf("%s, sampler %d, sample %d: %d of %d values differ\n", s < SAMPLERS * SAMPLES ? "fragment" : "compute", s / SAMPLES % SAMPLERS, s % SAMPLES, wrong, PICTURE / 4);
    differ += (uint64_t)wrong;
  }
  printf("%llu of %zu values differ, by at most %g; %llu of %d pictures are of one color\n", (unsigned long long)differ, size / 4, (double)most, (unsigned long long)flat, 2 * SAMPLERS * SAMPLES);
  if (flat) failures++, printf("WRONG: a picture of one color proves nothing\n");
  return failures || differ;
}
