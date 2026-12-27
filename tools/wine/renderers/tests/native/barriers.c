/* Does work wait for all that its barriers name, and for no more?
 *
 *   barriers <libvulkan_kosmickrisp.dylib> [vkd3d] [merged]
 *
 * Each case is a row of jobs that hand a word on, from one stage to another, with a slow job before
 * each barrier. A job that does not wait hands on a word that is too old. Every case runs as it is
 * written, where all words have to be right, and once more without each of its barriers, to see
 * whether the case would notice. An M4 Pro runs compute work after earlier fragment work even
 * without a barrier, so no case proves the barriers from fragment to compute work or to a copy.
 *
 * Then a vertex shader reads what a fragment shader writes, without a barrier for it beside others
 * that do not ask for it either: with "vkd3d" it has to come too early, or else the driver makes
 * vertex work wait for nothing. With "merged" as well it has to wait: for a driver that puts all
 * barriers together (MESA_KK_DEBUG=merged_barriers) and gives them resource alias visibility
 * (alias_visibility), which alone makes vertex work wait. Last, images take turns in the same
 * memory. "vkd3d" gives the driver the engine name that some options depend on.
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

enum { LANES = 4, SLOTS = 8, TRIES = 8, TARGETS = 16, SIDE = 256, TURNS = 32, START = 7, ROUNDS = 100000,
  WORDS = LANES * SLOTS, PICTURE = SIDE * SIDE * 4, SIZE = 65536 + TURNS * PICTURE };

static PFN_vkGetInstanceProcAddr get;
static VkInstance instance;
static VkDevice device;
static VkQueue queue;
static VkCommandPool pool;
static VkPipelineLayout layout;
static VkDescriptorSet set;
static VkPipeline compute, graphics;
static VkBuffer buffer;
static unsigned char *bytes;
static int failures;

#define CALL(name) ((PFN_##name)get(instance, #name))
#define CHECK(x) do { VkResult r_ = (x); if (r_ != VK_SUCCESS) { fprintf(stderr, "%s: %d\n", #x, r_); exit(2); } } while (0)
#define FAIL(...) (failures++, printf(__VA_ARGS__), putchar('\n'))

/* C, V, F and T with a digit: a job that reads its word in a compute, vertex or fragment shader or
 * with a copy, in the lane of that number. "|C>V,F>F" is one command with two memory barriers.
 * ";" goes on in another command buffer, "&" in another submission. */
static const char *const cases[] = {
  /* One barrier */
  "C0|C>C C0", "C0|C>V V0", "C0|C>F F0", "C0|C>T T0", "F0|F>C C0", "F0|F>V V0", "F0|F>F F0", "F0|F>T T0",
  "T0|T>C C0", "T0|T>V V0", "T0|T>F F0", "T0|T>T T0",
  /* Several in one command, or in commands with nothing in between */
  "C0 F1|C>V,F>F V0 F1", "C0 F1|C>V|F>F V0 F1", "F0 C1|F>C,C>F C0 F1", "F0 C1|F>V,C>F V0 F1", "F0 C1|F>C,C>C C0 C1",
  "F0 C1 T2|T>V,C>F,F>C V2 F1 C0", "C0 F1|C>C,F>T|C>V,F>C V0 C1",
  /* Through a stage that has no work */
  "C0|C>F|F>V V0", "F0|F>C|C>V V0", "F0|F>T|T>C C0", "C0|C>F|F>T|T>V V0", "C0 F1|C>F,F>C|F>V,C>F V0 F1",
  /* From one command buffer or submission to another */
  "C0|C>V;V0", "C0;|C>V V0", "F0|F>C;|C>V V0", "F0|F>F;F0", "C0|C>F&|F>V V0", "F0&|F>V V0",
  "C0 F1|C>V,F>C;V0 C1", "F0;C1|F>V,C>F;V0 F1",
};

struct target { VkImage image; VkImageView view; };
static struct target targets[TARGETS], shared[2];
static const VkFormat shared_formats[] = {VK_FORMAT_R8G8B8A8_UNORM, VK_FORMAT_R32_SFLOAT};

