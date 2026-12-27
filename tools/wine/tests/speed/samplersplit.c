/* Does a sample read the same through every kind of sampler when the driver tests the sampler's flags
 * once (kk_nir_split_special_samplers) as when it runs through the tests of both emulations?
 *
 *   samplersplit <libvulkan_kosmickrisp.dylib>
 *
 * After tests/native/samplers.c of the renderers, which compares immutable samplers with the same
 * samplers in descriptors. This one adds all seven kinds in one shader behind an index the shader
 * computes, a texture with 4 bits a channel beside the one with 8 (the opaque black border is emulated
 * because of the former), and a line with a checksum of every result. Run it with and without
 * MESA_KK_DEBUG=no_sampler_split and compare the lines: they have to be the same. A driver whose test
 * leaves out the border bit has to fail here. Ends with 0 if all is well, and prints what is not. */
#include <dlfcn.h>
#include <fcntl.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan.h>
#define alignas(n)
#include "vulkan.h"

enum { SIDE = 16, LEVELS = 3, READS = 4096, MOST = 7, TEXELS = READS * MOST * 16, SIZE = TEXELS + SIDE * SIDE * 4 * 2 };

static PFN_vkGetInstanceProcAddr get;
static VkInstance instance;
static VkDevice device;
static int failures, log_file;

#define CALL(name) ((PFN_##name)get(instance, #name))
#define CHECK(x) do { VkResult r_ = (x); if (r_ != VK_SUCCESS) { fprintf(stdout, "%s: %d\n", #x, r_); exit(2); } } while (0)
#define FAIL(...) (failures++, printf(__VA_ARGS__), putchar('\n'))

enum kind { LINEAR, NEAREST, MIN, MAX, CUSTOM, BLACK, MIN_CUSTOM, KINDS };

static VkSampler make_sampler(enum kind kind) {
  const bool reduces = kind == MIN || kind == MAX || kind == MIN_CUSTOM, custom = kind == CUSTOM || kind == MIN_CUSTOM;
  VkSamplerReductionModeCreateInfo reduction = {.sType = VK_STRUCTURE_TYPE_SAMPLER_REDUCTION_MODE_CREATE_INFO,
    .reductionMode = kind == MAX ? VK_SAMPLER_REDUCTION_MODE_MAX : VK_SAMPLER_REDUCTION_MODE_MIN};
  VkSamplerCustomBorderColorCreateInfoEXT border = {.sType = VK_STRUCTURE_TYPE_SAMPLER_CUSTOM_BORDER_COLOR_CREATE_INFO_EXT,
    .pNext = reduces ? &reduction : NULL, .customBorderColor = {.float32 = {0.25f, 0.5f, 0.75f, 0.125f}}};
  const VkFilter filter = kind == NEAREST ? VK_FILTER_NEAREST : VK_FILTER_LINEAR;
  const VkSamplerAddressMode mode = custom || kind == BLACK ? VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_BORDER : kind == NEAREST ? VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE : VK_SAMPLER_ADDRESS_MODE_REPEAT;
  VkSamplerCreateInfo info = {.sType = VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO, .pNext = custom ? (void *)&border : reduces ? &reduction : NULL, .magFilter = filter, .minFilter = filter,
    .mipmapMode = kind == NEAREST ? VK_SAMPLER_MIPMAP_MODE_NEAREST : VK_SAMPLER_MIPMAP_MODE_LINEAR, .addressModeU = mode, .addressModeV = mode, .addressModeW = mode, .maxLod = LEVELS,
    .borderColor = custom ? VK_BORDER_COLOR_FLOAT_CUSTOM_EXT : VK_BORDER_COLOR_FLOAT_OPAQUE_BLACK};
  VkSampler sampler;
  CHECK(CALL(vkCreateSampler)(device, &info, NULL, &sampler));
  return sampler;
}

/* The bytes of MSL that the driver logs while it compiles */
static off_t logged(void) {
  fflush(stderr);
  return lseek(log_file, 0, SEEK_END);
}

