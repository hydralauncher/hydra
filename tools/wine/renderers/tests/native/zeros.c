/* Does KosmicKrisp keep the sign of a zero wherever it shows?
 *
 *   zeros <libvulkan_kosmickrisp.dylib>
 *
 * Metal's min and max do not order zeros, so the driver adds a guard to each in a shader that wants
 * to keep signed zeros, and leaves it out where nothing can see the sign. This runs one shader with
 * and without that optimization (MESA_KK_DEBUG=no_fp_math_ctrl), each in a process of its own, and
 * compares every bit; only NaNs may differ in theirs. The two shader texts have to differ in length,
 * or the runs prove nothing. Ends with 0 if all is well, and prints what is not. */
#include <dlfcn.h>
#include <math.h>
#include <spawn.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan.h>
#define alignas(n)
#include "../shaders/vulkan.h"

enum { PER = 16, FIRST = 64, INPUTS = 14, WORDS = FIRST + INPUTS * INPUTS * PER };
static const uint32_t inputs[INPUTS] = {
  0x00000000, 0x80000000, 0x3f800000, 0xbf800000, 0x3f000000, 0xbf000000, 0x42280000, 0xc2280000,
  0x00800000, 0x80800000, 0x7f7fffff, 0xff7fffff, 0x7f800000, 0xff800000};
static const char *const names[PER] = {"min", "max", "1 / min", "1 / max", "min * b", "max + -0", "min or max", "-min(-a)", "max(min, 0)",
  "min < 0", "max == 0", "exp2(min)", "abs(max)", "min + 1", "cos(max)", "clamp(min)"};

#define CALL(name) ((PFN_##name)get(instance, #name))
#define CHECK(x) do { VkResult r_ = (x); if (r_ != VK_SUCCESS) { fprintf(stderr, "%s: %d\n", #x, r_); _exit(2); } } while (0)

