/* Does KosmicKrisp give the memory of command buffers back? A Metal command allocator keeps every
 * command that was recorded into it until it is reset, and after that the size of the largest work,
 * in memory that Metal does not count.
 *
 *   allocators <libvulkan_kosmickrisp.dylib>
 *
 * Records one large command buffer in each of many pools, as a game does while it loads, then small
 * ones, with and without a budget. Then the same large one over and over, as a game does in every
 * frame, submitting it and resetting the pool or only the command buffer. And pools that take turns
 * with small work, of which one after the other gets a large command buffer: what is shared between
 * pools must not end with every allocator at the size of the largest work. Last, whether the work
 * keeps its order in a command buffer so long that the driver goes on in another one: every step
 * reads what the one before it wrote. */
#include <dlfcn.h>
#include <mach/mach.h>
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <time.h>
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan.h>

enum { POOLS = 48, LARGE = 20000, SMALL = 20, ROUNDS = 8, BUDGET_MB = 64, FRAMES = 60, EARLY = 5, EACH = 24, THREADS = 4, TURNS = 10 * POOLS, RARE = 5, STEPS = 30000, PASSES = 1000, SIDE = 32 };

#define CALL(name) ((PFN_##name)get(instance, #name))
#define CHECK(x) do { VkResult r_ = (x); if (r_ != VK_SUCCESS) { fprintf(stderr, "%s: %d\n", #x, r_); exit(2); } } while (0)

/* Without what malloc keeps, which changes from run to run */
static double graphics_mb(void) {
  task_vm_info_data_t info;
  mach_msg_type_number_t count = TASK_VM_INFO_COUNT;
  task_info(mach_task_self(), TASK_VM_INFO, (task_info_t)&info, &count);
  return info.ledger_tag_graphics_footprint / 1048576.0;
}

/* Of all threads, in the program and in the kernel, which clears new memory */
static double cpu_ms(void) {
  struct rusage use;
  getrusage(RUSAGE_SELF, &use);
  return (use.ru_utime.tv_sec + use.ru_stime.tv_sec) * 1e3 + (use.ru_utime.tv_usec + use.ru_stime.tv_usec) / 1e3;
}

static double footprint_mb(void) {
  task_vm_info_data_t info;
  mach_msg_type_number_t count = TASK_VM_INFO_COUNT;
  task_info(mach_task_self(), TASK_VM_INFO, (task_info_t)&info, &count);
  return info.phys_footprint / 1048576.0;
}

/* One of the threads that record at the same time, each into pools of its own */
struct recorder {
  VkDevice device;
  VkBuffer buffer;
  VkCommandPool *pools;
  PFN_vkAllocateCommandBuffers allocate;
  PFN_vkResetCommandPool reset;
  PFN_vkBeginCommandBuffer begin;
  PFN_vkCmdCopyBuffer copy;
  PFN_vkEndCommandBuffer end;
};

static void *record(void *argument) {
  struct recorder *r = argument;
  VkCommandBuffer used[POOLS / THREADS][EACH];
  for (int i = 0; i < POOLS / THREADS; i++) {
    VkCommandBufferAllocateInfo allocate = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = r->pools[i], .commandBufferCount = EACH};
    CHECK(r->allocate(r->device, &allocate, used[i]));
  }
  for (int turn = 0; turn < 40 * POOLS; turn++) {
    int i = turn % (POOLS / THREADS);
    CHECK(r->reset(r->device, r->pools[i], 0));
    for (int n = 0; n < 1 + turn * 7 % EACH; n++) {
      VkCommandBufferBeginInfo begin = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
      VkBufferCopy region = {.srcOffset = 0, .dstOffset = 32768, .size = 16};
      CHECK(r->begin(used[i][n], &begin));
      for (int c = 0; c < 50; c++) r->copy(used[i][n], r->buffer, r->buffer, 1, &region);
      CHECK(r->end(used[i][n]));
    }
  }
  return NULL;
}

