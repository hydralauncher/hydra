/* Do shaders notice the first sampler that needs the emulation, however late it is made?
 *
 *   lateword <libvulkan_kosmickrisp.dylib> [devices]
 *
 * KosmicKrisp's shaders have a body without the emulation of min/max reduction and custom borders, and
 * take it as long as a word in memory says that the device never had such a sampler. vkCreateSampler
 * sets that word. This makes a device, and on it such a sampler at different times: before anything is
 * recorded, also as an immutable one of the set layout, after it is recorded, and after it is submitted, while the GPU waits for a semaphore; that
 * also right behind work that has just read the word as 0. The last two write the descriptor after the
 * submission, which Vulkan allows only for descriptors the work does not use: more than a game may ask.
 * A draw and a dispatch then read a border of a color that no shader has without the emulation. With
 * MESA_KK_DEBUG=no_special_word every draw has to fail, else the test proves nothing about the word;
 * and every plain dispatch too, but none with a barrier or memory of the group: those have no lean body.
 * The lean body is there from the start only with MESA_KK_DEBUG=direct_two_bodies.
 * Ends with 0 if all is well, and prints what is not. */
#include <dlfcn.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan.h>
#define alignas(n)
#include "../shaders/vulkan.h"

enum { SIDE = 64, PIXELS = SIDE * SIDE, KINDS = 3, RESULTS = PIXELS * 2 * KINDS * 16, SIZE = RESULTS + PIXELS * 16 };
enum when { FIRST, IMMUTABLE, RECORDED, SUBMITTED, BEHIND_WORK, TIMES };
static const char *const names[TIMES] = {"made first", "made first and immutable", "made after recording", "made after submitting", "made after submitting, behind work"};
static const float border[4] = {0.25f, 0.5f, 0.75f, 0.125f};

static PFN_vkGetInstanceProcAddr get;
static VkInstance instance;
static VkPhysicalDevice physical;

#define CALL(name) ((PFN_##name)get(instance, #name))
#define CHECK(x) do { VkResult r_ = (x); if (r_ != VK_SUCCESS) { fprintf(stderr, "%s: %d\n", #x, r_); exit(2); } } while (0)

static uint32_t memory_type(uint32_t bits, VkMemoryPropertyFlags wanted) {
  VkPhysicalDeviceMemoryProperties types;
  CALL(vkGetPhysicalDeviceMemoryProperties)(physical, &types);
  for (uint32_t i = 0; i < types.memoryTypeCount; i++)
    if ((bits >> i & 1) && (types.memoryTypes[i].propertyFlags & wanted) == wanted) return i;
  exit(2);
}

static VkSampler make_sampler(VkDevice device, bool special) {
  VkSamplerCustomBorderColorCreateInfoEXT color = {.sType = VK_STRUCTURE_TYPE_SAMPLER_CUSTOM_BORDER_COLOR_CREATE_INFO_EXT, .customBorderColor = {.float32 = {border[0], border[1], border[2], border[3]}},
    .format = VK_FORMAT_R8G8B8A8_UNORM};
  const VkSamplerAddressMode mode = special ? VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER : VK_SAMPLER_ADDRESS_MODE_REPEAT;
  VkSamplerCreateInfo info = {.sType = VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO, .pNext = special ? &color : NULL, .addressModeU = mode, .addressModeV = mode, .addressModeW = mode,
    .borderColor = special ? VK_BORDER_COLOR_FLOAT_CUSTOM_EXT : VK_BORDER_COLOR_FLOAT_TRANSPARENT_BLACK};
  VkSampler made;
  CHECK(CALL(vkCreateSampler)(device, &info, NULL, &made));
  return made;
}

static void write_sampler(VkDevice device, VkDescriptorSet set, uint32_t element, VkSampler sampler) {
  VkDescriptorImageInfo info = {.sampler = sampler};
  VkWriteDescriptorSet write = {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = set, .dstBinding = 1, .dstArrayElement = element, .descriptorCount = 1, .descriptorType = VK_DESCRIPTOR_TYPE_SAMPLER, .pImageInfo = &info};
  CALL(vkUpdateDescriptorSets)(device, 1, &write, 0, NULL);
}