static void make_images(struct target *made, int count, const VkFormat *formats, bool share, uint32_t side) {
  VkMemoryRequirements needs[TARGETS], all = {.memoryTypeBits = ~0u};
  VkImageCreateInfo info = {.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, .imageType = VK_IMAGE_TYPE_2D, .extent = {side, side, 1}, .mipLevels = 1, .arrayLayers = 1, .samples = VK_SAMPLE_COUNT_1_BIT,
    .usage = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_SRC_BIT | (share ? VK_IMAGE_USAGE_TRANSFER_DST_BIT : 0)};
  for (int i = 0; i < count; i++) {
    info.format = formats[share ? i : 0];
    CHECK(CALL(vkCreateImage)(device, &info, NULL, &made[i].image));
    CALL(vkGetImageMemoryRequirements)(device, made[i].image, &needs[i]);
    all.memoryTypeBits &= needs[i].memoryTypeBits;
    if (needs[i].size > all.size) all.size = needs[i].size;
  }
  VkDeviceMemory memory = VK_NULL_HANDLE;
  for (int i = 0; i < count; i++) {
    VkMemoryAllocateInfo allocate = {.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .allocationSize = all.size, .memoryTypeIndex = (uint32_t)__builtin_ctz(all.memoryTypeBits)};
    if (!share || !i) CHECK(CALL(vkAllocateMemory)(device, &allocate, NULL, &memory));
    CHECK(CALL(vkBindImageMemory)(device, made[i].image, memory, 0));
    VkImageViewCreateInfo view = {.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO, .image = made[i].image, .viewType = VK_IMAGE_VIEW_TYPE_2D, .format = formats[share ? i : 0], .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1}};
    CHECK(CALL(vkCreateImageView)(device, &view, NULL, &made[i].view));
  }
}

static VkPipelineShaderStageCreateInfo stage(VkShaderStageFlagBits bit, const uint32_t *code, size_t size) {
  VkShaderModuleCreateInfo info = {.sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, .codeSize = size, .pCode = code};
  VkPipelineShaderStageCreateInfo made = {.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, .stage = bit, .pName = "main"};
  CHECK(CALL(vkCreateShaderModule)(device, &info, NULL, &made.module));
  return made;
}

static void make_pipelines(void) {
  VkComputePipelineCreateInfo compute_info = {.sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO, .layout = layout, .stage = stage(VK_SHADER_STAGE_COMPUTE_BIT, spirv_barriers_comp, sizeof spirv_barriers_comp)};
  CHECK(CALL(vkCreateComputePipelines)(device, VK_NULL_HANDLE, 1, &compute_info, NULL, &compute));
  VkPipelineShaderStageCreateInfo stages[] = {stage(VK_SHADER_STAGE_VERTEX_BIT, spirv_barriers_vert, sizeof spirv_barriers_vert), stage(VK_SHADER_STAGE_FRAGMENT_BIT, spirv_barriers_frag, sizeof spirv_barriers_frag)};
  VkPipelineVertexInputStateCreateInfo input = {.sType = VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO};
  VkPipelineInputAssemblyStateCreateInfo assembly = {.sType = VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO, .topology = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST};
  VkViewport viewport = {0, 0, 1, 1, 0, 1};
  VkRect2D scissor = {{0, 0}, {1, 1}};
  VkPipelineViewportStateCreateInfo view = {.sType = VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO, .viewportCount = 1, .pViewports = &viewport, .scissorCount = 1, .pScissors = &scissor};
  VkPipelineRasterizationStateCreateInfo raster = {.sType = VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO, .lineWidth = 1};
  VkPipelineMultisampleStateCreateInfo samples = {.sType = VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO, .rasterizationSamples = VK_SAMPLE_COUNT_1_BIT};
  VkPipelineColorBlendAttachmentState attachment = {.colorWriteMask = 15};
  VkPipelineColorBlendStateCreateInfo blend = {.sType = VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO, .attachmentCount = 1, .pAttachments = &attachment};
  VkFormat format = VK_FORMAT_R8G8B8A8_UNORM;
  VkPipelineRenderingCreateInfo rendering = {.sType = VK_STRUCTURE_TYPE_PIPELINE_RENDERING_CREATE_INFO, .colorAttachmentCount = 1, .pColorAttachmentFormats = &format};
  VkGraphicsPipelineCreateInfo info = {.sType = VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO, .pNext = &rendering, .stageCount = 2, .pStages = stages, .pVertexInputState = &input, .pInputAssemblyState = &assembly,
    .pViewportState = &view, .pRasterizationState = &raster, .pMultisampleState = &samples, .pColorBlendState = &blend, .layout = layout};
  CHECK(CALL(vkCreateGraphicsPipelines)(device, VK_NULL_HANDLE, 1, &info, NULL, &graphics));
}

