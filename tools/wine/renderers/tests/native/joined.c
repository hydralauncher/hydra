/* What do joined loads of neighbouring words cost, from uniform and from storage buffers?
 *
 *   joined <libvulkan_kosmickrisp.dylib>
 *
 * Prints the best time of a shader that loads four words in a row, for each kind of buffer, at
 * offsets that are known and at others. MESA_KK_DEBUG=no_joined_loads and join_constant_loads change
 * what the driver joins; compare the runs. Also computes all results on the CPU, and ends with 1 if
 * any is another. */
#include <dlfcn.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan.h>
#define alignas(n)
#include "../shaders/vulkan.h"

enum { WORDS = 4096, THREADS = 65536, ROUNDS = 2048, TRIES = 12, OUTPUT = WORDS * 4, SIZE = OUTPUT + THREADS * 4 };

static PFN_vkGetInstanceProcAddr get;
static VkInstance instance;
#define CALL(name) ((PFN_##name)get(instance, #name))
#define CHECK(x) do { VkResult r_ = (x); if (r_ != VK_SUCCESS) { fprintf(stderr, "%s: %d\n", #x, r_); exit(2); } } while (0)

int main(int argc, char **argv) {
  setenv("MESA_SHADER_CACHE_DISABLE", "true", 1);
  void *driver = argc > 1 ? dlopen(argv[1], RTLD_NOW) : NULL;
  get = driver ? (PFN_vkGetInstanceProcAddr)dlsym(driver, "vk_icdGetInstanceProcAddr") : NULL;
  if (!get) return fprintf(stderr, "usage: joined <libvulkan_kosmickrisp.dylib>\n"), 64;
  VkApplicationInfo app = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_3};
  VkInstanceCreateInfo instance_info = {.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app};
  CHECK(CALL(vkCreateInstance)(&instance_info, NULL, &instance));
  uint32_t one = 1;
  VkPhysicalDevice physical;
  CHECK(CALL(vkEnumeratePhysicalDevices)(instance, &one, &physical));
  float priority = 1;
  VkDeviceQueueCreateInfo queue_info = {.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueCount = 1, .pQueuePriorities = &priority};
  /* As vkd3d-proton asks for it: with a check of every load against the end of the buffer */
  VkPhysicalDeviceRobustness2FeaturesEXT robust = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_ROBUSTNESS_2_FEATURES_EXT, .robustBufferAccess2 = VK_TRUE};
  VkPhysicalDeviceVulkan12Features f12 = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_FEATURES, .pNext = &robust, .scalarBlockLayout = VK_TRUE};
  VkPhysicalDeviceFeatures2 features = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, .pNext = &f12, .features = {.robustBufferAccess = VK_TRUE}};
  const char *extension = "VK_EXT_robustness2";
  VkDeviceCreateInfo device_info = {.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .pNext = &features, .queueCreateInfoCount = 1, .pQueueCreateInfos = &queue_info, .enabledExtensionCount = 1, .ppEnabledExtensionNames = &extension};
  VkDevice device;
  CHECK(CALL(vkCreateDevice)(physical, &device_info, NULL, &device));
  VkQueue queue;
  CALL(vkGetDeviceQueue)(device, 0, 0, &queue);

  VkBufferCreateInfo buffer_info = {.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = SIZE, .usage = VK_BUFFER_USAGE_STORAGE_BUFFER_BIT | VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT};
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
  CHECK(CALL(vkAllocateMemory)(device, &memory_info, NULL, &memory));
  CHECK(CALL(vkBindBufferMemory)(device, buffer, memory, 0));
  uint32_t *words;
  CHECK(CALL(vkMapMemory)(device, memory, 0, VK_WHOLE_SIZE, 0, (void **)&words));
  for (uint32_t i = 0; i < WORDS; i++) words[i] = i * 2654435761u;

  VkDescriptorSetLayoutBinding bindings[] = {{0, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL}, {1, VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER, 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL}, {2, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL}};
  VkDescriptorSetLayoutCreateInfo set_info = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, .bindingCount = 3, .pBindings = bindings};
  VkDescriptorSetLayout set_layout;
  CHECK(CALL(vkCreateDescriptorSetLayout)(device, &set_info, NULL, &set_layout));
  VkPushConstantRange range = {VK_SHADER_STAGE_COMPUTE_BIT, 0, 4};
  VkPipelineLayoutCreateInfo layout_info = {.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, .setLayoutCount = 1, .pSetLayouts = &set_layout, .pushConstantRangeCount = 1, .pPushConstantRanges = &range};
  VkPipelineLayout layout;
  CHECK(CALL(vkCreatePipelineLayout)(device, &layout_info, NULL, &layout));
  VkDescriptorPoolSize sizes[] = {{VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 2}, {VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER, 1}};
  VkDescriptorPoolCreateInfo sets_info = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, .maxSets = 1, .poolSizeCount = 2, .pPoolSizes = sizes};
  VkDescriptorPool sets;
  CHECK(CALL(vkCreateDescriptorPool)(device, &sets_info, NULL, &sets));
  VkDescriptorSetAllocateInfo set_allocate = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, .descriptorPool = sets, .descriptorSetCount = 1, .pSetLayouts = &set_layout};
  VkDescriptorSet set;
  CHECK(CALL(vkAllocateDescriptorSets)(device, &set_allocate, &set));
  VkDescriptorBufferInfo places[] = {{buffer, OUTPUT, THREADS * 4}, {buffer, 0, OUTPUT}, {buffer, 0, OUTPUT}};
  VkWriteDescriptorSet writes[3];
  for (uint32_t i = 0; i < 3; i++)
    writes[i] = (VkWriteDescriptorSet){.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = set, .dstBinding = i, .descriptorCount = 1, .descriptorType = bindings[i].descriptorType, .pBufferInfo = &places[i]};
  CALL(vkUpdateDescriptorSets)(device, 3, writes, 0, NULL);
  VkShaderModuleCreateInfo module_info = {.sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, .codeSize = sizeof spirv_joined, .pCode = spirv_joined};
  VkShaderModule module;
  CHECK(CALL(vkCreateShaderModule)(device, &module_info, NULL, &module));
  VkCommandPoolCreateInfo pool_info = {.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, .flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT};
  VkCommandPool pool;
  CHECK(CALL(vkCreateCommandPool)(device, &pool_info, NULL, &pool));
  VkCommandBufferAllocateInfo allocate = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pool, .commandBufferCount = 1};
  VkCommandBuffer c;
  CHECK(CALL(vkAllocateCommandBuffers)(device, &allocate, &c));

  int failures = 0;
  for (uint32_t kind = 0; kind < 4; kind++) {
    VkBool32 values[] = {kind & 1, kind >> 1};
    VkSpecializationMapEntry entries[] = {{0, 0, 4}, {1, 4, 4}};
    VkSpecializationInfo constants = {2, entries, sizeof values, values};
    VkComputePipelineCreateInfo info = {.sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO, .layout = layout,
      .stage = {.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, .stage = VK_SHADER_STAGE_COMPUTE_BIT, .module = module, .pName = "main", .pSpecializationInfo = &constants}};
    VkPipeline pipeline;
    CHECK(CALL(vkCreateComputePipelines)(device, VK_NULL_HANDLE, 1, &info, NULL, &pipeline));
    const uint32_t rounds = ROUNDS;
    uint64_t best = UINT64_MAX;
    for (int i = 0; i < TRIES; i++) {
      VkCommandBufferBeginInfo begin = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
      CHECK(CALL(vkBeginCommandBuffer)(c, &begin));
      CALL(vkCmdBindPipeline)(c, VK_PIPELINE_BIND_POINT_COMPUTE, pipeline);
      CALL(vkCmdBindDescriptorSets)(c, VK_PIPELINE_BIND_POINT_COMPUTE, layout, 0, 1, &set, 0, NULL);
      CALL(vkCmdPushConstants)(c, layout, VK_SHADER_STAGE_COMPUTE_BIT, 0, 4, &rounds);
      CALL(vkCmdDispatch)(c, THREADS / 64, 1, 1);
      CHECK(CALL(vkEndCommandBuffer)(c));
      VkSubmitInfo submit = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &c};
      const uint64_t start = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
      CHECK(CALL(vkQueueSubmit)(queue, 1, &submit, VK_NULL_HANDLE));
      CHECK(CALL(vkQueueWaitIdle)(queue));
      const uint64_t time = clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - start;
      if (time < best) best = time;
    }
    uint32_t wrong = 0;
    for (uint32_t i = 0; i < THREADS; i++) {
      uint32_t sum = i, at = i * 97;
      for (uint32_t r = 0; r < ROUNDS; r++) {
        const uint32_t k = values[1] ? 64 : at & 4092;
        sum = sum * 5 + (words[k] ^ (words[k + 1] + words[k + 2]) ^ words[k + 3]) + r;
        at = at * 5 + 4;
      }
      wrong += words[WORDS + i] != sum;
    }
    printf("%s buffer, %s offsets: %.3f ms, %u wrong results\n", values[0] ? "uniform" : "storage", values[1] ? "known" : "changing", best / 1e6, wrong);
    failures += wrong != 0;
  }
  return failures != 0;
}