static VkPipelineShaderStageCreateInfo stage(VkDevice device, VkShaderStageFlagBits bit, const uint32_t *code, size_t size) {
  VkShaderModuleCreateInfo info = {.sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, .codeSize = size, .pCode = code};
  VkPipelineShaderStageCreateInfo made = {.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, .stage = bit, .pName = "main"};
  CHECK(CALL(vkCreateShaderModule)(device, &info, NULL, &made.module));
  return made;
}

static void everything(VkCommandBuffer c) {
  VkMemoryBarrier2 all = {.sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER_2, .srcStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT, .srcAccessMask = VK_ACCESS_2_MEMORY_WRITE_BIT,
    .dstStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT | VK_PIPELINE_STAGE_2_HOST_BIT, .dstAccessMask = VK_ACCESS_2_MEMORY_READ_BIT | VK_ACCESS_2_MEMORY_WRITE_BIT};
  VkDependencyInfo info = {.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .memoryBarrierCount = 1, .pMemoryBarriers = &all};
  CALL(vkCmdPipelineBarrier2)(c, &info);
}

/* One device with its first such sampler made at the time. Returns the wrong values of the draw and each dispatch */
static void try(enum when when, uint32_t wrong[1 + KINDS]) {
  float priority = 1;
  VkDeviceQueueCreateInfo queue_info = {.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueCount = 1, .pQueuePriorities = &priority};
  VkPhysicalDeviceCustomBorderColorFeaturesEXT borders = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_CUSTOM_BORDER_COLOR_FEATURES_EXT, .customBorderColors = VK_TRUE, .customBorderColorWithoutFormat = VK_TRUE};
  VkPhysicalDeviceVulkan13Features f13 = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES, .pNext = &borders, .synchronization2 = VK_TRUE, .dynamicRendering = VK_TRUE};
  VkPhysicalDeviceVulkan12Features f12 = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_FEATURES, .pNext = &f13, .samplerFilterMinmax = VK_TRUE, .timelineSemaphore = VK_TRUE, .descriptorIndexing = VK_TRUE,
    .descriptorBindingSampledImageUpdateAfterBind = VK_TRUE, .descriptorBindingUpdateUnusedWhilePending = VK_TRUE, .descriptorBindingPartiallyBound = VK_TRUE};
  VkPhysicalDeviceFeatures2 features = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, .pNext = &f12, .features = {.shaderSampledImageArrayDynamicIndexing = VK_TRUE}};
  const char *extension = "VK_EXT_custom_border_color";
  VkDeviceCreateInfo device_info = {.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .pNext = &features, .queueCreateInfoCount = 1, .pQueueCreateInfos = &queue_info, .enabledExtensionCount = 1, .ppEnabledExtensionNames = &extension};
  VkDevice device;
  CHECK(CALL(vkCreateDevice)(physical, &device_info, NULL, &device));
  VkQueue queue;
  CALL(vkGetDeviceQueue)(device, 0, 0, &queue);

  VkBufferCreateInfo buffer_info = {.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = SIZE, .usage = VK_BUFFER_USAGE_STORAGE_BUFFER_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT};
  VkBuffer buffer;
  CHECK(CALL(vkCreateBuffer)(device, &buffer_info, NULL, &buffer));
  VkMemoryRequirements needs;
  CALL(vkGetBufferMemoryRequirements)(device, buffer, &needs);
  VkMemoryAllocateInfo memory_info = {.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .allocationSize = needs.size,
    .memoryTypeIndex = memory_type(needs.memoryTypeBits, VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT)};
  VkDeviceMemory memory, image_memory[2];
  float (*values)[4];
  CHECK(CALL(vkAllocateMemory)(device, &memory_info, NULL, &memory));
  CHECK(CALL(vkBindBufferMemory)(device, buffer, memory, 0));
  CHECK(CALL(vkMapMemory)(device, memory, 0, VK_WHOLE_SIZE, 0, (void **)&values));
  memset(values, 0, SIZE);

  /* The texture stays as it is cleared: black. The target takes floats, to read both ways alike */
  VkImage images[2];
  VkImageView views[2];
  for (int i = 0; i < 2; i++) {
    VkImageCreateInfo info = {.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, .imageType = VK_IMAGE_TYPE_2D, .format = i ? VK_FORMAT_R32G32B32A32_SFLOAT : VK_FORMAT_R8G8B8A8_UNORM, .extent = {SIDE, SIDE, 1}, .mipLevels = 1, .arrayLayers = 1,
      .samples = VK_SAMPLE_COUNT_1_BIT, .usage = VK_IMAGE_USAGE_TRANSFER_SRC_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT | (i ? VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT : VK_IMAGE_USAGE_SAMPLED_BIT)};
    CHECK(CALL(vkCreateImage)(device, &info, NULL, &images[i]));
    CALL(vkGetImageMemoryRequirements)(device, images[i], &needs);
    memory_info.allocationSize = needs.size, memory_info.memoryTypeIndex = memory_type(needs.memoryTypeBits, 0);
    CHECK(CALL(vkAllocateMemory)(device, &memory_info, NULL, &image_memory[i]));
    CHECK(CALL(vkBindImageMemory)(device, images[i], image_memory[i], 0));
    VkImageViewCreateInfo view = {.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, .image = images[i], .viewType = VK_IMAGE_VIEW_TYPE_2D, .format = info.format, .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1}};
    CHECK(CALL(vkCreateImageView)(device, &view, NULL, &views[i]));
  }

  VkSampler samplers[2] = {make_sampler(device, false)};
  if (when <= IMMUTABLE) samplers[1] = make_sampler(device, true);
  const bool fixed = when == IMMUTABLE;
  VkDescriptorSetLayoutBinding bindings[] = {{0, VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, 1, VK_SHADER_STAGE_ALL, NULL}, {1, VK_DESCRIPTOR_TYPE_SAMPLER, 2, VK_SHADER_STAGE_ALL, fixed ? samplers : NULL}, {2, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, VK_SHADER_STAGE_ALL, NULL}};
  const VkDescriptorBindingFlags flags[3] = {0, VK_DESCRIPTOR_BINDING_UPDATE_AFTER_BIND_BIT | VK_DESCRIPTOR_BINDING_UPDATE_UNUSED_WHILE_PENDING_BIT | VK_DESCRIPTOR_BINDING_PARTIALLY_BOUND_BIT, 0};
  VkDescriptorSetLayoutBindingFlagsCreateInfo flags_info = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_BINDING_FLAGS_CREATE_INFO, .bindingCount = 3, .pBindingFlags = flags};
  VkDescriptorSetLayoutCreateInfo set_info = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, .pNext = &flags_info, .flags = VK_DESCRIPTOR_SET_LAYOUT_CREATE_UPDATE_AFTER_BIND_POOL_BIT, .bindingCount = 3, .pBindings = bindings};
  VkDescriptorSetLayout set_layout;
  CHECK(CALL(vkCreateDescriptorSetLayout)(device, &set_info, NULL, &set_layout));
  VkPushConstantRange range = {VK_SHADER_STAGE_ALL, 0, 8};
  VkPipelineLayoutCreateInfo layout_info = {.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, .setLayoutCount = 1, .pSetLayouts = &set_layout, .pushConstantRangeCount = 1, .pPushConstantRanges = &range};
  VkPipelineLayout layout;
  CHECK(CALL(vkCreatePipelineLayout)(device, &layout_info, NULL, &layout));
  VkDescriptorPoolSize sizes[] = {{VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, 1}, {VK_DESCRIPTOR_TYPE_SAMPLER, 2}, {VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1}};
  VkDescriptorPoolCreateInfo sets_info = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, .flags = VK_DESCRIPTOR_POOL_CREATE_UPDATE_AFTER_BIND_BIT, .maxSets = 1, .poolSizeCount = 3, .pPoolSizes = sizes};
  VkDescriptorPool sets;
  CHECK(CALL(vkCreateDescriptorPool)(device, &sets_info, NULL, &sets));
  VkDescriptorSetAllocateInfo set_allocate = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, .descriptorPool = sets, .descriptorSetCount = 1, .pSetLayouts = &set_layout};
  VkDescriptorSet set;
  CHECK(CALL(vkAllocateDescriptorSets)(device, &set_allocate, &set));
  VkDescriptorImageInfo picture = {.imageView = views[0], .imageLayout = VK_IMAGE_LAYOUT_GENERAL};
  VkDescriptorBufferInfo results = {buffer, 0, RESULTS};
  VkWriteDescriptorSet writes[] = {
    {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = set, .dstBinding = 0, .descriptorCount = 1, .descriptorType = VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, .pImageInfo = &picture},
    {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = set, .dstBinding = 2, .descriptorCount = 1, .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, .pBufferInfo = &results}};
  CALL(vkUpdateDescriptorSets)(device, 2, writes, 0, NULL);
  if (!fixed) write_sampler(device, set, 0, samplers[0]);

  VkPipelineShaderStageCreateInfo stages[] = {stage(device, VK_SHADER_STAGE_VERTEX_BIT, spirv_lateword_vert, sizeof spirv_lateword_vert), stage(device, VK_SHADER_STAGE_FRAGMENT_BIT, spirv_lateword_frag, sizeof spirv_lateword_frag),
    stage(device, VK_SHADER_STAGE_COMPUTE_BIT, spirv_lateword_comp, sizeof spirv_lateword_comp), stage(device, VK_SHADER_STAGE_COMPUTE_BIT, spirv_lateword_comp2, sizeof spirv_lateword_comp2),
    stage(device, VK_SHADER_STAGE_COMPUTE_BIT, spirv_lateword_comp3, sizeof spirv_lateword_comp3)};
  VkPipelineVertexInputStateCreateInfo input = {.sType = VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO};
  VkPipelineInputAssemblyStateCreateInfo assembly = {.sType = VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO, .topology = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST};
  VkViewport viewport = {0, 0, SIDE, SIDE, 0, 1};
  VkRect2D scissor = {{0, 0}, {SIDE, SIDE}};
  VkPipelineViewportStateCreateInfo view = {.sType = VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO, .viewportCount = 1, .pViewports = &viewport, .scissorCount = 1, .pScissors = &scissor};
  VkPipelineRasterizationStateCreateInfo raster = {.sType = VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO, .lineWidth = 1};
  VkPipelineMultisampleStateCreateInfo samples = {.sType = VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO, .rasterizationSamples = VK_SAMPLE_COUNT_1_BIT};
  VkPipelineColorBlendAttachmentState attachment = {.colorWriteMask = 15};
  VkPipelineColorBlendStateCreateInfo blend = {.sType = VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO, .attachmentCount = 1, .pAttachments = &attachment};
  VkFormat format = VK_FORMAT_R32G32B32A32_SFLOAT;
  VkPipelineRenderingCreateInfo rendering = {.sType = VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO, .colorAttachmentCount = 1, .pColorAttachmentFormats = &format};
  VkGraphicsPipelineCreateInfo draw_info = {.sType = VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO, .pNext = &rendering, .stageCount = 2, .pStages = stages, .pVertexInputState = &input, .pInputAssemblyState = &assembly,
    .pViewportState = &view, .pRasterizationState = &raster, .pMultisampleState = &samples, .pColorBlendState = &blend, .layout = layout};
  VkPipeline draw, dispatch[KINDS];
  CHECK(CALL(vkCreateGraphicsPipelines)(device, VK_NULL_HANDLE, 1, &draw_info, NULL, &draw));
  for (int k = 0; k < KINDS; k++) {
    VkComputePipelineCreateInfo dispatch_info = {.sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO, .stage = stages[2 + k], .layout = layout};
    CHECK(CALL(vkCreateComputePipelines)(device, VK_NULL_HANDLE, 1, &dispatch_info, NULL, &dispatch[k]));
  }

  VkCommandPoolCreateInfo pool_info = {.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO};
  VkCommandPool pool;
  CHECK(CALL(vkCreateCommandPool)(device, &pool_info, NULL, &pool));
  VkCommandBufferAllocateInfo allocate = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pool, .commandBufferCount = 2};
  VkCommandBuffer c[2];
  CHECK(CALL(vkAllocateCommandBuffers)(device, &allocate, c));
  if (when == FIRST) write_sampler(device, set, 1, samplers[1]);

  /* The first one reads through the plain sampler, many times over, so it still runs when the second is
   * submitted; the second reads through the other */
  for (uint32_t which = 0; which < 2; which++) {
    VkCommandBufferBeginInfo info = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT};
    CHECK(CALL(vkBeginCommandBuffer)(c[which], &info));
    if (!which) {
      VkImageMemoryBarrier2 first[2];
      for (int i = 0; i < 2; i++)
        first[i] = (VkImageMemoryBarrier2){.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2, .dstStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT, .dstAccessMask = VK_ACCESS_2_MEMORY_WRITE_BIT, .newLayout = VK_IMAGE_LAYOUT_GENERAL,
          .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED, .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED, .image = images[i], .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1}};
      VkDependencyInfo to = {.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .imageMemoryBarrierCount = 2, .pImageMemoryBarriers = first};
      CALL(vkCmdPipelineBarrier2)(c[0], &to);
      const VkClearColorValue black = {.float32 = {0, 0, 0, 1}};
      CALL(vkCmdClearColorImage)(c[0], images[0], VK_IMAGE_LAYOUT_GENERAL, &black, 1, &first[0].subresourceRange);
      everything(c[0]);
    }
    CALL(vkCmdBindDescriptorSets)(c[which], VK_PIPELINE_BIND_POINT_COMPUTE, layout, 0, 1, &set, 0, NULL);
    CALL(vkCmdBindDescriptorSets)(c[which], VK_PIPELINE_BIND_POINT_GRAPHICS, layout, 0, 1, &set, 0, NULL);
    CALL(vkCmdPushConstants)(c[which], layout, VK_SHADER_STAGE_ALL, 0, 4, &which);
    CALL(vkCmdBindPipeline)(c[which], VK_PIPELINE_BIND_POINT_GRAPHICS, draw);
    for (int i = 0; i < (which ? 1 : 20); i++) {
      for (uint32_t k = 0; k < KINDS; k++) {
        CALL(vkCmdPushConstants)(c[which], layout, VK_SHADER_STAGE_ALL, 4, 4, &k);
        CALL(vkCmdBindPipeline)(c[which], VK_PIPELINE_BIND_POINT_COMPUTE, dispatch[k]);
        CALL(vkCmdDispatch)(c[which], SIDE / 8, SIDE / 8, 1);
      }
      VkRenderingAttachmentInfo color = {.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, .imageView = views[1], .imageLayout = VK_IMAGE_LAYOUT_GENERAL, .loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR, .storeOp = VK_ATTACHMENT_STORE_OP_STORE};
      VkRenderingInfo pass = {.sType = VK_STRUCTURE_TYPE_RENDERING_INFO, .renderArea = {{0, 0}, {SIDE, SIDE}}, .layerCount = 1, .colorAttachmentCount = 1, .pColorAttachments = &color};
      CALL(vkCmdBeginRendering)(c[which], &pass);
      CALL(vkCmdDraw)(c[which], 3, which ? 1 : 20, 0, 0);
      CALL(vkCmdEndRendering)(c[which]);
      everything(c[which]);
    }
    if (which) {
      VkBufferImageCopy back = {.bufferOffset = RESULTS, .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1}, .imageExtent = {SIDE, SIDE, 1}};
      CALL(vkCmdCopyImageToBuffer)(c[1], images[1], VK_IMAGE_LAYOUT_GENERAL, buffer, 1, &back);
      everything(c[1]);
    }
    CHECK(CALL(vkEndCommandBuffer)(c[which]));
  }

  if (when == RECORDED) samplers[1] = make_sampler(device, true), write_sampler(device, set, 1, samplers[1]);
  VkSemaphoreTypeCreateInfo timeline = {.sType = VK_STRUCTURE_TYPE_SEMAPHORE_TYPE_CREATE_INFO, .semaphoreType = VK_SEMAPHORE_TYPE_TIMELINE};
  VkSemaphoreCreateInfo semaphore_info = {.sType = VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO, .pNext = &timeline};
  VkSemaphore go;
  CHECK(CALL(vkCreateSemaphore)(device, &semaphore_info, NULL, &go));
  VkSubmitInfo submit = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &c[0]};
  CHECK(CALL(vkQueueSubmit)(queue, 1, &submit, VK_NULL_HANDLE));
  if (when != BEHIND_WORK) CHECK(CALL(vkQueueWaitIdle)(queue));
  const uint64_t value = 1;
  const VkPipelineStageFlags where = VK_PIPELINE_STAGE_ALL_COMMANDS_BIT;
  VkTimelineSemaphoreSubmitInfo values_info = {.sType = VK_STRUCTURE_TYPE_TIMELINE_SEMAPHORE_SUBMIT_INFO, .waitSemaphoreValueCount = 1, .pWaitSemaphoreValues = &value};
  submit.pNext = &values_info, submit.waitSemaphoreCount = 1, submit.pWaitSemaphores = &go, submit.pWaitDstStageMask = &where, submit.pCommandBuffers = &c[1];
  CHECK(CALL(vkQueueSubmit)(queue, 1, &submit, VK_NULL_HANDLE));
  if (when >= SUBMITTED) samplers[1] = make_sampler(device, true), write_sampler(device, set, 1, samplers[1]);
  VkSemaphoreSignalInfo signal = {.sType = VK_STRUCTURE_TYPE_SEMAPHORE_SIGNAL_INFO, .semaphore = go, .value = value};
  CHECK(CALL(vkSignalSemaphore)(device, &signal));
  CHECK(CALL(vkDeviceWaitIdle)(device));

  /* What the plain sampler read has to be black, or the texture is not what it should be */
  static const float black[4] = {0, 0, 0, 1};
  for (int i = 0; i < PIXELS * 2 * KINDS; i++)
    if (i / PIXELS % 2 == 0 && memcmp(values[i], black, 16)) { printf("the plain sampler read %f %f %f %f\n", values[i][0], values[i][1], values[i][2], values[i][3]); exit(2); }
  for (int way = 0; way < 1 + KINDS; way++)
    for (int i = 0; i < PIXELS; i++) {
      const float *got = values[(way ? 2 * way - 1 : 2 * KINDS) * PIXELS + i];
      bool good = true;
      for (int k = 0; k < 4; k++) good &= got[k] - border[k] < 0.01f && border[k] - got[k] < 0.01f;
      wrong[way] += !good;
    }

  CALL(vkDestroySemaphore)(device, go, NULL);
  CALL(vkDestroyCommandPool)(device, pool, NULL);
  CALL(vkDestroyPipeline)(device, draw, NULL);
  for (int k = 0; k < KINDS; k++) CALL(vkDestroyPipeline)(device, dispatch[k], NULL);
  for (int i = 0; i < 2 + KINDS; i++) CALL(vkDestroyShaderModule)(device, stages[i].module, NULL);
  CALL(vkDestroyDescriptorPool)(device, sets, NULL);
  CALL(vkDestroyPipelineLayout)(device, layout, NULL);
  CALL(vkDestroyDescriptorSetLayout)(device, set_layout, NULL);
  for (int i = 0; i < 2; i++) {
    CALL(vkDestroySampler)(device, samplers[i], NULL);
    CALL(vkDestroyImageView)(device, views[i], NULL), CALL(vkDestroyImage)(device, images[i], NULL), CALL(vkFreeMemory)(device, image_memory[i], NULL);
  }
  CALL(vkDestroyBuffer)(device, buffer, NULL), CALL(vkFreeMemory)(device, memory, NULL);
  CALL(vkDestroyDevice)(device, NULL);
}