static VkCommandBuffer begin(void) {
  VkCommandBufferAllocateInfo allocate = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pool, .commandBufferCount = 1};
  VkCommandBufferBeginInfo info = {.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT};
  VkCommandBuffer c;
  CHECK(CALL(vkAllocateCommandBuffers)(device, &allocate, &c));
  CHECK(CALL(vkBeginCommandBuffer)(c, &info));
  return c;
}

static void submit(const VkCommandBuffer *buffers, uint32_t count) {
  VkSubmitInfo info = {.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = count, .pCommandBuffers = buffers};
  CHECK(CALL(vkQueueSubmit)(queue, 1, &info, VK_NULL_HANDLE));
}

static void finish(void) {
  CHECK(CALL(vkQueueWaitIdle)(queue));
  CHECK(CALL(vkResetCommandPool)(device, pool, VK_COMMAND_POOL_RESET_RELEASE_RESOURCES_BIT));
}

static void depend(VkCommandBuffer c, const VkMemoryBarrier2 *memory, uint32_t memories, const VkImageMemoryBarrier2 *image, uint32_t images) {
  VkDependencyInfo info = {.sType = VK_STRUCTURE_TYPE_DEPENDENCY_INFO, .memoryBarrierCount = memories, .pMemoryBarriers = memory, .imageMemoryBarrierCount = images, .pImageMemoryBarriers = image};
  CALL(vkCmdPipelineBarrier2)(c, &info);
}

static void everything(VkCommandBuffer c) {
  VkMemoryBarrier2 all = {.sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER_2, .srcStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT, .srcAccessMask = VK_ACCESS_2_MEMORY_WRITE_BIT,
    .dstStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT | VK_PIPELINE_STAGE_2_HOST_BIT, .dstAccessMask = VK_ACCESS_2_MEMORY_READ_BIT | VK_ACCESS_2_MEMORY_WRITE_BIT};
  depend(c, &all, 1, NULL, 0);
}

static void render(VkCommandBuffer c, const struct target *t, uint32_t side, VkAttachmentLoadOp load, VkClearColorValue clear) {
  VkRenderingAttachmentInfo color = {.sType = VK_STRUCTURE_TYPE_RENDERING_ATTACHMENT_INFO, .imageView = t->view, .imageLayout = VK_IMAGE_LAYOUT_GENERAL, .loadOp = load, .storeOp = VK_ATTACHMENT_STORE_OP_STORE, .clearValue = {.color = clear}};
  VkRenderingInfo pass = {.sType = VK_STRUCTURE_TYPE_RENDERING_INFO, .renderArea = {{0, 0}, {side, side}}, .layerCount = 1, .colorAttachmentCount = 1, .pColorAttachments = &color};
  CALL(vkCmdBeginRendering)(c, &pass);
}

static int next_target;

