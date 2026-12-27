/* Does a sample with implicit derivatives take the right mip level when its sampler differs from
 * pixel to pixel inside one 2x2 quad, one of them plain and one emulated by the driver?
 *
 *   quadsplit <libvulkan_kosmickrisp.dylib>
 *
 * A texture whose mip levels each have their own colour is drawn at a scale that asks for one
 * level exactly. The sampler is picked for each pixel by a pattern: all plain, all special, by
 * column, by row, chequered. Every pixel has to show the colour of that level, whatever the
 * pattern. The special sampler is one with min reduction or one with a custom border colour.
 * The view is 2D, a 2D array, a cube (on an X and on a Y face) or a depth texture read through a
 * comparing sampler; the samplers have no LOD bias or a bias of one level; the index is marked
 * non-uniform, not marked, or not marked and taken out of a loop that pixels leave at different
 * turns. A shader with an unmarked index that differs is not a valid one, but games have them.
 * Ends with 0 if every case is right. */
#include <dlfcn.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan.h>
#include "quadsplit.h"

enum { SIDE = 64, LEVELS = 7, TARGET = 16, PATTERNS = 5, SIZE = 1 << 20, KINDS = 5, FORMS = 3 };

static PFN_vkGetInstanceProcAddr get;
static VkInstance instance;
static VkDevice device;
static VkQueue queue;
static VkCommandPool pool;
static int failures;

#define CALL(name) ((PFN_##name)get(instance, #name))
#define CHECK(x) do { VkResult r_ = (x); if (r_ != VK_SUCCESS) { fprintf(stderr, "%s: %d\n", #x, r_); exit(2); } } while (0)

static unsigned char level_red(int level) { return (unsigned char)(20 + 30 * level); }

static VkPipelineShaderStageCreateInfo stage(VkShaderStageFlagBits bit, const uint32_t *code, size_t size) {
  VkShaderModuleCreateInfo info = {.sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, .codeSize = size, .pCode = code};
  VkPipelineShaderStageCreateInfo made = {.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, .stage = bit, .pName = "main"};
  CHECK(CALL(vkCreateShaderModule)(device, &info, NULL, &made.module));
  return made;
}

static float level_depth(int level) { return 0.1f + 0.1f * (float)level; }

static VkPipeline make_pipeline(VkPipelineLayout layout, const uint32_t *fragment, size_t size) {
  VkPipelineShaderStageCreateInfo stages[] = {stage(VK_SHADER_STAGE_VERTEX_BIT, spirv_quad_vert, sizeof spirv_quad_vert), stage(VK_SHADER_STAGE_FRAGMENT_BIT, fragment, size)};
  VkPipelineVertexInputStateCreateInfo input = {.sType = VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO};
  VkPipelineInputAssemblyStateCreateInfo assembly = {.sType = VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO, .topology = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST};
  VkViewport viewport = {0, 0, TARGET, TARGET, 0, 1};
  VkRect2D scissor = {{0, 0}, {TARGET, TARGET}};
  VkPipelineViewportStateCreateInfo view = {.sType = VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO, .viewportCount = 1, .pViewports = &viewport, .scissorCount = 1, .pScissors = &scissor};
  VkPipelineRasterizationStateCreateInfo raster = {.sType = VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO, .lineWidth = 1};
  VkPipelineMultisampleStateCreateInfo samples = {.sType = VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO, .rasterizationSamples = VK_SAMPLE_COUNT_1_BIT};
  VkPipelineColorBlendAttachmentState attachment = {.colorWriteMask = 15};
  VkPipelineColorBlendStateCreateInfo blend = {.sType = VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO, .attachmentCount = 1, .pAttachments = &attachment};
  VkFormat format = VK_FORMAT_R8G8B8A8_UNORM;
  VkPipelineRenderingCreateInfo rendering = {.sType = VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO, .colorAttachmentCount = 1, .pColorAttachmentFormats = &format};
  VkGraphicsPipelineCreateInfo info = {.sType = VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO, .pNext = &rendering, .stageCount = 2, .pStages = stages, .pVertexInputState = &input, .pInputAssemblyState = &assembly,
    .pViewportState = &view, .pRasterizationState = &raster, .pMultisampleState = &samples, .pColorBlendState = &blend, .layout = layout};
  VkPipeline made;
  CHECK(CALL(vkCreateGraphicsPipelines)(device, VK_NULL_HANDLE, 1, &info, NULL, &made));
  return made;
}