int main(int argc, char **argv) {
  void *driver = argc > 1 ? dlopen(argv[1], RTLD_NOW) : NULL;
  get = driver ? (PFN_vkGetInstanceProcAddr)dlsym(driver, "vk_icdGetInstanceProcAddr") : NULL;
  if (!get) return fprintf(stderr, "usage: lateword <libvulkan_kosmickrisp.dylib> [devices]\n"), 64;
  const int devices = argc > 2 ? atoi(argv[2]) : 20;
  VkApplicationInfo app = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_3};
  VkInstanceCreateInfo info = {.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app};
  CHECK(CALL(vkCreateInstance)(&info, NULL, &instance));
  uint32_t one = 1;
  CHECK(CALL(vkEnumeratePhysicalDevices)(instance, &one, &physical));
  int failed = 0;
  for (int when = 0; when < TIMES; when++) {
    int bad[1 + KINDS] = {0};
    for (int i = 0; i < devices; i++) {
      uint32_t wrong[1 + KINDS] = {0};
      try((enum when)when, wrong);
      for (int k = 0; k < 1 + KINDS; k++) bad[k] += wrong[k] != 0, failed += wrong[k] != 0;
    }
    printf("%s: of %d each, wrong: %d draws, %d dispatches, %d with a barrier, %d with memory of the group\n", names[when], devices, bad[0], bad[1], bad[2], bad[3]);
  }
  return failed != 0;
}