static void run_job(VkCommandBuffer c, char kind, uint32_t from, uint32_t to) {
  /* Lane 1 takes longer, so that what it holds up shows */
  uint32_t push[] = {from, to, from / SLOTS == 1 ? 4 * ROUNDS : ROUNDS, kind == 'V'};
  if (kind == 'T') {
    VkBufferCopy copy = {from * 4, to * 4, 4};
    CALL(vkCmdCopyBuffer)(c, buffer, buffer, 1, &copy);
    return;
  }
  const VkPipelineBindPoint point = kind == 'C' ? VK_PIPELINE_BIND_POINT_COMPUTE : VK_PIPELINE_BIND_POINT_GRAPHICS;
  CALL(vkCmdPushConstants)(c, layout, VK_SHADER_STAGE_ALL, 0, sizeof push, push);
  CALL(vkCmdBindDescriptorSets)(c, point, layout, 0, 1, &set, 0, NULL);
  CALL(vkCmdBindPipeline)(c, point, kind == 'C' ? compute : graphics);
  if (kind == 'C') {
    CALL(vkCmdDispatch)(c, 1, 1, 1);
    return;
  }
  /* A target of its own, or the driver could order the passes for the target's sake */
  render(c, &targets[next_target++ % TARGETS], 1, VK_ATTACHMENT_LOAD_OP_DONT_CARE, (VkClearColorValue){{0}});
  CALL(vkCmdDraw)(c, 3, 1, 0, 0);
  CALL(vkCmdEndRendering)(c);
}

static VkPipelineStageFlags2 stage_of(char kind, bool source) {
  switch (kind) {
  case 'C': return VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT;
  case 'V': return VK_PIPELINE_STAGE_2_VERTEX_SHADER_BIT;
  case 'F': return VK_PIPELINE_STAGE_2_FRAGMENT_SHADER_BIT;
  case 'T': return VK_PIPELINE_STAGE_2_COPY_BIT;
  }
  fprintf(stderr, "no stage %c as a %s\n", kind, source ? "source" : "destination");
  exit(2);
}

/* Runs a case without its barrier number `without`, or with all for -1. Returns a bit for each lane
 * whose last word is wrong, and in `barriers` how many the case has. */
static unsigned run_case(const char *text, int without, int *barriers) {
  uint32_t *words = (uint32_t *)bytes, slot[LANES] = {0}, right[LANES];
  for (uint32_t i = 0; i < WORDS; i++) words[i] = i % SLOTS ? 1000000 * (i + 1) : START;
  for (int i = 0; i < LANES; i++) right[i] = START;

  VkCommandBuffer buffers[8];
  uint32_t used = 1;
  int seen = 0;
  VkCommandBuffer c = buffers[0] = begin();
  /* The first pass and the first compute job wait for all work before them, so give it both, which
   * nothing needs. */
  run_job(c, 'C', WORDS + 2, WORDS + 3);
  run_job(c, 'F', WORDS, WORDS + 1);
  for (const char *p = text; *p; p++) {
    if (*p == ' ') continue;
    if (*p == ';' || *p == '&') {
      CHECK(CALL(vkEndCommandBuffer)(c));
      if (*p == '&') submit(buffers, used), used = 0;
      c = buffers[used++] = begin();
    } else if (*p == '|') {
      VkMemoryBarrier2 all[4];
      uint32_t count = 0;
      do {
        if (seen++ != without)
          all[count++] = (VkMemoryBarrier2){.sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER_2,
            .srcStageMask = stage_of(p[1], true), .srcAccessMask = p[1] == 'T' ? VK_ACCESS_2_TRANSFER_WRITE_BIT : VK_ACCESS_2_SHADER_WRITE_BIT,
            .dstStageMask = stage_of(p[3], false), .dstAccessMask = p[3] == 'T' ? VK_ACCESS_2_TRANSFER_READ_BIT : VK_ACCESS_2_SHADER_READ_BIT | VK_ACCESS_2_SHADER_WRITE_BIT};
        p += 4;
      } while (*p == ',');
      p--;
      if (count) depend(c, all, count, NULL, 0);
    } else {
      const int lane = p[1] - '0';
      const uint32_t from = (uint32_t)lane * SLOTS + slot[lane]++;
      run_job(c, *p, from, from + 1);
      right[lane] += *p != 'T';
      p++;
    }
  }
  everything(c);
  CHECK(CALL(vkEndCommandBuffer)(c));
  submit(buffers, used);
  finish();

  unsigned wrong = 0;
  for (int i = 0; i < LANES; i++)
    if (slot[i] && words[(uint32_t)i * SLOTS + slot[i]] != right[i]) wrong |= 1u << i;
  *barriers = seen;
  return wrong;
}