static VkCommandBuffer begin(void) {
  VkCommandBufferAllocateInfo allocate = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pool, .commandBufferCount = 1};
  VkCommandBufferBeginInfo info = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT};
  VkCommandBuffer c;
  CHECK(CALL(vkAllocateCommandBuffers)(device, &allocate, &c));
  CHECK(CALL(vkBeginCommandBuffer)(c, &info));
  return c;
}

static void run(VkCommandBuffer c) {
  CHECK(CALL(vkEndCommandBuffer)(c));
  VkSubmitInfo info = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &c};
  CHECK(CALL(vkQueueSubmit)(queue, 1, &info, VK_NULL_HANDLE));
  CHECK(CALL(vkQueueWaitIdle)(queue));
  CHECK(CALL(vkResetCommandPool)(device, pool, VK_COMMAND_POOL_RESET_RELEASE_RESOURCES_BIT));
}

static void everything(VkCommandBuffer c) {
  VkMemoryBarrier2 all = {.sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER_2, .srcStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT, .srcAccessMask = VK_ACCESS_2_MEMORY_WRITE_BIT,
    .dstStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT | VK_PIPELINE_STAGE_2_HOST_BIT, .dstAccessMask = VK_ACCESS_2_MEMORY_READ_BIT | VK_ACCESS_2_MEMORY_WRITE_BIT};
  VkDependencyInfo info = {.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .memoryBarrierCount = 1, .pMemoryBarriers = &all};
  CALL(vkCmdPipelineBarrier2)(c, &info);
}

static VkImage make_image(uint32_t side, uint32_t levels, uint32_t layers, VkImageViewType kind, VkFormat format, VkImageUsageFlags usage, VkImageView *view) {
  const VkImageAspectFlags aspect = format == VK_FORMAT_D32_SFLOAT ? VK_IMAGE_ASPECT_DEPTH_BIT : VK_IMAGE_ASPECT_COLOR_BIT;
  VkImageCreateInfo info = {.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, .flags = kind == VK_IMAGE_VIEW_TYPE_CUBE ? VK_IMAGE_CREATE_CUBE_COMPATIBLE_BIT : 0, .imageType = VK_IMAGE_TYPE_2D, .format = format,
    .extent = {side, side, 1}, .mipLevels = levels, .arrayLayers = layers, .samples = VK_SAMPLE_COUNT_1_BIT, .usage = usage};
  VkImage image;
  CHECK(CALL(vkCreateImage)(device, &info, NULL, &image));
  VkMemoryRequirements needs;
  CALL(vkGetImageMemoryRequirements)(device, image, &needs);
  VkMemoryAllocateInfo allocate = {.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .allocationSize = needs.size, .memoryTypeIndex = (uint32_t)__builtin_ctz(needs.memoryTypeBits)};
  VkDeviceMemory memory;
  CHECK(CALL(vkAllocateMemory)(device, &allocate, NULL, &memory));
  CHECK(CALL(vkBindImageMemory)(device, image, memory, 0));
  VkImageViewCreateInfo view_info = {.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, .image = image, .viewType = kind, .format = format, .subresourceRange = {aspect, 0, levels, 0, layers}};
  CHECK(CALL(vkCreateImageView)(device, &view_info, NULL, view));
  return image;
}

static void to_general(VkCommandBuffer c, VkImage image, VkImageAspectFlags aspect) {
  VkImageMemoryBarrier2 first = {.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2, .dstStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT, .newLayout = VK_IMAGE_LAYOUT_GENERAL, .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
    .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED, .image = image, .subresourceRange = {aspect, 0, VK_REMAINING_MIP_LEVELS, 0, VK_REMAINING_ARRAY_LAYERS}};
  VkDependencyInfo info = {.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .imageMemoryBarrierCount = 1, .pImageMemoryBarriers = &first};
  CALL(vkCmdPipelineBarrier2)(c, &info);
}