/* The child: writes the results to file descriptor 3 and the driver's shader text to stderr */
static int work(const char *path) {
  void *driver = dlopen(path, RTLD_NOW);
  PFN_vkGetInstanceProcAddr get = driver ? (PFN_vkGetInstanceProcAddr)dlsym(driver, "vk_icdGetInstanceProcAddr") : NULL;
  if (!get) return 64;
  VkInstance instance = VK_NULL_HANDLE;
  VkApplicationInfo app = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_3};
  VkInstanceCreateInfo instance_info = {.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app};
  CHECK(CALL(vkCreateInstance)(&instance_info, NULL, &instance));
  uint32_t one = 1;
  VkPhysicalDevice physical;
  CHECK(CALL(vkEnumeratePhysicalDevices)(instance, &one, &physical));
  VkPhysicalDeviceVulkan12Properties p12 = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_2_PROPERTIES};
  VkPhysicalDeviceProperties2 properties = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PROPERTIES_2, .pNext = &p12};
  CALL(vkGetPhysicalDeviceProperties2)(physical, &properties);
  if (!p12.shaderSignedZeroInfNanPreserveFloat32) return 3;
  float priority = 1;
  VkDeviceQueueCreateInfo queue_info = {.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueCount = 1, .pQueuePriorities = &priority};
  VkDeviceCreateInfo device_info = {.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .queueCreateInfoCount = 1, .pQueueCreateInfos = &queue_info};
  VkDevice device;
  CHECK(CALL(vkCreateDevice)(physical, &device_info, NULL, &device));
  VkQueue queue;
  CALL(vkGetDeviceQueue)(device, 0, 0, &queue);

  VkBufferCreateInfo buffer_info = {.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = WORDS * 4, .usage = VK_BUFFER_USAGE_STORAGE_BUFFER_BIT};
  VkBuffer buffer;
  CHECK(CALL(vkCreateBuffer)(device, &buffer_info, NULL, &buffer));
  VkMemoryRequirements needs;
  CALL(vkGetBufferMemoryRequirements)(device, buffer, &needs);
  VkPhysicalDeviceMemoryProperties types;
  CALL(vkGetPhysicalDeviceMemoryProperties)(physical, &types);
  const VkMemoryPropertyFlags wanted = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
  uint32_t type = 0, *words;
  while (type < types.memoryTypeCount && !((needs.memoryTypeBits >> type & 1) && (types.memoryTypes[type].propertyFlags & wanted) == wanted)) type++;
  VkMemoryAllocateInfo memory_info = {.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .allocationSize = needs.size, .memoryTypeIndex = type};
  VkDeviceMemory memory;
  CHECK(CALL(vkAllocateMemory)(device, &memory_info, NULL, &memory));
  CHECK(CALL(vkBindBufferMemory)(device, buffer, memory, 0));
  CHECK(CALL(vkMapMemory)(device, memory, 0, VK_WHOLE_SIZE, 0, (void **)&words));
  memset(words, 0x55, WORDS * 4);
  memcpy(words, inputs, sizeof inputs);

  VkDescriptorSetLayoutBinding binding = {0, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, VK_SHADER_STAGE_COMPUTE_BIT, NULL};
  VkDescriptorSetLayoutCreateInfo set_info = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, .bindingCount = 1, .pBindings = &binding};
  VkDescriptorSetLayout set_layout;
  CHECK(CALL(vkCreateDescriptorSetLayout)(device, &set_info, NULL, &set_layout));
  VkPushConstantRange range = {VK_SHADER_STAGE_COMPUTE_BIT, 0, 8};
  VkPipelineLayoutCreateInfo layout_info = {.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, .setLayoutCount = 1, .pSetLayouts = &set_layout, .pushConstantRangeCount = 1, .pPushConstantRanges = &range};
  VkPipelineLayout layout;
  CHECK(CALL(vkCreatePipelineLayout)(device, &layout_info, NULL, &layout));
  VkDescriptorPoolSize size = {VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1};
  VkDescriptorPoolCreateInfo sets_info = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, .maxSets = 1, .poolSizeCount = 1, .pPoolSizes = &size};
  VkDescriptorPool sets;
  CHECK(CALL(vkCreateDescriptorPool)(device, &sets_info, NULL, &sets));
  VkDescriptorSetAllocateInfo set_allocate = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, .descriptorPool = sets, .descriptorSetCount = 1, .pSetLayouts = &set_layout};
  VkDescriptorSet set;
  CHECK(CALL(vkAllocateDescriptorSets)(device, &set_allocate, &set));
  VkDescriptorBufferInfo all = {buffer, 0, VK_WHOLE_SIZE};
  VkWriteDescriptorSet write_set = {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = set, .descriptorCount = 1, .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, .pBufferInfo = &all};
  CALL(vkUpdateDescriptorSets)(device, 1, &write_set, 0, NULL);
  VkShaderModuleCreateInfo module_info = {.sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, .codeSize = sizeof spirv_zeros, .pCode = spirv_zeros};
  VkComputePipelineCreateInfo info = {.sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO, .layout = layout,
    .stage = {.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, .stage = VK_SHADER_STAGE_COMPUTE_BIT, .pName = "main"}};
  CHECK(CALL(vkCreateShaderModule)(device, &module_info, NULL, &info.stage.module));
  VkPipeline pipeline;
  CHECK(CALL(vkCreateComputePipelines)(device, VK_NULL_HANDLE, 1, &info, NULL, &pipeline));

  VkCommandPoolCreateInfo pool_info = {.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO};
  VkCommandPool pool;
  CHECK(CALL(vkCreateCommandPool)(device, &pool_info, NULL, &pool));
  VkCommandBufferAllocateInfo allocate = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pool, .commandBufferCount = 1};
  VkCommandBuffer c;
  CHECK(CALL(vkAllocateCommandBuffers)(device, &allocate, &c));
  VkCommandBufferBeginInfo begin = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
  CHECK(CALL(vkBeginCommandBuffer)(c, &begin));
  const uint32_t push[] = {INPUTS, FIRST};
  CALL(vkCmdBindPipeline)(c, VK_PIPELINE_BIND_POINT_COMPUTE, pipeline);
  CALL(vkCmdBindDescriptorSets)(c, VK_PIPELINE_BIND_POINT_COMPUTE, layout, 0, 1, &set, 0, NULL);
  CALL(vkCmdPushConstants)(c, layout, VK_SHADER_STAGE_COMPUTE_BIT, 0, sizeof push, push);
  CALL(vkCmdDispatch)(c, (INPUTS * INPUTS + 63) / 64, 1, 1);
  VkMemoryBarrier done = {.sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER, .srcAccessMask = VK_ACCESS_SHADER_WRITE_BIT, .dstAccessMask = VK_ACCESS_HOST_READ_BIT};
  CALL(vkCmdPipelineBarrier)(c, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, VK_PIPELINE_STAGE_HOST_BIT, 0, 1, &done, 0, NULL, 0, NULL);
  CHECK(CALL(vkEndCommandBuffer)(c));
  VkSubmitInfo submit = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &c};
  CHECK(CALL(vkQueueSubmit)(queue, 1, &submit, VK_NULL_HANDLE));
  CHECK(CALL(vkQueueWaitIdle)(queue));
  return write(3, words, WORDS * 4) == WORDS * 4 ? 0 : 2;
}