static void run_cases(void) {
  int noticed = 0, missed = 0;
  for (unsigned n = 0; n < sizeof cases / sizeof *cases; n++) {
    int barriers = 0, wrong = 0;
    for (int i = 0; i < TRIES; i++) wrong += run_case(cases[n], -1, &barriers) != 0;
    if (wrong) FAIL("%s: WRONG in %d of %d tries", cases[n], wrong, TRIES);
    for (int without = 0; without < barriers; without++) {
      int late = 0, unused;
      for (int i = 0; i < TRIES && !late; i++) late = run_case(cases[n], without, &unused) != 0;
      if (late) { noticed++; continue; }
      missed++;
      printf("%s: does not notice that barrier %d is missing\n", cases[n], without + 1);
      /* Compute work before anything, and fragment before vertex work, always overlap. */
      if (n < 4 || n == 5) FAIL("  WRONG: so this case proves nothing");
    }
  }
  printf("%zu cases, %d missing barriers noticed, %d not\n", sizeof cases / sizeof *cases, noticed, missed);
}

/* The vertex job of lane 1 has no barrier, and those that there are do not name it. */
static void check_overlap(bool vkd3d, bool merged) {
  /* Without work in between, Metal itself puts "|C>V,F>F" together at the start of the next pass. */
  static const char *const texts[] = {"F1 C0|C>V,F>F V1", "F1 T0|T>V,F>F V1", "F1|F>F V1", "C0 F1|F>F V0 V1"};
  for (unsigned n = 0; n < sizeof texts / sizeof *texts; n++) {
    int early = 0, unused;
    for (int i = 0; i < TRIES; i++) early += run_case(texts[n], -1, &unused) >> 1 & 1;
    printf("%s: vertex work did not wait for fragment work in %d of %d tries\n", texts[n], early, TRIES);
    if (vkd3d && (merged ? early : !early)) FAIL("  WRONG: it %s", merged ? "has to with these barriers" : "waits for nothing");
  }
}

/* Two images of different formats take turns in the same memory. Each is cleared, by a pass or a
 * copy, and copied out before the next one. */
