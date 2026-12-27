/* Do reads and queries of null descriptors give zeros, for every kind of texture, and real ones
 * what they hold?
 *
 *   nullstand <libvulkan_kosmickrisp.dylib>
 *
 * One compute shader reads and asks the size of a texture of each kind: 2D with float, signed and
 * unsigned texels, 2D array, 3D, cube, cube array, multisampled, a storage image, a depth texture
 * with a comparing sampler, and an array of four 2D textures indexed by a number from outside and
 * in a loop. The cases bind real textures, null descriptors, or a mix, and two cases write the
 * descriptors after the command buffer is recorded, real over null and null over real. A null
 * descriptor has to give 0 for every read and every size. The case with real textures is the
 * counter-check: there the same words must not be zero.
 * Ends with 0 if all is right. */
#include <dlfcn.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan.h>
#include "nullstand.h"

enum { FLAT_A, FLAT_B, INTS, UINTS, LAYERS, VOLUME, CUBE, CUBES, SAMPLES, STORED, DEPTH, KINDS, WORDS = 40, FIRST_BINDING = 2, BINDINGS = 13 };

static PFN_vkGetInstanceProcAddr get;
static VkInstance instance;
static VkDevice device;
static VkQueue queue;
static VkCommandPool pool;
static int failures;

#define CALL(name) ((PFN_##name)get(instance, #name))
#define CHECK(x) do { VkResult r_ = (x); if (r_ != VK_SUCCESS) { fprintf(stderr, "%s: %d\n", #x, r_); exit(2); } } while (0)

static const struct kind {
  const char *name;
  VkImageType type; VkImageViewType view; VkFormat format;
  uint32_t side, depth, layers, levels, samples;
  VkImageUsageFlags usage; VkImageCreateFlags flags;
} kinds[KINDS] = {
  [FLAT_A] = {"2D", VK_IMAGE_TYPE_2D, VK_IMAGE_VIEW_TYPE_2D, VK_FORMAT_R32_SFLOAT, 8, 1, 1, 4, 1, VK_IMAGE_USAGE_SAMPLED_BIT, 0},
  [FLAT_B] = {"2D, second", VK_IMAGE_TYPE_2D, VK_IMAGE_VIEW_TYPE_2D, VK_FORMAT_R32_SFLOAT, 8, 1, 1, 4, 1, VK_IMAGE_USAGE_SAMPLED_BIT, 0},
  [INTS] = {"2D signed", VK_IMAGE_TYPE_2D, VK_IMAGE_VIEW_TYPE_2D, VK_FORMAT_R32_SINT, 5, 1, 1, 1, 1, VK_IMAGE_USAGE_SAMPLED_BIT, 0},
  [UINTS] = {"2D unsigned", VK_IMAGE_TYPE_2D, VK_IMAGE_VIEW_TYPE_2D, VK_FORMAT_R32_UINT, 6, 1, 1, 1, 1, VK_IMAGE_USAGE_SAMPLED_BIT, 0},
  [LAYERS] = {"2D array", VK_IMAGE_TYPE_2D, VK_IMAGE_VIEW_TYPE_2D_ARRAY, VK_FORMAT_R32_SFLOAT, 4, 1, 2, 1, 1, VK_IMAGE_USAGE_SAMPLED_BIT, 0},
  [VOLUME] = {"3D", VK_IMAGE_TYPE_3D, VK_IMAGE_VIEW_TYPE_3D, VK_FORMAT_R32_SFLOAT, 4, 4, 1, 1, 1, VK_IMAGE_USAGE_SAMPLED_BIT, 0},
  [CUBE] = {"cube", VK_IMAGE_TYPE_2D, VK_IMAGE_VIEW_TYPE_CUBE, VK_FORMAT_R32_SFLOAT, 4, 1, 6, 1, 1, VK_IMAGE_USAGE_SAMPLED_BIT, VK_IMAGE_CREATE_CUBE_COMPATIBLE_BIT},
  [CUBES] = {"cube array", VK_IMAGE_TYPE_2D, VK_IMAGE_VIEW_TYPE_CUBE_ARRAY, VK_FORMAT_R32_SFLOAT, 4, 1, 12, 1, 1, VK_IMAGE_USAGE_SAMPLED_BIT, VK_IMAGE_CREATE_CUBE_COMPATIBLE_BIT},
  [SAMPLES] = {"multisampled", VK_IMAGE_TYPE_2D, VK_IMAGE_VIEW_TYPE_2D, VK_FORMAT_R32_SFLOAT, 4, 1, 1, 1, 4, VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT, 0},
  [STORED] = {"storage image", VK_IMAGE_TYPE_2D, VK_IMAGE_VIEW_TYPE_2D, VK_FORMAT_R32_SFLOAT, 3, 1, 1, 1, 1, VK_IMAGE_USAGE_STORAGE_BIT, 0},
  [DEPTH] = {"depth", VK_IMAGE_TYPE_2D, VK_IMAGE_VIEW_TYPE_2D, VK_FORMAT_D32_SFLOAT, 2, 1, 1, 1, 1, VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT, 0},
};
static VkImage images[KINDS];
static VkImageView views[KINDS];