static long run(const char *self, const char *driver, const char *flags, uint32_t *words) {
  FILE *results = tmpfile(), *text = tmpfile();
  if (!results || !text) return perror("tmpfile"), -1;
  setenv("MESA_KK_DEBUG", flags, 1);
  setenv("MESA_SHADER_CACHE_DISABLE", "true", 1);
  posix_spawn_file_actions_t actions;
  posix_spawn_file_actions_init(&actions);
  posix_spawn_file_actions_adddup2(&actions, fileno(text), 2);
  posix_spawn_file_actions_adddup2(&actions, fileno(results), 3);
  extern char **environ;
  char *arguments[] = {(char *)self, (char *)driver, (char *)"--work", NULL};
  pid_t child;
  int status = -1;
  if (posix_spawn(&child, self, &actions, NULL, arguments, environ) || waitpid(child, &status, 0) != child || status) {
    printf("%s: the shader did not run, status %d%s\n", flags, status, WIFEXITED(status) && WEXITSTATUS(status) == 3 ? ": the driver does not offer signed zeros" : "");
    return -1;
  }
  rewind(results);
  if (fread(words, 4, WORDS, results) != WORDS) return printf("%s: no results\n", flags), -1;
  fseek(text, 0, SEEK_END);
  return ftell(text);
}

int main(int argc, char **argv) {
  if (argc < 2) return fprintf(stderr, "usage: zeros <libvulkan_kosmickrisp.dylib>\n"), 64;
  if (argc > 2 && !strcmp(argv[2], "--work")) return work(argv[1]);
  static uint32_t with[WORDS], without[WORDS];
  const long shorter = run(argv[0], argv[1], "msl", with), longer = run(argv[0], argv[1], "msl,no_fp_math_ctrl", without);
  if (shorter < 0 || longer < 0) return 2;
  int failures = 0;
  printf("shader text of %ld bytes, %ld without the optimization\n", shorter, longer);
  if (shorter >= longer) failures++, printf("  WRONG: it changes nothing, so this proves nothing\n");
  for (int i = 0; i < INPUTS * INPUTS; i++)
    for (int k = 0; k < PER; k++) {
      const uint32_t x = with[FIRST + i * PER + k], y = without[FIRST + i * PER + k];
      float a, b, fx, fy;
      memcpy(&a, &inputs[i % INPUTS], 4), memcpy(&b, &inputs[i / INPUTS], 4), memcpy(&fx, &x, 4), memcpy(&fy, &y, 4);
      if (x != y && !(isnan(fx) && isnan(fy))) failures++, printf("  WRONG: %s of %g and %g is %g (%08x), and %g (%08x) without the optimization\n", names[k], a, b, fx, x, fy, y);
      /* Where C has only one answer, both could still be wrong alike. */
      if (k < 2 && (a != 0 || b != 0 || signbit(a) == signbit(b))) {
        const float right = k ? fmaxf(a, b) : fminf(a, b);
        if (memcmp(&right, &x, 4)) failures++, printf("  WRONG: %s of %g and %g is %g\n", names[k], a, b, fx);
      }
    }
  printf("%d inputs, %d results each, %d wrong\n", INPUTS * INPUTS, PER, failures);
  return failures != 0;
}