int main(int argc, char **argv) {
  const char *before = getenv("MESA_KK_DEBUG");
  char flags[256];
  snprintf(flags, sizeof flags, "msl%s%s", before ? "," : "", before ? before : "");
  setenv("MESA_KK_DEBUG", flags, 1);
  setenv("MESA_SHADER_CACHE_DISABLE", "true", 1);
  void *driver = argc > 1 ? dlopen(argv[1], RTLD_NOW) : NULL;
  get = driver ? (PFN_vkGetInstanceProcAddr)dlsym(driver, "vk_icdGetInstanceProcAddr") : NULL;
  if (!get) return fprintf(stderr, "usage: samplersplit <libvulkan_kosmickrisp.dylib>\n"), 64;
  char path[] = "/tmp/samplersplit-XXXXXX";
  log_file = mkstemp(path);
  unlink(path);
  dup2(log_file, 2);

  VkApplicationInfo app = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_3};
  VkInstanceCreateInfo instance_info = {.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app};
  CHECK(CALL(vkCreateInstance)(&instance_info, NULL, &instance));
  uint32_t one = 1;
  VkPhysicalDevice physical;
  CHECK(CALL(vkEnumeratePhysicalDevices)(instance, &one, &physical));
  float priority = 1;
  VkDeviceQueueCreateInfo queue_info = {.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueCount = 1, .pQueuePriorities = &priority};
  VkPhysicalDeviceCustomBorderColorFeaturesEXT borders = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_CUSTOM_BORDER_COLOR_FEATURES_EXT, .customBorderColors = VK_TRUE, .customBorderColorWithoutFormat = VK_TRUE};
  VkPhysicalDeviceVulkan12Features f12 = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_FEATURES, .pNext = &borders, .samplerFilterMinmax = VK_TRUE};
  VkPhysicalDeviceFeatures2 features = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, .pNext = &f12, .features = {.shaderSampledImageArrayDynamicIndexing = VK_TRUE}};
  const char *extension = "VK_EXT_custom_border_color";
  VkDeviceCreateInfo device_info = {.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .pNext = &features, .queueCreateInfoCount = 1, .pQueueCreateInfos = &queue_info, .enabledExtensionCount = 1, .ppEnabledExtensionNames = &extension};
  CHECK(CALL(vkCreateDevice)(physical, &device_info, NULL, &device));
  VkQueue queue;
  CALL(vkGetDeviceQueue)(device, 0, 0, &queue);
  VkCommandPoolCreateInfo pool_info = {.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, .flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT};
  VkCommandPool pool;
  CHECK(CALL(vkCreateCommandPool)(device, &pool_info, NULL, &pool));
  VkCommandBufferAllocateInfo allocate = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pool, .commandBufferCount = 1};
  VkCommandBuffer c;
  CHECK(CALL(vkAllocateCommandBuffers)(device, &allocate, &c));

  VkPhysicalDeviceMemoryProperties types;
  CALL(vkGetPhysicalDeviceMemoryProperties)(physical, &types);
  VkBufferCreateInfo buffer_info = {.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = SIZE, .usage = VK_BUFFER_USAGE_STORAGE_BUFFER_BIT | VK_BUFFER_USAGE_TRANSFER_SRC_BIT};
  VkBuffer buffer;
  CHECK(CALL(vkCreateBuffer)(device, &buffer_info, NULL, &buffer));
  VkMemoryRequirements needs;
  CALL(vkGetBufferMemoryRequirements)(device, buffer, &needs);
  const VkMemoryPropertyFlags wanted = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
  uint32_t type = 0;
  while (type < types.memoryTypeCount && !((needs.memoryTypeBits >> type & 1) && (types.memoryTypes[type].propertyFlags & wanted) == wanted)) type++;
  VkMemoryAllocateInfo memory_info = {.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .allocationSize = needs.size, .memoryTypeIndex = type};
  VkDeviceMemory memory;
  CHECK(CALL(vkAllocateMemory)(device, &memory_info, NULL, &memory));
  CHECK(CALL(vkBindBufferMemory)(device, buffer, memory, 0));
  unsigned char *bytes;
  CHECK(CALL(vkMapMemory)(device, memory, 0, VK_WHOLE_SIZE, 0, (void **)&bytes));

  static const struct { const char *name; VkFormat format; uint32_t bytes; float step; } formats[] = {
    {"8 bits", VK_FORMAT_R8G8B8A8_UNORM, 4, 0.01f}, {"4 bits", VK_FORMAT_R4G4B4A4_UNORM_PACK16, 2, 0.04f}};
  enum { FORMATS = sizeof formats / sizeof *formats };
  VkImageView views[FORMATS];
  VkImage images[FORMATS];
  VkImageSubresourceRange ranges[FORMATS];
  for (int f = 0; f < FORMATS; f++) {
    VkImageCreateInfo image_info = {.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, .imageType = VK_IMAGE_TYPE_2D, .format = formats[f].format, .extent = {SIDE, SIDE, 1}, .mipLevels = LEVELS, .arrayLayers = 1,
      .samples = VK_SAMPLE_COUNT_1_BIT, .usage = VK_IMAGE_USAGE_SAMPLED_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT};
    VkImage image;
    CHECK(CALL(vkCreateImage)(device, &image_info, NULL, &image));
    CALL(vkGetImageMemoryRequirements)(device, image, &needs);
    memory_info.allocationSize = needs.size, memory_info.memoryTypeIndex = (uint32_t)__builtin_ctz(needs.memoryTypeBits);
    VkDeviceMemory image_memory;
    CHECK(CALL(vkAllocateMemory)(device, &memory_info, NULL, &image_memory));
    CHECK(CALL(vkBindImageMemory)(device, image, image_memory, 0));
    VkImageViewCreateInfo view_info = {.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, .image = image, .viewType = VK_IMAGE_VIEW_TYPE_2D, .format = image_info.format, .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, LEVELS, 0, 1}};
    CHECK(CALL(vkCreateImageView)(device, &view_info, NULL, &views[f]));
    images[f] = image, ranges[f] = view_info.subresourceRange;
  }
  uint32_t random = 1;
  for (int i = TEXELS; i < SIZE; i++) random = random * 1664525 + 1013904223, bytes[i] = (unsigned char)(random >> 24);

  VkDescriptorPoolSize sizes[] = {{VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, 64}, {VK_DESCRIPTOR_TYPE_SAMPLER, 64 * MOST}, {VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 64}};
  VkDescriptorPoolCreateInfo sets_info = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, .maxSets = 64, .poolSizeCount = 3, .pPoolSizes = sizes};
  VkDescriptorPool sets;
  CHECK(CALL(vkCreateDescriptorPool)(device, &sets_info, NULL, &sets));
  VkShaderModuleCreateInfo module_info = {.sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, .codeSize = sizeof spirv_samplers, .pCode = spirv_samplers};
  VkShaderModule module;
  CHECK(CALL(vkCreateShaderModule)(device, &module_info, NULL, &module));

  VkSampler samplers[KINDS];
  for (int i = 0; i < KINDS; i++) samplers[i] = make_sampler((enum kind)i);
  /* What of the emulation an immutable sampler still needs: 0 nothing, 1 some, 2 all */
  static const struct { const char *name; uint32_t count; enum kind kinds[MOST]; int needs; } cases[] = {
    {"linear", 1, {LINEAR}, 0}, {"nearest", 1, {NEAREST}, 0}, {"min", 1, {MIN}, 1}, {"max", 1, {MAX}, 1}, {"custom border", 1, {CUSTOM}, 1}, {"black border", 1, {BLACK}, 1},
    {"min and a border", 1, {MIN_CUSTOM}, 2}, {"linear, nearest", 2, {LINEAR, NEAREST}, 0}, {"linear, min", 2, {LINEAR, MIN}, 1}, {"nearest, custom border", 2, {NEAREST, CUSTOM}, 1}, {"max, custom border", 2, {MAX, CUSTOM}, 2},
    {"all seven", 7, {LINEAR, NEAREST, MIN, MAX, CUSTOM, BLACK, MIN_CUSTOM}, 2}, {"all seven, turned", 7, {MIN_CUSTOM, BLACK, CUSTOM, MAX, MIN, NEAREST, LINEAR}, 2}};
  static float results[2][READS * MOST][4], plain[READS][4];
  for (int f = 0; f < FORMATS; f++) {
  const VkImage image = images[f];
  const VkImageView view = views[f];
  bool uploaded = false;
  for (unsigned n = 0; n < sizeof cases / sizeof *cases; n++) {
    off_t length[2];
    VkSampler used[MOST];
    for (uint32_t i = 0; i < cases[n].count; i++) used[i] = samplers[cases[n].kinds[i]];
    for (int fixed = 0; fixed < 2; fixed++) {
      VkDescriptorSetLayoutBinding bindings[] = {
        {0, VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL},
        {1, VK_DESCRIPTOR_TYPE_SAMPLER, cases[n].count, VK_SHADER_STAGE_COMPUTE_BIT, fixed ? used : NULL},
        {2, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL}};
      VkDescriptorSetLayoutCreateInfo set_info = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, .bindingCount = 3, .pBindings = bindings};
      VkDescriptorSetLayout set_layout;
      CHECK(CALL(vkCreateDescriptorSetLayout)(device, &set_info, NULL, &set_layout));
      VkPushConstantRange range = {VK_SHADER_STAGE_COMPUTE_BIT, 0, 4};
      VkPipelineLayoutCreateInfo layout_info = {.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, .setLayoutCount = 1, .pSetLayouts = &set_layout, .pushConstantRangeCount = 1, .pPushConstantRanges = &range};
      VkPipelineLayout layout;
      CHECK(CALL(vkCreatePipelineLayout)(device, &layout_info, NULL, &layout));
      VkSpecializationMapEntry entry = {0, 0, 4};
      VkSpecializationInfo constants = {1, &entry, 4, &cases[n].count};
      VkComputePipelineCreateInfo info = {.sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO, .layout = layout,
        .stage = {.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, .stage = VK_SHADER_STAGE_COMPUTE_BIT, .module = module, .pName = "main", .pSpecializationInfo = &constants}};
      /* An empty cache each time: without one the driver takes a text it has met before from the cache of
       * the device, and logs nothing. */
      VkPipelineCacheCreateInfo cache_info = {.sType = VK_STRUCTURE_TYPE_PIPELINE_CACHE_CREATE_INFO};
      VkPipelineCache cache;
      CHECK(CALL(vkCreatePipelineCache)(device, &cache_info, NULL, &cache));
      const off_t start = logged();
      VkPipeline pipeline;
      CHECK(CALL(vkCreateComputePipelines)(device, cache, 1, &info, NULL, &pipeline));
      length[fixed] = logged() - start;

      VkDescriptorSetAllocateInfo set_allocate = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, .descriptorPool = sets, .descriptorSetCount = 1, .pSetLayouts = &set_layout};
      VkDescriptorSet set;
      CHECK(CALL(vkAllocateDescriptorSets)(device, &set_allocate, &set));
      VkDescriptorImageInfo texture = {.imageView = view, .imageLayout = VK_IMAGE_LAYOUT_GENERAL}, sampler_infos[MOST];
      for (uint32_t i = 0; i < cases[n].count; i++) sampler_infos[i] = (VkDescriptorImageInfo){.sampler = used[i]};
      VkDescriptorBufferInfo output = {buffer, 0, TEXELS};
      VkWriteDescriptorSet writes[] = {
        {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = set, .dstBinding = 0, .descriptorCount = 1, .descriptorType = VK_DESCRIPTOR_TYPE_SAMPLED_IMAGE, .pImageInfo = &texture},
        {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = set, .dstBinding = 2, .descriptorCount = 1, .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, .pBufferInfo = &output},
        {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = set, .dstBinding = 1, .descriptorCount = cases[n].count, .descriptorType = VK_DESCRIPTOR_TYPE_SAMPLER, .pImageInfo = sampler_infos}};
      CALL(vkUpdateDescriptorSets)(device, fixed ? 2 : 3, writes, 0, NULL);

      memset(bytes, 0xff, TEXELS);
      CHECK(CALL(vkResetCommandBuffer)(c, 0));
      VkCommandBufferBeginInfo begin = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT};
      CHECK(CALL(vkBeginCommandBuffer)(c, &begin));
      VkMemoryBarrier all = {.sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER, .srcAccessMask = VK_ACCESS_MEMORY_WRITE_BIT, .dstAccessMask = VK_ACCESS_MEMORY_READ_BIT | VK_ACCESS_MEMORY_WRITE_BIT};
      if (!uploaded) {
        VkImageMemoryBarrier to = {.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER, .dstAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT, .newLayout = VK_IMAGE_LAYOUT_GENERAL, .image = image, .subresourceRange = ranges[f]};
        CALL(vkCmdPipelineBarrier)(c, VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT, 0, 0, NULL, 0, NULL, 1, &to);
        VkBufferImageCopy copies[LEVELS];
        VkDeviceSize offset = TEXELS;
        for (uint32_t i = 0; i < LEVELS; i++) {
          copies[i] = (VkBufferImageCopy){.bufferOffset = offset, .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, i, 0, 1}, .imageExtent = {SIDE >> i, SIDE >> i, 1}};
          offset += (VkDeviceSize)(SIDE >> i) * (SIDE >> i) * formats[f].bytes;
        }
        CALL(vkCmdCopyBufferToImage)(c, buffer, image, VK_IMAGE_LAYOUT_GENERAL, LEVELS, copies);
        CALL(vkCmdPipelineBarrier)(c, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, 0, 1, &all, 0, NULL, 0, NULL);
        uploaded = true;
      }
      const uint32_t first = n & 1;
      CALL(vkCmdBindPipeline)(c, VK_PIPELINE_BIND_POINT_COMPUTE, pipeline);
      CALL(vkCmdBindDescriptorSets)(c, VK_PIPELINE_BIND_POINT_COMPUTE, layout, 0, 1, &set, 0, NULL);
      CALL(vkCmdPushConstants)(c, layout, VK_SHADER_STAGE_COMPUTE_BIT, 0, 4, &first);
      CALL(vkCmdDispatch)(c, READS / 64, 1, 1);
      CALL(vkCmdPipelineBarrier)(c, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, 0, 1, &all, 0, NULL, 0, NULL);
      CHECK(CALL(vkEndCommandBuffer)(c));
      VkSubmitInfo submit = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &c};
      CHECK(CALL(vkQueueSubmit)(queue, 1, &submit, VK_NULL_HANDLE));
      CHECK(CALL(vkDeviceWaitIdle)(device));
      memcpy(results[fixed], bytes, TEXELS);
    }

    int differ = 0;
    for (uint32_t i = 0; i < READS * cases[n].count; i++) differ += memcmp(results[0][i], results[1][i], 16) != 0;
    uint32_t sum = 2166136261u;
    for (uint32_t i = 0; i < READS * cases[n].count * 16; i++) sum = (sum ^ ((const unsigned char *)results[0])[i]) * 16777619u;
    printf("%s, %s: %d of %u reads differ with immutable samplers, checksum %08x\n", formats[f].name, cases[n].name, differ, READS * cases[n].count, sum);
    if (differ) FAIL("  WRONG: an immutable sampler reads something else");
    if (!length[0] || !length[1]) FAIL("  WRONG: no shader text in the log");

    /* Both ways could be wrong alike: the first corner is outside of the texture, and a reduction is
     * not the average. */
    if (n == LINEAR) memcpy(plain, results[0], sizeof plain);
    const float step = formats[f].step;
    if (n == CUSTOM || n == MIN_CUSTOM || n == BLACK) {
      const float custom[4] = {0.25f, 0.5f, 0.75f, 0.125f}, black[4] = {0, 0, 0, 1};
      for (int i = 0; i < 4; i++) {
        float off = results[0][0][i] - (n == BLACK ? black : custom)[i];
        if (!(off > -step && off < step)) FAIL("  WRONG: channel %d of the border is %f", i, results[0][0][i]);
      }
    }
    if (n == MIN || n == MAX) {
      int wrong = 0, other = 0;
      for (int i = 0; i < READS; i++) {
        float off = (results[0][i][0] - plain[i][0]) * (n == MIN ? 1 : -1);
        wrong += off > step, other += off < -step;
      }
      if (wrong || !other) FAIL("  WRONG: %d reads are on the wrong side of the average, %d on the right one", wrong, other);
    }
    /* In the mixed cases the read of sampler k is in part (k - first) of the results: the border kinds
     * have to give their border at the first corner there too. */
    if (cases[n].count == 7) {
      const float custom[4] = {0.25f, 0.5f, 0.75f, 0.125f}, black[4] = {0, 0, 0, 1};
      for (uint32_t k = 0; k < 7; k++) {
        const enum kind kind = cases[n].kinds[(k + (n & 1)) % 7];
        if (kind != CUSTOM && kind != BLACK && kind != MIN_CUSTOM) continue;
        for (int i = 0; i < 4; i++) {
          float off = results[0][k * READS][i] - (kind == BLACK ? black : custom)[i];
          if (!(off > -step && off < step)) FAIL("  WRONG: sampler %u of the mix has %f in channel %d of the border", k, results[0][k * READS][i], i);
        }
      }
    }
  }
  }
  return failures != 0;
}