/* special: 0 plain, 1 min reduction, 2 custom border colour */
static VkSampler make_sampler(int special, float bias, bool compare) {
  VkSamplerReductionModeCreateInfo reduction = {.sType = VK_STRUCTURE_TYPE_SAMPLER_REDUCTION_MODE_CREATE_INFO, .reductionMode = VK_SAMPLER_REDUCTION_MODE_MIN};
  VkSamplerCustomBorderColorCreateInfoEXT border = {.sType = VK_STRUCTURE_TYPE_SAMPLER_CUSTOM_BORDER_COLOR_CREATE_INFO_EXT, .customBorderColor = {.float32 = {0, 0, 1, 1}},
    .format = compare ? VK_FORMAT_D32_SFLOAT : VK_FORMAT_R8G8B8A8_UNORM};
  const VkSamplerAddressMode mode = special == 2 ? VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER : VK_SAMPLER_ADDRESS_MODE_REPEAT;
  /* With a bias the pixels at the edge are not at texel centres, and a linear filter would mix the
   * border in: the border sampler reads the nearest texel, which is never the border here */
  const VkFilter filter = special == 2 ? VK_FILTER_NEAREST : VK_FILTER_LINEAR;
  VkSamplerCreateInfo info = {.sType = VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO, .pNext = special == 1 ? (void *)&reduction : special == 2 ? (void *)&border : NULL,
    .magFilter = filter, .minFilter = filter, .mipmapMode = VK_SAMPLER_MIPMAP_MODE_NEAREST, .addressModeU = mode, .addressModeV = mode, .addressModeW = mode, .mipLodBias = bias,
    .compareEnable = compare, .compareOp = VK_COMPARE_OP_LESS_OR_EQUAL, .maxLod = VK_LOD_CLAMP_NONE, .borderColor = special == 2 ? VK_BORDER_COLOR_FLOAT_CUSTOM_EXT : VK_BORDER_COLOR_FLOAT_TRANSPARENT_BLACK};
  VkSampler made;
  CHECK(CALL(vkCreateSampler)(device, &info, NULL, &made));
  return made;
}

