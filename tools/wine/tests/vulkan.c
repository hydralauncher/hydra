/* Vulkan through vulkan-1.dll: reads back an image that the GPU cleared, then presents
 * frames to a window. Built with the vulkan.h in Wine's source. */
#define VK_USE_PLATFORM_WIN32_KHR
#define WINE_VK_HOST_DISABLED
#include <windows.h>
#include <stdio.h>
#include <string.h>
#include "wine/vulkan.h"

static int failures;
#define CHECK(name, ok, ...) do { int ok_ = (ok); failures += !ok_; \
    printf("%-4s %-12s ", ok_ ? "ok" : "FAIL", name); printf(__VA_ARGS__); printf("\n"); fflush(stdout); } while (0)
#define TRY(call) do { VkResult r_ = (call); if (r_ < 0) { printf("FAIL %s: %d\n", #call, r_); return 1; } } while (0)
#define LOAD(f) PFN_##f f = (PFN_##f)gipa(instance, #f); if (!f) { printf("FAIL no " #f "\n"); return 1; }

int main(void)
{
    HMODULE lib = LoadLibraryA("vulkan-1.dll");
    PFN_vkGetInstanceProcAddr gipa = lib ? (void *)GetProcAddress(lib, "vkGetInstanceProcAddr") : NULL;
    VkInstance instance = NULL; VkPhysicalDevice pd[4]; VkDevice dev; VkQueue queue; VkSurfaceKHR surface;
    uint32_t n = 4, i, family = ~0u, mem = ~0u; VkPhysicalDeviceProperties props;
    if (!gipa) { printf("FAIL vulkan-1.dll: %lu\n", GetLastError()); return 1; }
    LOAD(vkCreateInstance);
    {
        const char *ext[] = { "VK_KHR_surface", "VK_KHR_win32_surface" };
        VkApplicationInfo app = { VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_2 };
        VkInstanceCreateInfo ci = { VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app, .enabledExtensionCount = 2, .ppEnabledExtensionNames = ext };
        TRY(vkCreateInstance(&ci, NULL, &instance));
    }
    LOAD(vkEnumeratePhysicalDevices) LOAD(vkGetPhysicalDeviceProperties) LOAD(vkGetPhysicalDeviceQueueFamilyProperties)
    LOAD(vkCreateDevice) LOAD(vkGetDeviceQueue) LOAD(vkGetPhysicalDeviceMemoryProperties) LOAD(vkCreateWin32SurfaceKHR)
    LOAD(vkGetPhysicalDeviceSurfaceSupportKHR) LOAD(vkCreateSwapchainKHR) LOAD(vkGetSwapchainImagesKHR) LOAD(vkAcquireNextImageKHR)
    LOAD(vkQueuePresentKHR) LOAD(vkCreateCommandPool) LOAD(vkAllocateCommandBuffers) LOAD(vkBeginCommandBuffer) LOAD(vkEndCommandBuffer)
    LOAD(vkCmdPipelineBarrier) LOAD(vkCmdClearColorImage) LOAD(vkCmdCopyImageToBuffer) LOAD(vkQueueSubmit) LOAD(vkQueueWaitIdle)
    LOAD(vkCreateImage) LOAD(vkGetImageMemoryRequirements) LOAD(vkCreateBuffer) LOAD(vkGetBufferMemoryRequirements) LOAD(vkAllocateMemory)
    LOAD(vkBindImageMemory) LOAD(vkBindBufferMemory) LOAD(vkMapMemory) LOAD(vkCreateFence) LOAD(vkWaitForFences) LOAD(vkResetFences)
    LOAD(vkGetPhysicalDeviceSurfaceFormatsKHR) LOAD(vkGetPhysicalDeviceSurfaceCapabilitiesKHR) LOAD(vkDestroyInstance) LOAD(vkDestroyDevice)
    LOAD(vkDestroySwapchainKHR) LOAD(vkDestroySurfaceKHR)

    TRY(vkEnumeratePhysicalDevices(instance, &n, pd));
    CHECK("device", n > 0, "%u devices", n);
    vkGetPhysicalDeviceProperties(pd[0], &props);
    CHECK("name", props.deviceName[0], "%s, Vulkan %u.%u.%u, vendor %04x", props.deviceName, VK_API_VERSION_MAJOR(props.apiVersion),
          VK_API_VERSION_MINOR(props.apiVersion), VK_API_VERSION_PATCH(props.apiVersion), props.vendorID);

    HWND win = CreateWindowA("static", "Hydra runtime test", WS_OVERLAPPEDWINDOW | WS_VISIBLE, 80, 80, 480, 240, NULL, NULL, NULL, NULL);
    VkWin32SurfaceCreateInfoKHR sci = { VK_STRUCTURE_TYPE_WIN32_SURFACE_CREATE_INFO_KHR, .hinstance = GetModuleHandleA(NULL), .hwnd = win };
    TRY(vkCreateWin32SurfaceKHR(instance, &sci, NULL, &surface));

    VkQueueFamilyProperties qf[8]; n = 8;
    vkGetPhysicalDeviceQueueFamilyProperties(pd[0], &n, qf);
    for (i = 0; i < n; i++) { VkBool32 yes = 0; vkGetPhysicalDeviceSurfaceSupportKHR(pd[0], i, surface, &yes); if (yes && (qf[i].queueFlags & VK_QUEUE_GRAPHICS_BIT)) { family = i; break; } }
    CHECK("queue", family != ~0u, "family %u of %u draws and presents", family, n);
    if (family == ~0u) return 1;
    {
        float one = 1; const char *ext[] = { "VK_KHR_swapchain" };
        VkDeviceQueueCreateInfo qi = { VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueFamilyIndex = family, .queueCount = 1, .pQueuePriorities = &one };
        VkDeviceCreateInfo di = { VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .queueCreateInfoCount = 1, .pQueueCreateInfos = &qi, .enabledExtensionCount = 1, .ppEnabledExtensionNames = ext };
        TRY(vkCreateDevice(pd[0], &di, NULL, &dev));
    }
    vkGetDeviceQueue(dev, family, 0, &queue);
    VkCommandPool pool; VkCommandBuffer cb; VkFence fence;
    VkCommandPoolCreateInfo pi = { VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, .flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT, .queueFamilyIndex = family };
    TRY(vkCreateCommandPool(dev, &pi, NULL, &pool));
    VkCommandBufferAllocateInfo ai = { VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = pool, .commandBufferCount = 1 };
    TRY(vkAllocateCommandBuffers(dev, &ai, &cb));
    VkFenceCreateInfo fi = { VK_STRUCTURE_TYPE_FENCE_CREATE_INFO };
    TRY(vkCreateFence(dev, &fi, NULL, &fence));
    VkCommandBufferBeginInfo begin = { VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO };
    VkSubmitInfo submit = { VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &cb };
    VkImageSubresourceRange all = { VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1 };
#define BARRIER(img, from, to) do { VkImageMemoryBarrier b_ = { VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER, .srcAccessMask = VK_ACCESS_MEMORY_WRITE_BIT, \
        .dstAccessMask = VK_ACCESS_MEMORY_READ_BIT | VK_ACCESS_MEMORY_WRITE_BIT, .oldLayout = from, .newLayout = to, .srcQueueFamilyIndex = ~0u, \
        .dstQueueFamilyIndex = ~0u, .image = img, .subresourceRange = all }; \
        vkCmdPipelineBarrier(cb, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, VK_PIPELINE_STAGE_ALL_COMMANDS_BIT, 0, 0, NULL, 0, NULL, 1, &b_); } while (0)

    /* offscreen: the GPU's result as the CPU sees it */
    VkImage image; VkBuffer buffer; VkDeviceMemory im, bm; VkMemoryRequirements mr; VkPhysicalDeviceMemoryProperties mp; uint32_t *px;
    VkImageCreateInfo ici = { VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO, .imageType = VK_IMAGE_TYPE_2D, .format = VK_FORMAT_R8G8B8A8_UNORM, .extent = { 64, 64, 1 },
        .mipLevels = 1, .arrayLayers = 1, .samples = VK_SAMPLE_COUNT_1_BIT, .usage = VK_IMAGE_USAGE_TRANSFER_SRC_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT };
    VkBufferCreateInfo bci = { VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = 64 * 64 * 4, .usage = VK_BUFFER_USAGE_TRANSFER_DST_BIT };
    VkMemoryAllocateInfo ma = { VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO };
    vkGetPhysicalDeviceMemoryProperties(pd[0], &mp);
    TRY(vkCreateImage(dev, &ici, NULL, &image)); vkGetImageMemoryRequirements(dev, image, &mr);
    for (i = 0; i < mp.memoryTypeCount; i++) if (mr.memoryTypeBits & (1u << i)) { mem = i; break; }
    ma.allocationSize = mr.size; ma.memoryTypeIndex = mem; TRY(vkAllocateMemory(dev, &ma, NULL, &im)); TRY(vkBindImageMemory(dev, image, im, 0));
    TRY(vkCreateBuffer(dev, &bci, NULL, &buffer)); vkGetBufferMemoryRequirements(dev, buffer, &mr);
    for (i = 0; i < mp.memoryTypeCount; i++) if ((mr.memoryTypeBits & (1u << i)) && (mp.memoryTypes[i].propertyFlags & 6) == 6) { mem = i; break; }
    ma.allocationSize = mr.size; ma.memoryTypeIndex = mem; TRY(vkAllocateMemory(dev, &ma, NULL, &bm)); TRY(vkBindBufferMemory(dev, buffer, bm, 0));
    TRY(vkMapMemory(dev, bm, 0, VK_WHOLE_SIZE, 0, (void **)&px)); memset(px, 0, 64 * 64 * 4);
    TRY(vkBeginCommandBuffer(cb, &begin));
    BARRIER(image, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL);
    VkClearColorValue color = { .float32 = { 1.0f, 0.0f, 0.4f, 1.0f } };
    vkCmdClearColorImage(cb, image, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, &color, 1, &all);
    BARRIER(image, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL);
    VkBufferImageCopy copy = { .imageSubresource = { VK_IMAGE_ASPECT_COLOR_BIT, 0, 0, 1 }, .imageExtent = { 64, 64, 1 } };
    vkCmdCopyImageToBuffer(cb, image, VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL, buffer, 1, &copy);
    TRY(vkEndCommandBuffer(cb)); TRY(vkQueueSubmit(queue, 1, &submit, VK_NULL_HANDLE)); TRY(vkQueueWaitIdle(queue));
    for (n = i = 0; i < 64 * 64; i++) n += px[i] == 0xff6600ff;
    CHECK("read back", n == 64 * 64, "%u of 4096 pixels are right, first %08x", n, px[0]);

    /* on screen */
    VkSurfaceCapabilitiesKHR caps; VkSurfaceFormatKHR fmt[32]; VkSwapchainKHR chain; VkImage images[8]; uint32_t idx, frames = 0;
    TRY(vkGetPhysicalDeviceSurfaceCapabilitiesKHR(pd[0], surface, &caps)); n = 32; TRY(vkGetPhysicalDeviceSurfaceFormatsKHR(pd[0], surface, &n, fmt));
    VkSwapchainCreateInfoKHR sc = { VK_STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR, .surface = surface, .minImageCount = max(caps.minImageCount, 3), .imageFormat = fmt[0].format,
        .imageColorSpace = fmt[0].colorSpace, .imageExtent = caps.currentExtent, .imageArrayLayers = 1, .imageUsage = VK_IMAGE_USAGE_TRANSFER_DST_BIT,
        .preTransform = caps.currentTransform, .compositeAlpha = VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR, .presentMode = VK_PRESENT_MODE_FIFO_KHR, .clipped = 1 };
    TRY(vkCreateSwapchainKHR(dev, &sc, NULL, &chain)); n = 8; TRY(vkGetSwapchainImagesKHR(dev, chain, &n, images));
    DWORD start = GetTickCount();
    for (i = 0; i < 240; i++) {
        MSG msg; while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) DispatchMessageA(&msg);
        TRY(vkAcquireNextImageKHR(dev, chain, ~0ull, VK_NULL_HANDLE, fence, &idx)); vkWaitForFences(dev, 1, &fence, 1, ~0ull); vkResetFences(dev, 1, &fence);
        color.float32[1] = i / 240.0f;
        TRY(vkBeginCommandBuffer(cb, &begin));
        BARRIER(images[idx], VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL);
        vkCmdClearColorImage(cb, images[idx], VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, &color, 1, &all);
        BARRIER(images[idx], VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, VK_IMAGE_LAYOUT_PRESENT_SRC_KHR);
        TRY(vkEndCommandBuffer(cb)); TRY(vkQueueSubmit(queue, 1, &submit, VK_NULL_HANDLE)); TRY(vkQueueWaitIdle(queue));
        VkPresentInfoKHR present = { VK_STRUCTURE_TYPE_PRESENT_INFO_KHR, .swapchainCount = 1, .pSwapchains = &chain, .pImageIndices = &idx };
        TRY(vkQueuePresentKHR(queue, &present)); frames++;
    }
    CHECK("present", frames == 240, "%u frames of %ux%u in %lu ms", frames, caps.currentExtent.width, caps.currentExtent.height, GetTickCount() - start);
    vkDestroySwapchainKHR(dev, chain, NULL); vkDestroyDevice(dev, NULL); vkDestroySurfaceKHR(instance, surface, NULL); vkDestroyInstance(instance, NULL);
    printf("%s: %d failures\n", failures ? "FAILED" : "PASSED", failures);
    return failures;
}