static uint32_t bits(float f) { uint32_t u; memcpy(&u, &f, 4); return u; }

/* The words the shader has to write: flat[i] is the texture in place i of the array or -1 for a
 * null descriptor, real[k] whether the binding of kind k has a texture */
static void expect(uint32_t *w, const int flat[4], const bool real[KINDS], uint32_t index) {
  memset(w, 0, WORDS * 4);
  if (flat[index] >= 0) w[0] = bits(flat[index] == FLAT_A ? 0.5f : 0.25f), w[3] = bits(1), w[4] = w[5] = 8, w[6] = 4;
  if (real[INTS]) w[7] = 7, w[8] = 5;
  if (real[UINTS]) w[9] = 9, w[10] = 6;
  if (real[LAYERS]) w[11] = bits(0.5f), w[12] = w[13] = 4, w[14] = 2;
  if (real[VOLUME]) w[15] = bits(0.5f), w[16] = w[17] = w[18] = 4;
  if (real[CUBE]) w[19] = bits(0.5f), w[20] = w[21] = 4;
  if (real[CUBES]) w[22] = bits(0.5f), w[23] = w[24] = 4, w[25] = 2;
  if (real[SAMPLES]) w[26] = bits(0.5f), w[27] = w[28] = 4, w[29] = 4;
  if (real[STORED]) w[30] = bits(0.5f), w[31] = w[32] = 3;
  if (real[DEPTH]) w[33] = bits(1), w[34] = w[35] = 2;
  for (int i = 0; i < 4; i++) if (flat[i] >= 0) w[36 + i] = bits(flat[i] == FLAT_A ? 0.5f : 0.25f);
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

static void make_images(void) {
  VkCommandBuffer c = begin();
  for (int k = 0; k < KINDS; k++) {
    const struct kind *kind = &kinds[k];
    const bool depth = k == DEPTH;
    const VkImageSubresourceRange all = {depth ? VK_IMAGE_ASPECT_DEPTH_BIT : VK_IMAGE_ASPECT_COLOR_BIT, 0, kind->levels, 0, kind->layers};
    VkImageCreateInfo info = {.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, .flags = kind->flags, .imageType = kind->type, .format = kind->format, .extent = {kind->side, kind->side, kind->depth},
      .mipLevels = kind->levels, .arrayLayers = kind->layers, .samples = (VkSampleCountFlagBits)kind->samples, .usage = kind->usage | VK_IMAGE_USAGE_TRANSFER_DST_BIT};
    CHECK(CALL(vkCreateImage)(device, &info, NULL, &images[k]));
    VkMemoryRequirements needs;
    CALL(vkGetImageMemoryRequirements)(device, images[k], &needs);
    VkMemoryAllocateInfo allocate = {.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .allocationSize = needs.size, .memoryTypeIndex = (uint32_t)__builtin_ctz(needs.memoryTypeBits)};
    VkDeviceMemory memory;
    CHECK(CALL(vkAllocateMemory)(device, &allocate, NULL, &memory));
    CHECK(CALL(vkBindImageMemory)(device, images[k], memory, 0));
    VkImageViewCreateInfo view = {.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, .image = images[k], .viewType = kind->view, .format = kind->format, .subresourceRange = all};
    CHECK(CALL(vkCreateImageView)(device, &view, NULL, &views[k]));

    VkImageMemoryBarrier2 first = {.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2, .dstStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT, .newLayout = VK_IMAGE_LAYOUT_GENERAL, .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
      .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED, .image = images[k], .subresourceRange = all};
    VkDependencyInfo depend = {.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .imageMemoryBarrierCount = 1, .pImageMemoryBarriers = &first};
    CALL(vkCmdPipelineBarrier2)(c, &depend);
    if (depth) {
      VkClearDepthStencilValue value = {.depth = 0.5f};
      CALL(vkCmdClearDepthStencilImage)(c, images[k], VK_IMAGE_LAYOUT_GENERAL, &value, 1, &all);
    } else {
      VkClearColorValue value = {.float32 = {k == FLAT_B ? 0.25f : 0.5f}};
      if (k == INTS) value = (VkClearColorValue){.int32 = {7}};
      if (k == UINTS) value = (VkClearColorValue){.uint32 = {9}};
      CALL(vkCmdClearColorImage)(c, images[k], VK_IMAGE_LAYOUT_GENERAL, &value, 1, &all);
    }
  }
  everything(c);
  CHECK(CALL(vkEndCommandBuffer)(c));
  run(c);
}

/* Binding of each kind but the two of the array */
static const uint32_t binding_of[KINDS] = {[INTS] = 3, [UINTS] = 4, [LAYERS] = 5, [VOLUME] = 6, [CUBE] = 7, [CUBES] = 8, [SAMPLES] = 9, [STORED] = 10, [DEPTH] = 11};

static void write_set(VkDescriptorSet set, const int flat[4], const bool real[KINDS]) {
  VkDescriptorImageInfo infos[4 + KINDS];
  VkWriteDescriptorSet writes[1 + KINDS];
  uint32_t count = 0;
  for (int i = 0; i < 4; i++) infos[i] = (VkDescriptorImageInfo){.imageView = flat[i] >= 0 ? views[flat[i]] : VK_NULL_HANDLE, .imageLayout = VK_IMAGE_LAYOUT_GENERAL};
  writes[count++] = (VkWriteDescriptorSet){.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = set, .dstBinding = 2, .descriptorCount = 4, .descriptorType = VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, .pImageInfo = infos};
  for (int k = INTS; k < KINDS; k++) {
    infos[4 + k] = (VkDescriptorImageInfo){.imageView = real[k] ? views[k] : VK_NULL_HANDLE, .imageLayout = VK_IMAGE_LAYOUT_GENERAL};
    writes[count++] = (VkWriteDescriptorSet){.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = set, .dstBinding = binding_of[k], .descriptorCount = 1,
      .descriptorType = k == STORED ? VK_DESCRIPTOR_TYPE_STORAGE_IMAGE : VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, .pImageInfo = &infos[4 + k]};
  }
  CALL(vkUpdateDescriptorSets)(device, count, writes, 0, NULL);
}

int main(int argc, char **argv) {
  void *driver = argc > 1 ? dlopen(argv[1], RTLD_NOW) : NULL;
  get = driver ? (PFN_vkGetInstanceProcAddr)dlsym(driver, "vk_icdGetInstanceProcAddr") : NULL;
  if (!get) return fprintf(stderr, "usage: nullstand <libvulkan_kosmickrisp.dylib>\n"), 64;

  VkApplicationInfo app = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_3};
  VkInstanceCreateInfo instance_info = {.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app};
  CHECK(CALL(vkCreateInstance)(&instance_info, NULL, &instance));
  uint32_t one = 1;
  VkPhysicalDevice physical;
  CHECK(CALL(vkEnumeratePhysicalDevices)(instance, &one, &physical));
  float priority = 1;
  VkDeviceQueueCreateInfo queue_info = {.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueCount = 1, .pQueuePriorities = &priority};
  VkPhysicalDeviceRobustness2FeaturesEXT robust = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ROBUSTNESS_2_FEATURES_EXT, .nullDescriptor = VK_TRUE};
  VkPhysicalDeviceVulkan13Features f13 = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES, .pNext = &robust, .synchronization2 = VK_TRUE};
  VkPhysicalDeviceVulkan12Features f12 = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_FEATURES, .pNext = &f13, .descriptorIndexing = VK_TRUE, .shaderSampledImageArrayNonUniformIndexing = VK_TRUE,
    .descriptorBindingSampledImageUpdateAfterBind = VK_TRUE, .descriptorBindingStorageImageUpdateAfterBind = VK_TRUE};
  VkPhysicalDeviceFeatures2 features = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, .pNext = &f12,
    .features = {.shaderSampledImageArrayDynamicIndexing = VK_TRUE, .imageCubeArray = VK_TRUE, .shaderStorageImageExtendedFormats = VK_TRUE}};
  const char *extension = "VK_EXT_robustness2";
  VkDeviceCreateInfo device_info = {.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .pNext = &features, .queueCreateInfoCount = 1, .pQueueCreateInfos = &queue_info, .enabledExtensionCount = 1, .ppEnabledExtensionNames = &extension};
  CHECK(CALL(vkCreateDevice)(physical, &device_info, NULL, &device));
  CALL(vkGetDeviceQueue)(device, 0, 0, &queue);
  VkCommandPoolCreateInfo pool_info = {.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO};
  CHECK(CALL(vkCreateCommandPool)(device, &pool_info, NULL, &pool));

  VkBufferCreateInfo buffer_info = {.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = 4096, .usage = VK_BUFFER_USAGE_STORAGE_BUFFER_BIT};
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
  uint32_t *words;
  CHECK(CALL(vkAllocateMemory)(device, &memory_info, NULL, &memory));
  CHECK(CALL(vkBindBufferMemory)(device, buffer, memory, 0));
  CHECK(CALL(vkMapMemory)(device, memory, 0, VK_WHOLE_SIZE, 0, (void **)&words));
  make_images();

  VkSamplerCreateInfo plain_info = {.sType = VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO, .maxLod = VK_LOD_CLAMP_NONE}, compare_info = plain_info;
  compare_info.compareEnable = VK_TRUE, compare_info.compareOp = VK_COMPARE_OP_ALWAYS;
  VkSampler plain, compare;
  CHECK(CALL(vkCreateSampler)(device, &plain_info, NULL, &plain));
  CHECK(CALL(vkCreateSampler)(device, &compare_info, NULL, &compare));

  VkDescriptorSetLayoutBinding bindings[BINDINGS];
  VkDescriptorBindingFlags flags[BINDINGS];
  for (uint32_t b = 0; b < BINDINGS; b++) {
    const VkDescriptorType kind = b == 0 ? VK_DESCRIPTOR_TYPE_STORAGE_BUFFER : b == 1 || b == 12 ? VK_DESCRIPTOR_TYPE_SAMPLER : b == 10 ? VK_DESCRIPTOR_TYPE_STORAGE_IMAGE : VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE;
    bindings[b] = (VkDescriptorSetLayoutBinding){b, kind, b == 2 ? 4 : 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL};
    flags[b] = kind == VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE || kind == VK_DESCRIPTOR_TYPE_STORAGE_IMAGE ? VK_DESCRIPTOR_BINDING_UPDATE_AFTER_BIND_BIT : 0;
  }
  VkDescriptorSetLayoutBindingFlagsCreateInfo flags_info = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_BINDING_FLAGS_CREATE_INFO, .bindingCount = BINDINGS, .pBindingFlags = flags};
  VkDescriptorSetLayoutCreateInfo set_info = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, .pNext = &flags_info, .flags = VK_DESCRIPTOR_SET_LAYOUT_CREATE_UPDATE_AFTER_BIND_POOL_BIT,
    .bindingCount = BINDINGS, .pBindings = bindings};
  VkDescriptorSetLayout set_layout;
  CHECK(CALL(vkCreateDescriptorSetLayout)(device, &set_info, NULL, &set_layout));
  VkPushConstantRange range = {VK_SHADER_STAGE_COMPUTE_BIT, 0, 4};
  VkPipelineLayoutCreateInfo layout_info = {.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, .setLayoutCount = 1, .pSetLayouts = &set_layout, .pushConstantRangeCount = 1, .pPushConstantRanges = &range};
  VkPipelineLayout layout;
  CHECK(CALL(vkCreatePipelineLayout)(device, &layout_info, NULL, &layout));
  VkDescriptorPoolSize sizes[] = {{VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1}, {VK_DESCRIPTOR_TYPE_SAMPLER, 2}, {VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, 12}, {VK_DESCRIPTOR_TYPE_STORAGE_IMAGE, 1}};
  VkDescriptorPoolCreateInfo sets_info = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, .flags = VK_DESCRIPTOR_POOL_CREATE_UPDATE_AFTER_BIND_BIT, .maxSets = 1, .poolSizeCount = 4, .pPoolSizes = sizes};
  VkDescriptorPool sets;
  CHECK(CALL(vkCreateDescriptorPool)(device, &sets_info, NULL, &sets));
  VkDescriptorSetAllocateInfo set_allocate = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, .descriptorPool = sets, .descriptorSetCount = 1, .pSetLayouts = &set_layout};
  VkDescriptorSet set;
  CHECK(CALL(vkAllocateDescriptorSets)(device, &set_allocate, &set));
  VkDescriptorBufferInfo out = {buffer, 0, 4096};
  VkDescriptorImageInfo plain_image = {.sampler = plain}, compare_image = {.sampler = compare};
  VkWriteDescriptorSet fixed[] = {
    {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = set, .dstBinding = 0, .descriptorCount = 1, .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, .pBufferInfo = &out},
    {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = set, .dstBinding = 1, .descriptorCount = 1, .descriptorType = VK_DESCRIPTOR_TYPE_SAMPLER, .pImageInfo = &plain_image},
    {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = set, .dstBinding = 12, .descriptorCount = 1, .descriptorType = VK_DESCRIPTOR_TYPE_SAMPLER, .pImageInfo = &compare_image}};
  CALL(vkUpdateDescriptorSets)(device, 3, fixed, 0, NULL);

  VkShaderModuleCreateInfo module_info = {.sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, .codeSize = sizeof spirv_nullstand, .pCode = spirv_nullstand};
  VkComputePipelineCreateInfo pipeline_info = {.sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO, .layout = layout,
    .stage = {.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, .stage = VK_SHADER_STAGE_COMPUTE_BIT, .pName = "main"}};
  CHECK(CALL(vkCreateShaderModule)(device, &module_info, NULL, &pipeline_info.stage.module));
  VkPipeline pipeline;
  CHECK(CALL(vkCreateComputePipelines)(device, VK_NULL_HANDLE, 1, &pipeline_info, NULL, &pipeline));

  /* What each case binds. "late" cases record with the opposite and write this before submitting. */
  static const struct { const char *name; int flat[4]; bool every, other, late; } cases[] = {
    {"all real", {FLAT_A, FLAT_B, FLAT_A, FLAT_B}, true, true, false},
    {"all null", {-1, -1, -1, -1}, false, false, false},
    {"mixed", {FLAT_A, -1, FLAT_B, -1}, true, false, false},
    {"mixed, the other half", {-1, FLAT_B, -1, FLAT_A}, false, true, false},
    {"real written after recording with null", {FLAT_A, FLAT_B, FLAT_A, FLAT_B}, true, true, true},
    {"null written after recording with real", {-1, -1, -1, -1}, false, false, true},
  };
  for (size_t n = 0; n < sizeof cases / sizeof *cases; n++) {
    bool real[KINDS], opposite[KINDS];
    int flat_opposite[4];
    for (int k = 0; k < KINDS; k++) real[k] = k & 1 ? cases[n].other : cases[n].every, opposite[k] = !real[k];
    for (int i = 0; i < 4; i++) flat_opposite[i] = cases[n].flat[i] >= 0 ? -1 : FLAT_A;
    int wrong = 0, nonzero = 0;
    for (uint32_t index = 0; index < 4; index++) {
      write_set(set, cases[n].late ? flat_opposite : cases[n].flat, cases[n].late ? opposite : real);
      memset(words, 0x55, WORDS * 4);
      VkCommandBuffer c = begin();
      CALL(vkCmdBindPipeline)(c, VK_PIPELINE_BIND_POINT_COMPUTE, pipeline);
      CALL(vkCmdBindDescriptorSets)(c, VK_PIPELINE_BIND_POINT_COMPUTE, layout, 0, 1, &set, 0, NULL);
      CALL(vkCmdPushConstants)(c, layout, VK_SHADER_STAGE_COMPUTE_BIT, 0, 4, &index);
      CALL(vkCmdDispatch)(c, 1, 1, 1);
      everything(c);
      CHECK(CALL(vkEndCommandBuffer)(c));
      if (cases[n].late) write_set(set, cases[n].flat, real);
      run(c);
      uint32_t want[WORDS];
      expect(want, cases[n].flat, real, index);
      for (int w = 0; w < WORDS; w++) {
        nonzero += words[w] != 0;
        if (words[w] == want[w]) continue;
        if (!wrong++) printf("%s, index %u: WRONG word %d is %08x, wanted %08x\n", cases[n].name, index, w, words[w], want[w]);
      }
    }
    printf("%s: %d of %d words wrong, %d not zero\n", cases[n].name, wrong, 4 * WORDS, nonzero);
    failures += wrong != 0;
  }
  CHECK(CALL(vkDeviceWaitIdle)(device));
  return failures != 0;
}