int main(int argc, char **argv) {
  void *driver = argc > 1 ? dlopen(argv[1], RTLD_NOW) : NULL;
  get = driver ? (PFN_vkGetInstanceProcAddr)dlsym(driver, "vk_icdGetInstanceProcAddr") : NULL;
  if (!get) return fprintf(stderr, "usage: quadsplit <libvulkan_kosmickrisp.dylib>\n"), 64;

  VkApplicationInfo app = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_3};
  VkInstanceCreateInfo instance_info = {.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app};
  CHECK(CALL(vkCreateInstance)(&instance_info, NULL, &instance));
  uint32_t one = 1;
  VkPhysicalDevice physical;
  CHECK(CALL(vkEnumeratePhysicalDevices)(instance, &one, &physical));
  float priority = 1;
  VkDeviceQueueCreateInfo queue_info = {.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueCount = 1, .pQueuePriorities = &priority};
  VkPhysicalDeviceCustomBorderColorFeaturesEXT borders = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_CUSTOM_BORDER_COLOR_FEATURES_EXT, .customBorderColors = VK_TRUE, .customBorderColorWithoutFormat = VK_TRUE};
  VkPhysicalDeviceVulkan13Features f13 = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES, .pNext = &borders, .synchronization2 = VK_TRUE, .dynamicRendering = VK_TRUE};
  VkPhysicalDeviceVulkan12Features f12 = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_FEATURES, .pNext = &f13, .samplerFilterMinmax = VK_TRUE, .descriptorIndexing = VK_TRUE,
    .shaderSampledImageArrayNonUniformIndexing = VK_TRUE, .runtimeDescriptorArray = VK_TRUE};
  VkPhysicalDeviceFeatures2 features = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, .pNext = &f12, .features = {.shaderSampledImageArrayDynamicIndexing = VK_TRUE, .imageCubeArray = VK_FALSE}};
  const char *extension = "VK_EXT_custom_border_color";
  VkDeviceCreateInfo device_info = {.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .pNext = &features, .queueCreateInfoCount = 1, .pQueueCreateInfos = &queue_info, .enabledExtensionCount = 1, .ppEnabledExtensionNames = &extension};
  CHECK(CALL(vkCreateDevice)(physical, &device_info, NULL, &device));
  CALL(vkGetDeviceQueue)(device, 0, 0, &queue);
  VkCommandPoolCreateInfo pool_info = {.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO};
  CHECK(CALL(vkCreateCommandPool)(device, &pool_info, NULL, &pool));

  VkBufferCreateInfo buffer_info = {.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = SIZE, .usage = VK_BUFFER_USAGE_TRANSFER_SRC_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT};
  VkBuffer buffer;
  CHECK(CALL(vkCreateBuffer)(device, &buffer_info, NULL, &buffer));
  VkMemoryRequirements needs;
  CALL(vkGetBufferMemoryRequirements)(device, buffer, &needs);
  VkPhysicalDeviceMemoryProperties types;
  CALL(vkGetPhysicalDeviceMemoryProperties)(physical, &types);
  const VkMemoryPropertyFlags wanted = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
  uint32_t type = 0;
  while (type < types.memoryTypeCount && !((needs.memoryTypeBits >> type & 1) && (types.memoryTypes[type].propertyFlags & wanted) == wanted)) type++;
  VkMemoryAllocateInfo memory_info = {.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .allocationSize = needs.size, .memoryTypeIndex = type};
  VkDeviceMemory memory;
  unsigned char *bytes;
  CHECK(CALL(vkAllocateMemory)(device, &memory_info, NULL, &memory));
  CHECK(CALL(vkBindBufferMemory)(device, buffer, memory, 0));
  CHECK(CALL(vkMapMemory)(device, memory, 0, VK_WHOLE_SIZE, 0, (void **)&bytes));

  /* The textures: every level one colour, red tells the level; in the depth texture the depth does */
  enum { FLAT, ARRAY, CUBE, DEPTH, TEXTURES };
  static const struct { uint32_t layers; VkImageViewType kind; VkFormat format; } textures[TEXTURES] = {
    [FLAT] = {1, VK_IMAGE_VIEW_TYPE_2D, VK_FORMAT_R8G8B8A8_UNORM}, [ARRAY] = {2, VK_IMAGE_VIEW_TYPE_2D_ARRAY, VK_FORMAT_R8G8B8A8_UNORM},
    [CUBE] = {6, VK_IMAGE_VIEW_TYPE_CUBE, VK_FORMAT_R8G8B8A8_UNORM}, [DEPTH] = {1, VK_IMAGE_VIEW_TYPE_2D, VK_FORMAT_D32_SFLOAT}};
  VkImageView views[TEXTURES], target_view;
  VkImage target = make_image(TARGET, 1, 1, VK_IMAGE_VIEW_TYPE_2D, VK_FORMAT_R8G8B8A8_UNORM, VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT, &target_view);
  VkCommandBuffer c = begin();
  to_general(c, target, VK_IMAGE_ASPECT_COLOR_BIT);
  run(c);
  for (int t = 0; t < TEXTURES; t++) {
    const bool depth = t == DEPTH;
    const VkImageAspectFlags aspect = depth ? VK_IMAGE_ASPECT_DEPTH_BIT : VK_IMAGE_ASPECT_COLOR_BIT;
    VkImage picture = make_image(SIDE, LEVELS, textures[t].layers, textures[t].kind, textures[t].format, VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT, &views[t]);
    VkBufferImageCopy copies[LEVELS];
    size_t at = 0;
    for (int level = 0; level < LEVELS; level++) {
      const uint32_t side = SIDE >> level;
      copies[level] = (VkBufferImageCopy){.bufferOffset = at, .imageSubresource = {aspect, (uint32_t)level, 0, textures[t].layers}, .imageExtent = {side, side, 1}};
      for (uint32_t i = 0; i < side * side * textures[t].layers; i++, at += 4) {
        const float value = level_depth(level);
        if (depth) memcpy(bytes + at, &value, 4);
        else bytes[at] = level_red(level), bytes[at + 1] = 200, bytes[at + 2] = 0, bytes[at + 3] = 255;
      }
    }
    c = begin();
    to_general(c, picture, aspect);
    CALL(vkCmdCopyBufferToImage)(c, buffer, picture, VK_IMAGE_LAYOUT_GENERAL, LEVELS, copies);
    everything(c);
    run(c);
  }

  VkDescriptorSetLayoutBinding bindings[] = {{0, VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, 1, VK_SHADER_STAGE_FRAGMENT_BIT, NULL}, {1, VK_DESCRIPTOR_TYPE_SAMPLER, 2, VK_SHADER_STAGE_FRAGMENT_BIT, NULL}};
  VkDescriptorSetLayoutCreateInfo set_info = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, .bindingCount = 2, .pBindings = bindings};
  VkDescriptorSetLayout set_layout;
  CHECK(CALL(vkCreateDescriptorSetLayout)(device, &set_info, NULL, &set_layout));
  VkPushConstantRange range = {VK_SHADER_STAGE_ALL, 0, 12};
  VkPipelineLayoutCreateInfo layout_info = {.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, .setLayoutCount = 1, .pSetLayouts = &set_layout, .pushConstantRangeCount = 1, .pPushConstantRanges = &range};
  VkPipelineLayout layout;
  CHECK(CALL(vkCreatePipelineLayout)(device, &layout_info, NULL, &layout));
  /* A set for each texture, special sampler and bias */
  enum { SETS = TEXTURES * 2 * 2 };
  VkDescriptorPoolSize sizes[] = {{VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, SETS}, {VK_DESCRIPTOR_TYPE_SAMPLER, 2 * SETS}};
  VkDescriptorPoolCreateInfo sets_info = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, .maxSets = SETS, .poolSizeCount = 2, .pPoolSizes = sizes};
  VkDescriptorPool sets;
  CHECK(CALL(vkCreateDescriptorPool)(device, &sets_info, NULL, &sets));
  VkDescriptorSet set[TEXTURES][2][2];
  for (int t = 0; t < TEXTURES; t++)
    for (int special = 1; special <= 2; special++)
      for (int bias = 0; bias < 2; bias++) {
        VkDescriptorSet *made = &set[t][special - 1][bias];
        VkDescriptorSetAllocateInfo set_allocate = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, .descriptorPool = sets, .descriptorSetCount = 1, .pSetLayouts = &set_layout};
        CHECK(CALL(vkAllocateDescriptorSets)(device, &set_allocate, made));
        VkDescriptorImageInfo image = {.imageView = views[t], .imageLayout = VK_IMAGE_LAYOUT_GENERAL},
          samplers[2] = {{.sampler = make_sampler(0, (float)bias, t == DEPTH)}, {.sampler = make_sampler(special, (float)bias, t == DEPTH)}};
        VkWriteDescriptorSet writes[] = {
          {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = *made, .dstBinding = 0, .descriptorCount = 1, .descriptorType = VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, .pImageInfo = &image},
          {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = *made, .dstBinding = 1, .descriptorCount = 2, .descriptorType = VK_DESCRIPTOR_TYPE_SAMPLER, .pImageInfo = samplers}};
        CALL(vkUpdateDescriptorSets)(device, 2, writes, 0, NULL);
      }

  /* Shader kinds as in quadsplit.glsl, and the texture each reads */
  static const int texture_of[KINDS] = {FLAT, ARRAY, CUBE, DEPTH, CUBE};
  static const char *const kind_names[KINDS] = {"2D", "2D array", "cube +X", "depth compare", "cube -Y"}, *const form_names[FORMS] = {"marked", "unmarked", "unmarked from a loop"},
    *const special_names[] = {"min reduction", "custom border"}, *const pattern_names[PATTERNS] = {"all plain", "all special", "by column", "by row", "chequered"};