/* The number of wrong results, first of copies and then of render passes and copies in turn */
static int order(PFN_vkGetInstanceProcAddr get, VkInstance instance, VkPhysicalDevice physical, VkDevice device, VkQueue work, VkCommandBuffer commands) {
  VkPhysicalDeviceMemoryProperties types;
  CALL(vkGetPhysicalDeviceMemoryProperties)(physical, &types);
  uint32_t type = 0;
  VkMemoryPropertyFlags wanted = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
  while (type < types.memoryTypeCount && (types.memoryTypes[type].propertyFlags & wanted) != wanted) type++;
  VkBufferCreateInfo buffer_info = {.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = 4 * (STEPS + 1 + PASSES), .usage = VK_BUFFER_USAGE_TRANSFER_SRC_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT};
  VkBuffer buffer;
  CHECK(CALL(vkCreateBuffer)(device, &buffer_info, NULL, &buffer));
  VkMemoryRequirements needs;
  CALL(vkGetBufferMemoryRequirements)(device, buffer, &needs);
  VkMemoryAllocateInfo memory_info = {.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .allocationSize = needs.size, .memoryTypeIndex = type};
  VkDeviceMemory memory;
  CHECK(CALL(vkAllocateMemory)(device, &memory_info, NULL, &memory));
  CHECK(CALL(vkBindBufferMemory)(device, buffer, memory, 0));
  uint32_t *values;
  CHECK(CALL(vkMapMemory)(device, memory, 0, VK_WHOLE_SIZE, 0, (void **)&values));
  memset(values, 0, buffer_info.size);
  values[0] = 0x12345678;

  VkImageCreateInfo image_info = {.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, .imageType = VK_IMAGE_TYPE_2D, .format = VK_FORMAT_R8G8B8A8_UNORM, .extent = {SIDE, SIDE, 1}, .mipLevels = 1, .arrayLayers = 1, .samples = VK_SAMPLE_COUNT_1_BIT, .usage = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT};
  VkImage image;
  CHECK(CALL(vkCreateImage)(device, &image_info, NULL, &image));
  CALL(vkGetImageMemoryRequirements)(device, image, &needs);
  memory_info.allocationSize = needs.size;
  memory_info.memoryTypeIndex = (uint32_t)__builtin_ctz(needs.memoryTypeBits);
  VkDeviceMemory image_memory;
  CHECK(CALL(vkAllocateMemory)(device, &memory_info, NULL, &image_memory));
  CHECK(CALL(vkBindImageMemory)(device, image, image_memory, 0));
  VkImageSubresourceRange whole = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1};
  VkImageViewCreateInfo view_info = {.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, .image = image, .viewType = VK_IMAGE_VIEW_TYPE_2D, .format = image_info.format, .subresourceRange = whole};
  VkImageView view;
  CHECK(CALL(vkCreateImageView)(device, &view_info, NULL, &view));

  PFN_vkCmdPipelineBarrier barrier = CALL(vkCmdPipelineBarrier);
  PFN_vkCmdCopyBuffer copy = CALL(vkCmdCopyBuffer);
  PFN_vkCmdCopyImageToBuffer read = CALL(vkCmdCopyImageToBuffer);
  PFN_vkCmdBeginRendering begin_pass = CALL(vkCmdBeginRendering);
  PFN_vkCmdEndRendering end_pass = CALL(vkCmdEndRendering);
  PFN_vkCmdClearAttachments clear = CALL(vkCmdClearAttachments);
  VkCommandBufferBeginInfo begin = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
  CHECK(CALL(vkBeginCommandBuffer)(commands, &begin));
  VkImageMemoryBarrier first = {.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER, .dstAccessMask = VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT, .newLayout = VK_IMAGE_LAYOUT_GENERAL, .image = image, .subresourceRange = whole};
  barrier(commands, VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT, VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT, 0, 0, NULL, 0, NULL, 1, &first);
  VkMemoryBarrier copied = {.sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER, .srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT, .dstAccessMask = VK_ACCESS_TRANSFER_READ_BIT};
  for (int i = 0; i < STEPS; i++) {
    VkBufferCopy region = {.srcOffset = 4 * i, .dstOffset = 4 * (i + 1), .size = 4};
    copy(commands, buffer, buffer, 1, &region);
    barrier(commands, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT, 0, 1, &copied, 0, NULL, 0, NULL);
  }
  /* Each pass clears one pixel to its number and keeps the others, and the copy after it reads the
     pixel of the pass before, so that a pass has to have loaded what the last one stored. */
  VkMemoryBarrier drawn = {.sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER, .srcAccessMask = VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT, .dstAccessMask = VK_ACCESS_TRANSFER_READ_BIT};
  VkMemoryBarrier taken = {.sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER, .srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT, .dstAccessMask = VK_ACCESS_COLOR_ATTACHMENT_READ_BIT | VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT};
  for (int i = 0; i < PASSES; i++) {
    VkRenderingAttachmentInfo target = {.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, .imageView = view, .imageLayout = VK_IMAGE_LAYOUT_GENERAL, .loadOp = i ? VK_ATTACHMENT_LOAD_OP_LOAD : VK_ATTACHMENT_LOAD_OP_CLEAR, .storeOp = VK_ATTACHMENT_STORE_OP_STORE};
    VkRenderingInfo pass = {.sType = VK_STRUCTURE_TYPE_RENDERING_INFO, .renderArea = {{0, 0}, {SIDE, SIDE}}, .layerCount = 1, .colorAttachmentCount = 1, .pColorAttachments = &target};
    int number = i + 1, before = i ? i - 1 : 0;
    VkClearAttachment color = {.aspectMask = VK_IMAGE_ASPECT_COLOR_BIT, .clearValue.color.float32 = {(number & 255) / 255.0f, (number >> 8) / 255.0f, 0, 1}};
    VkClearRect pixel = {.rect = {{i % SIDE, i / SIDE}, {1, 1}}, .layerCount = 1};
    begin_pass(commands, &pass);
    clear(commands, 1, &color, 1, &pixel);
    end_pass(commands);
    barrier(commands, VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT, 0, 1, &drawn, 0, NULL, 0, NULL);
    VkBufferImageCopy region = {.bufferOffset = 4 * (STEPS + 1 + i), .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1}, .imageOffset = {before % SIDE, before / SIDE, 0}, .imageExtent = {1, 1, 1}};
    read(commands, image, VK_IMAGE_LAYOUT_GENERAL, buffer, 1, &region);
    barrier(commands, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT, 0, 1, &taken, 0, NULL, 0, NULL);
  }
  CHECK(CALL(vkEndCommandBuffer)(commands));
  VkSubmitInfo submit = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &commands};
  CHECK(CALL(vkQueueSubmit)(work, 1, &submit, VK_NULL_HANDLE));
  CHECK(CALL(vkQueueWaitIdle)(work));
  int copies = 0, passes = 0;
  for (int i = 1; i <= STEPS; i++) copies += values[i] != 0x12345678;
  for (int i = 0; i < PASSES; i++) passes += values[STEPS + 1 + i] != (0xff000000u | (uint32_t)(i ? i : 1));
  printf("%d %d\n", copies, passes);
  return 0;
}