static void check_shared(bool by_copy, bool more) {
  VkCommandBuffer c = begin();
  static uint32_t colors[TURNS];
  for (uint32_t i = 0; i < TURNS; i++) {
    const uint32_t which = i & 1;
    const float level = (float)(i + 1) / 255.0f;
    memcpy(&colors[i], &level, 4);
    if (!which) colors[i] = (i + 1) * 0x01010101u;
    everything(c);  /* what vkd3d-proton makes of an aliasing barrier */
    if (more) {
      /* Nothing works in the stages between, so the last barrier has to stand for the first one. */
      VkMemoryBarrier2 narrow = {.sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER_2, .srcStageMask = VK_PIPELINE_STAGE_2_COMPUTE_SHADER_BIT, .srcAccessMask = VK_ACCESS_2_SHADER_WRITE_BIT,
        .dstStageMask = VK_PIPELINE_STAGE_2_COPY_BIT | VK_PIPELINE_STAGE_2_COLOR_ATTACHMENT_OUTPUT_BIT, .dstAccessMask = VK_ACCESS_2_SHADER_READ_BIT};
      depend(c, &narrow, 1, NULL, 0);
    }
    VkImageMemoryBarrier2 fresh = {.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2, .srcStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT, .dstStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT, .dstAccessMask = VK_ACCESS_2_MEMORY_READ_BIT | VK_ACCESS_2_MEMORY_WRITE_BIT,
      .oldLayout = VK_IMAGE_LAYOUT_UNDEFINED, .newLayout = VK_IMAGE_LAYOUT_GENERAL, .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED, .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED, .image = shared[which].image, .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1}};
    depend(c, NULL, 0, &fresh, 1);
    const VkDeviceSize place = 65536 + (VkDeviceSize)i * PICTURE;
    VkBufferImageCopy region = {.bufferOffset = place, .imageSubresource = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1}, .imageExtent = {SIDE, SIDE, 1}};
    VkPipelineStageFlags2 writer = VK_PIPELINE_STAGE_2_COLOR_ATTACHMENT_OUTPUT_BIT;
    VkAccessFlags2 write = VK_ACCESS_2_COLOR_ATTACHMENT_WRITE_BIT;
    if (by_copy && which) {
      for (uint32_t k = 0; k < SIDE * SIDE; k++) memcpy(bytes + place + k * 4, &colors[i], 4);
      CALL(vkCmdCopyBufferToImage)(c, buffer, shared[which].image, VK_IMAGE_LAYOUT_GENERAL, 1, &region);
      writer = VK_PIPELINE_STAGE_2_COPY_BIT, write = VK_ACCESS_2_TRANSFER_WRITE_BIT;
    } else {
      render(c, &shared[which], SIDE, VK_ATTACHMENT_LOAD_OP_CLEAR, (VkClearColorValue){{level, level, level, level}});
      CALL(vkCmdEndRendering)(c);
    }
    VkMemoryBarrier2 out = {.sType = VK_STRUCTURE_TYPE_MEMORY_BARRIER_2, .srcStageMask = writer, .srcAccessMask = write, .dstStageMask = VK_PIPELINE_STAGE_2_COPY_BIT, .dstAccessMask = VK_ACCESS_2_TRANSFER_READ_BIT | VK_ACCESS_2_TRANSFER_WRITE_BIT};
    depend(c, &out, 1, NULL, 0);
    /* What was uploaded must not be mistaken for what the image has. */
    if (by_copy && which) {
      everything(c);
      CALL(vkCmdFillBuffer)(c, buffer, place, PICTURE, 0x55555555);
      everything(c);
    }
    CALL(vkCmdCopyImageToBuffer)(c, shared[which].image, VK_IMAGE_LAYOUT_GENERAL, buffer, 1, &region);
  }
  everything(c);
  CHECK(CALL(vkEndCommandBuffer)(c));
  submit(&c, 1);
  finish();
  long wrong = 0;
  for (uint32_t i = 0; i < TURNS; i++)
    for (uint32_t k = 0; k < SIDE * SIDE; k++) wrong += memcmp(bytes + 65536 + (size_t)i * PICTURE + k * 4, &colors[i], 4) != 0;
  printf("images in the same memory, %s%s: %ld wrong pixels\n", by_copy ? "passes and copies" : "passes", more ? ", through a stage without work" : "", wrong);
  if (wrong) FAIL("  WRONG");
}