#define FRAGMENT(kind, form) {spirv_quad_##kind##_##form, sizeof spirv_quad_##kind##_##form}
  static const struct { const uint32_t *code; size_t size; } fragments[KINDS][FORMS] = {
    {FRAGMENT(0, marked), FRAGMENT(0, unmarked), FRAGMENT(0, loop)}, {FRAGMENT(1, marked), FRAGMENT(1, unmarked), FRAGMENT(1, loop)}, {FRAGMENT(2, marked), FRAGMENT(2, unmarked), FRAGMENT(2, loop)},
    {FRAGMENT(3, marked), FRAGMENT(3, unmarked), FRAGMENT(3, loop)}, {FRAGMENT(4, marked), FRAGMENT(4, unmarked), FRAGMENT(4, loop)}};
  int cases = 0;
  for (int kind = 0; kind < KINDS; kind++)
    for (int form = 0; form < FORMS; form++) {
      VkPipeline pipeline = make_pipeline(layout, fragments[kind][form].code, fragments[kind][form].size);
      /* A comparing sampler has no min reduction */
      for (int special = kind == 3; special < 2; special++) {
        int wrong_cases = 0;
        for (int bias = 0; bias < 2; bias++)
          for (int level = 1; level <= 2; level++)
            for (uint32_t pattern = 0; pattern < PATTERNS; pattern++, cases++) {
              /* 2^level texels of the largest level for each pixel: that level exactly, and one more with the bias */
              const int wanted = level + bias;
              struct { uint32_t pattern; float step, depth; } push = {pattern, (float)(1 << level) / SIDE, level_depth(wanted)};
              c = begin();
              VkRenderingAttachmentInfo color = {.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, .imageView = target_view, .imageLayout = VK_IMAGE_LAYOUT_GENERAL, .loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR, .storeOp = VK_ATTACHMENT_STORE_OP_STORE};
              VkRenderingInfo pass = {.sType = VK_STRUCTURE_TYPE_RENDERING_INFO, .renderArea = {{0, 0}, {TARGET, TARGET}}, .layerCount = 1, .colorAttachmentCount = 1, .pColorAttachments = &color};
              CALL(vkCmdBeginRendering)(c, &pass);
              CALL(vkCmdBindPipeline)(c, VK_PIPELINE_BIND_POINT_GRAPHICS, pipeline);
              CALL(vkCmdBindDescriptorSets)(c, VK_PIPELINE_BIND_POINT_GRAPHICS, layout, 0, 1, &set[texture_of[kind]][special][bias], 0, NULL);
              CALL(vkCmdPushConstants)(c, layout, VK_SHADER_STAGE_ALL, 0, 12, &push);
              CALL(vkCmdDraw)(c, 3, 1, 0, 0);
              CALL(vkCmdEndRendering)(c);
              everything(c);
              VkBufferImageCopy back = {.imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1}, .imageExtent = {TARGET, TARGET, 1}};
              memset(bytes, 0x55, TARGET * TARGET * 4);
              CALL(vkCmdCopyImageToBuffer)(c, target, VK_IMAGE_LAYOUT_GENERAL, buffer, 1, &back);
              everything(c);
              run(c);
              const int red = kind == 3 ? 255 : level_red(wanted), green = kind == 3 ? 0 : 200;
              int wrong = 0, first = -1;
              for (int i = 0; i < TARGET * TARGET; i++) {
                const unsigned char *p = bytes + i * 4;
                if (abs(p[0] - red) > 1 || abs(p[1] - green) > 1 || p[2] > 1) { if (!wrong) first = i; wrong++; }
              }
              if (!wrong) continue;
              const unsigned char *p = bytes + first * 4;
              printf("%s, %s, %s, bias %d, level %d, %s: WRONG %d of %d pixels, first at %d,%d: %u %u %u %u, wanted %d %d 0\n", kind_names[kind], form_names[form], special_names[special], bias, level,
                pattern_names[pattern], wrong, TARGET * TARGET, first % TARGET, first / TARGET, p[0], p[1], p[2], p[3], red, green);
              wrong_cases++;
            }
        printf("%s, %s, %s: %d of %d cases wrong\n", kind_names[kind], form_names[form], special_names[special], wrong_cases, 2 * 2 * PATTERNS);
        failures += wrong_cases;
      }
    }
  printf("%d wrong cases of %d\n", failures, cases);
  CHECK(CALL(vkDeviceWaitIdle)(device));
  return failures != 0;
}