static int measure(const char *driver, const char *what) {
  void *library = dlopen(driver, RTLD_NOW);
  PFN_vkGetInstanceProcAddr get = library ? (PFN_vkGetInstanceProcAddr)dlsym(library, "vk_icdGetInstanceProcAddr") : NULL;
  if (!get) { fprintf(stderr, "%s\n", dlerror()); return 2; }
  VkInstance instance = VK_NULL_HANDLE;
  VkApplicationInfo application = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_3};
  VkInstanceCreateInfo instance_info = {.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &application};
  CHECK(CALL(vkCreateInstance)(&instance_info, NULL, &instance));
  uint32_t count = 1;
  VkPhysicalDevice physical;
  CALL(vkEnumeratePhysicalDevices)(instance, &count, &physical);
  float priority = 1;
  VkDeviceQueueCreateInfo queue = {.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueCount = 1, .pQueuePriorities = &priority};
  VkPhysicalDeviceVulkan13Features features = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES, .dynamicRendering = VK_TRUE};
  VkDeviceCreateInfo device_info = {.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .pNext = &features, .queueCreateInfoCount = 1, .pQueueCreateInfos = &queue};
  VkDevice device;
  CHECK(CALL(vkCreateDevice)(physical, &device_info, NULL, &device));

  VkQueue work;
  CALL(vkGetDeviceQueue)(device, 0, 0, &work);

  VkBufferCreateInfo buffer_info = {.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = 65536, .usage = VK_BUFFER_USAGE_TRANSFER_SRC_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT};
  VkBuffer buffer;
  CHECK(CALL(vkCreateBuffer)(device, &buffer_info, NULL, &buffer));
  VkMemoryRequirements needs;
  CALL(vkGetBufferMemoryRequirements)(device, buffer, &needs);
  VkMemoryAllocateInfo memory_info = {.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .allocationSize = needs.size, .memoryTypeIndex = (uint32_t)__builtin_ctz(needs.memoryTypeBits)};
  VkDeviceMemory memory;
  CHECK(CALL(vkAllocateMemory)(device, &memory_info, NULL, &memory));
  CHECK(CALL(vkBindBufferMemory)(device, buffer, memory, 0));

  VkCommandPool pools[POOLS];
  VkCommandBuffer commands[POOLS];
  for (int i = 0; i < POOLS; i++) {
    VkCommandPoolCreateInfo pool = {.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, .flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT};
    CHECK(CALL(vkCreateCommandPool)(device, &pool, NULL, &pools[i]));
    VkCommandBufferAllocateInfo allocate = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pools[i], .commandBufferCount = 1};
    CHECK(CALL(vkAllocateCommandBuffers)(device, &allocate, &commands[i]));
  }
  PFN_vkCmdCopyBuffer copy = CALL(vkCmdCopyBuffer);
  PFN_vkBeginCommandBuffer begin_commands = CALL(vkBeginCommandBuffer);
  PFN_vkEndCommandBuffer end_commands = CALL(vkEndCommandBuffer);
  if (!strcmp(what, "order")) return order(get, instance, physical, device, work, commands[0]);
  double start = footprint_mb(), peak = 0;
  if (!strcmp(what, "threads")) {
    pthread_t threads[THREADS];
    struct recorder recorders[THREADS];
    for (int i = 0; i < THREADS; i++) {
      recorders[i] = (struct recorder){device, buffer, pools + i * (POOLS / THREADS), CALL(vkAllocateCommandBuffers), CALL(vkResetCommandPool), begin_commands, copy, end_commands};
      pthread_create(&threads[i], NULL, record, &recorders[i]);
    }
    for (int i = 0; i < THREADS; i++) pthread_join(threads[i], NULL);
    for (int i = 0; i < POOLS; i++) CALL(vkDestroyCommandPool)(device, pools[i], NULL);
    CALL(vkFreeMemory)(device, memory, NULL);
    CALL(vkDestroyBuffer)(device, buffer, NULL);
    CALL(vkDestroyDevice)(device, NULL);
    printf("%.0f %.0f\n", start, footprint_mb());
    return 0;
  }
  if (!strcmp(what, "turns")) {
    /* Pools that take turns, as in an engine that records with many of them: only three frames are
       in use at a time. The first turn of the pools is when the memory may grow. */
    VkCommandBuffer many[POOLS][EACH];
    for (int i = 0; i < POOLS; i++) {
      VkCommandBufferAllocateInfo allocate = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pools[i], .commandBufferCount = EACH};
      CHECK(CALL(vkAllocateCommandBuffers)(device, &allocate, many[i]));
    }
    for (int frame = 0; frame < 3 * POOLS; frame++) {
      if (frame >= 3) CHECK(CALL(vkResetCommandPool)(device, pools[(frame - 3) % POOLS], 0));
      VkCommandBuffer *used = many[frame % POOLS];
      for (int n = 0; n < EACH; n++) {
        VkCommandBufferBeginInfo begin = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
        VkBufferCopy region = {.srcOffset = 0, .dstOffset = 32768, .size = 16};
        CHECK(begin_commands(used[n], &begin));
        copy(used[n], buffer, buffer, 1, &region);
        CHECK(end_commands(used[n]));
      }
      VkSubmitInfo submit = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = EACH, .pCommandBuffers = used};
      CHECK(CALL(vkQueueSubmit)(work, 1, &submit, VK_NULL_HANDLE));
      CHECK(CALL(vkQueueWaitIdle)(work));
      if (frame == 2) peak = footprint_mb() - start;
    }
    printf("%.0f %.0f\n", peak, footprint_mb() - start);
    return 0;
  }
  if (!strcmp(what, "uneven")) {
    VkCommandBuffer many[POOLS][EACH];
    for (int i = 0; i < POOLS; i++) {
      VkCommandBufferAllocateInfo allocate = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pools[i], .commandBufferCount = EACH};
      CHECK(CALL(vkAllocateCommandBuffers)(device, &allocate, many[i]));
    }
    double recording = 0, running = 0, cpu = cpu_ms();
    int large = 0;
    for (int frame = 0; frame < TURNS; frame++) {
      if (frame >= 3) CHECK(CALL(vkResetCommandPool)(device, pools[(frame - 3) % POOLS], 0));
      VkCommandBuffer *used = many[frame % POOLS];
      /* Another place in the frame each time, so that it does not meet the same allocator */
      int long_one = frame % RARE ? -1 : frame / RARE * 7 % EACH;
      for (int n = 0; n < EACH; n++) {
        VkCommandBufferBeginInfo begin = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
        uint64_t before = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
        CHECK(begin_commands(used[n], &begin));
        for (int c = 0; c < (n == long_one ? LARGE : 1); c++) {
          VkBufferCopy region = {.srcOffset = 0, .dstOffset = 32768 + 16 * (c % 1024), .size = 16};
          copy(used[n], buffer, buffer, 1, &region);
        }
        CHECK(end_commands(used[n]));
        if (n == long_one) { recording += (clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - before) / 1e6; large++; }
      }
      VkSubmitInfo submit = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = EACH, .pCommandBuffers = used};
      uint64_t submitted = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
      CHECK(CALL(vkQueueSubmit)(work, 1, &submit, VK_NULL_HANDLE));
      CHECK(CALL(vkQueueWaitIdle)(work));
      if (long_one >= 0) running += (clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - submitted) / 1e6;
      if (frame == RARE) peak = graphics_mb();
    }
    fprintf(stderr, "budget %s MB: a large command buffer took %.2f ms to record, its turn %.2f ms to run, a turn %.2f ms of processor time\n", getenv("MESA_KK_ALLOCATOR_BUDGET_MB"), recording / large, running / large, (cpu_ms() - cpu) / TURNS);
    printf("%.0f %.0f\n", peak, graphics_mb());
    return 0;
  }
  if (strcmp(what, "loading")) {
    for (int frame = 0; frame < FRAMES; frame++) {
      if (!strcmp(what, "pool")) CHECK(CALL(vkResetCommandPool)(device, pools[0], 0));
      else CHECK(CALL(vkResetCommandBuffer)(commands[0], 0));
      VkCommandBufferBeginInfo begin = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO};
      CHECK(begin_commands(commands[0], &begin));
      for (int n = 0; n < LARGE; n++) {
        VkBufferCopy region = {.srcOffset = 0, .dstOffset = 32768 + 16 * (n % 1024), .size = 16};
        copy(commands[0], buffer, buffer, 1, &region);
      }
      CHECK(end_commands(commands[0]));
      VkSubmitInfo submit = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &commands[0]};
      if (!getenv("ALLOCATORS_NO_SUBMIT")) {
        CHECK(CALL(vkQueueSubmit)(work, 1, &submit, VK_NULL_HANDLE));
        CHECK(CALL(vkQueueWaitIdle)(work));
      }
      if (frame == EARLY - 1) peak = footprint_mb() - start;
    }
    printf("%.0f %.0f\n", peak, footprint_mb() - start);
    return 0;
  }
  for (int round = 0; round < ROUNDS; round++)
    for (int i = 0; i < POOLS; i++) {
      CHECK(CALL(vkResetCommandPool)(device, pools[i], 0));
      VkCommandBufferBeginInfo begin = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT};
      CHECK(begin_commands(commands[i], &begin));
      for (int n = 0; n < (round ? SMALL : LARGE); n++) {
        VkBufferCopy region = {.srcOffset = 0, .dstOffset = 32768 + 16 * (n % 1024), .size = 16};
        copy(commands[i], buffer, buffer, 1, &region);
      }
      CHECK(end_commands(commands[i]));
      double now = footprint_mb() - start;
      if (now > peak) peak = now;
    }
  printf("%.0f %.0f\n", peak, footprint_mb() - start);
  return 0;
}