int main(int argc, char **argv) {
  void *driver = argc > 1 ? dlopen(argv[1], RTLD_NOW) : NULL;
  get = driver ? (PFN_vkGetInstanceProcAddr)dlsym(driver, "vk_icdGetInstanceProcAddr") : NULL;
  if (!get) return fprintf(stderr, "usage: barriers <libvulkan_kosmickrisp.dylib> [vkd3d] [merged]\n"), 64;
  bool merged = false, vkd3d = false;
  for (int i = 2; i < argc; i++) merged |= !strcmp(argv[i], "merged"), vkd3d |= !strcmp(argv[i], "vkd3d");

  VkApplicationInfo app = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .pEngineName = vkd3d ? "vkd3d" : NULL, .apiVersion = VK_API_VERSION_1_3};
  VkInstanceCreateInfo instance_info = {.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app};
  CHECK(CALL(vkCreateInstance)(&instance_info, NULL, &instance));
  uint32_t one = 1;
  VkPhysicalDevice physical;
  CHECK(CALL(vkEnumeratePhysicalDevices)(instance, &one, &physical));
  float priority = 1;
  VkDeviceQueueCreateInfo queue_info = {.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueCount = 1, .pQueuePriorities = &priority};
  VkPhysicalDeviceVulkan13Features f13 = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_VULKAN_1_3_FEATURES, .synchronization2 = VK_TRUE, .dynamicRendering = VK_TRUE};
  VkPhysicalDeviceFeatures2 features = {.sType = VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_FEATURES_2, .pNext = &f13, .features = {.fragmentStoresAndAtomics = VK_TRUE, .vertexPipelineStoresAndAtomics = VK_TRUE}};
  VkDeviceCreateInfo device_info = {.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .pNext = &features, .queueCreateInfoCount = 1, .pQueueCreateInfos = &queue_info};
  CHECK(CALL(vkCreateDevice)(physical, &device_info, NULL, &device));
  CALL(vkGetDeviceQueue)(device, 0, 0, &queue);
  VkCommandPoolCreateInfo pool_info = {.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO};
  CHECK(CALL(vkCreateCommandPool)(device, &pool_info, NULL, &pool));

  VkBufferCreateInfo buffer_info = {.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = SIZE, .usage = VK_BUFFER_USAGE_STORAGE_BUFFER_BIT | VK_BUFFER_USAGE_TRANSFER_SRC_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT};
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
  CHECK(CALL(vkMapMemory)(device, memory, 0, VK_WHOLE_SIZE, 0, (void **)&bytes));

  VkDescriptorSetLayoutBinding binding = {0, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, VK_SHADER_STAGE_ALL, NULL};
  VkDescriptorSetLayoutCreateInfo set_info = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, .bindingCount = 1, .pBindings = &binding};
  VkDescriptorSetLayout set_layout;
  CHECK(CALL(vkCreateDescriptorSetLayout)(device, &set_info, NULL, &set_layout));
  VkPushConstantRange range = {VK_SHADER_STAGE_ALL, 0, 16};
  VkPipelineLayoutCreateInfo layout_info = {.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, .setLayoutCount = 1, .pSetLayouts = &set_layout, .pushConstantRangeCount = 1, .pPushConstantRanges = &range};
  CHECK(CALL(vkCreatePipelineLayout)(device, &layout_info, NULL, &layout));
  VkDescriptorPoolSize size = {VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1};
  VkDescriptorPoolCreateInfo sets_info = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, .maxSets = 1, .poolSizeCount = 1, .pPoolSizes = &size};
  VkDescriptorPool sets;
  CHECK(CALL(vkCreateDescriptorPool)(device, &sets_info, NULL, &sets));
  VkDescriptorSetAllocateInfo set_allocate = {.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, .descriptorPool = sets, .descriptorSetCount = 1, .pSetLayouts = &set_layout};
  CHECK(CALL(vkAllocateDescriptorSets)(device, &set_allocate, &set));
  VkDescriptorBufferInfo words = {buffer, 0, 65536};
  VkWriteDescriptorSet write = {.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = set, .descriptorCount = 1, .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, .pBufferInfo = &words};
  CALL(vkUpdateDescriptorSets)(device, 1, &write, 0, NULL);
  make_pipelines();

  VkFormat format = VK_FORMAT_R8G8B8A8_UNORM;
  make_images(targets, TARGETS, &format, false, 1);
  make_images(shared, 2, shared_formats, true, SIDE);
  VkCommandBuffer c = begin();
  VkImageMemoryBarrier2 first[TARGETS];
  for (int i = 0; i < TARGETS; i++)
    first[i] = (VkImageMemoryBarrier2){.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER_2, .dstStageMask = VK_PIPELINE_STAGE_2_ALL_COMMANDS_BIT, .newLayout = VK_IMAGE_LAYOUT_GENERAL, .srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED,
      .dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED, .image = targets[i].image, .subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1}};
  depend(c, NULL, 0, first, TARGETS);
  CHECK(CALL(vkEndCommandBuffer)(c));
  submit(&c, 1);
  finish();

  run_cases();
  check_overlap(vkd3d, merged);
  for (int i = 0; i < 4; i++) check_shared(i & 1, i & 2);
  CHECK(CALL(vkDeviceWaitIdle)(device));
  return failures != 0;
}