static int run(const char *program, const char *driver, const char *what, int budget, double *first, double *last) {
  char command[4096];
  snprintf(command, sizeof command, "MESA_KK_ALLOCATOR_BUDGET_MB=%d '%s' '%s' %s", budget, program, driver, what);
  FILE *child = popen(command, "r");
  int read = child ? fscanf(child, "%lf %lf", first, last) : 0;
  return child && !pclose(child) && read == 2;
}

int main(int argc, char **argv) {
  if (argc == 3) return measure(argv[1], argv[2]);
  if (argc != 2) { fprintf(stderr, "allocators <libvulkan_kosmickrisp.dylib>\n"); return 2; }
  double first, last;
  int passed = 1;
  for (int limited = 0; limited < 2; limited++) {
    if (!run(argv[0], argv[1], "loading", limited ? BUDGET_MB : 0, &first, &last)) { puts("FAIL allocators: no measurement"); return 2; }
    printf("%s: %.0f MB at most, %.0f MB after %d rounds of small work\n", limited ? "budget of 64 MB" : "no budget", first, last, ROUNDS - 1);
    passed &= limited ? last < 2 * BUDGET_MB : last > 4 * BUDGET_MB;
  }
  if (!run(argv[0], argv[1], "turns", 0, &first, &last)) { puts("FAIL allocators: no measurement"); return 2; }
  printf("%d pools in turns: %.0f MB for the three in use, %.0f MB after all\n", POOLS, first, last);
  passed &= last < 3 * first + 16;
  if (!run(argv[0], argv[1], "uneven", 0, &first, &last)) { puts("FAIL allocators: no measurement"); return 2; }
  printf("%d pools in turns, a large command buffer in every %dth: %.0f MB of graphics memory after two of them, %.0f MB after %d\n", POOLS, RARE, first, last, TURNS / RARE);
  /* One large command buffer is in use at a time, which the first number has already. */
  passed &= last < 1.5 * first;
  /* Only that nothing breaks: malloc keeps some of what the driver frees, so the footprint says little. */
  if (!run(argv[0], argv[1], "threads", BUDGET_MB, &first, &last)) { printf("FAIL allocators: %d threads that record at the same time\n", THREADS); return 1; }
  static const char *const resets[] = {"pool", "buffer"};
  for (int i = 0; i < 2; i++) {
    if (!run(argv[0], argv[1], resets[i], 0, &first, &last)) { puts("FAIL allocators: no measurement"); return 2; }
    printf("the same work with a reset of the %s: %.0f MB after %d frames, %.0f MB after %d\n", resets[i], first, EARLY, last, FRAMES);
    passed &= last < 1.5 * first + 8;
  }
  if (!run(argv[0], argv[1], "order", 0, &first, &last)) { puts("FAIL allocators: no measurement"); return 2; }
  printf("wrong results in one long command buffer: %.0f of %d copies, %.0f of %d passes\n", first, STEPS, last, PASSES);
  passed &= first == 0 && last == 0;
  printf("%s allocators\n", passed ? "pass" : "FAIL");
  return !passed;
}
