// A swap chain in a window that Windows scales, for a program that knows nothing of high
// DPI: run.py sets 192 dots per inch, so the window's layer has twice the size that the
// program sees. A display mode that Wine emulates gives the same. Vulkan's swap chain is
// scaled then, and has to stay optimal. DOOM Eternal takes VK_SUBOPTIMAL_KHR as the order
// to make a new surface and swap chain, which was every frame, and leaves the old surface.
//
// Then swap chains and surfaces that are made again and again, as while a window changes
// its size, and whether a real change of size still says so.
#include "common.h"
#define VK_USE_PLATFORM_WIN32_KHR
#define VK_NO_PROTOTYPES
#include <vulkan/vulkan.h>
#include <vector>

#define FUNCS(X)                                                                                              \
    X(vkEnumeratePhysicalDevices) X(vkCreateDevice) X(vkGetDeviceQueue) X(vkCreateWin32SurfaceKHR)            \
    X(vkDestroySurfaceKHR) X(vkGetPhysicalDeviceSurfaceCapabilitiesKHR) X(vkCreateSwapchainKHR)               \
    X(vkDestroySwapchainKHR) X(vkGetSwapchainImagesKHR) X(vkAcquireNextImageKHR) X(vkQueuePresentKHR)         \
    X(vkCreateCommandPool) X(vkAllocateCommandBuffers) X(vkBeginCommandBuffer) X(vkEndCommandBuffer)          \
    X(vkCmdPipelineBarrier) X(vkCmdClearColorImage) X(vkQueueSubmit) X(vkQueueWaitIdle) X(vkCreateSemaphore) 
#define X(n) static PFN_##n n;
FUNCS(X)
#undef X
#define T(s, name) name = {VK_STRUCTURE_TYPE_##s}

static VkInstance instance;
static VkPhysicalDevice physical;
static VkDevice device;
static VkQueue queue;
static VkCommandBuffer commands;
static VkSemaphore acquired, drawn;
static VkSurfaceKHR surface;
static VkSwapchainKHR chain;
static HWND window;

static VkResult make_surface()
{
    VkWin32SurfaceCreateInfoKHR T(WIN32_SURFACE_CREATE_INFO_KHR, info);
    info.hinstance = GetModuleHandleA(nullptr), info.hwnd = window;
    return vkCreateWin32SurfaceKHR(instance, &info, nullptr, &surface);
}

static VkResult make_chain(uint32_t width, uint32_t height, bool pass_old)
{
    VkSwapchainKHR old = chain;
    VkSwapchainCreateInfoKHR T(SWAPCHAIN_CREATE_INFO_KHR, info);
    info.surface = surface, info.minImageCount = 3, info.imageFormat = VK_FORMAT_B8G8R8A8_UNORM;
    info.imageExtent = {width, height}, info.imageArrayLayers = 1;
    info.imageUsage = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT | VK_IMAGE_USAGE_TRANSFER_DST_BIT;
    info.preTransform = VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR, info.compositeAlpha = VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR;
    info.presentMode = VK_PRESENT_MODE_IMMEDIATE_KHR, info.clipped = VK_TRUE;
    info.oldSwapchain = pass_old ? old : VK_NULL_HANDLE;
    if (!pass_old && old)
        vkDestroySwapchainKHR(device, old, nullptr), old = chain = VK_NULL_HANDLE;
    VkResult result = vkCreateSwapchainKHR(device, &info, nullptr, &chain);
    if (old)
        vkDestroySwapchainKHR(device, old, nullptr);
    return result;
}

// Draws one colour. The result of the present, or the error before it.
static VkResult frame(uint32_t n)
{
    uint32_t index = 0, count = 0;
    VkResult result = vkAcquireNextImageKHR(device, chain, 2000000000ull, acquired, VK_NULL_HANDLE, &index);
    if (result && result != VK_SUBOPTIMAL_KHR)
        return result;
    vkGetSwapchainImagesKHR(device, chain, &count, nullptr);
    std::vector<VkImage> images(count);
    vkGetSwapchainImagesKHR(device, chain, &count, images.data());
    VkCommandBufferBeginInfo T(COMMAND_BUFFER_BEGIN_INFO, begin);
    vkBeginCommandBuffer(commands, &begin);
    VkImageMemoryBarrier T(IMAGE_MEMORY_BARRIER, barrier);
    barrier.dstAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT, barrier.newLayout = VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL;
    barrier.image = images[index], barrier.subresourceRange = {VK_IMAGE_ASPECT_COLOR_BIT, 0, 1, 0, 1};
    vkCmdPipelineBarrier(commands, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_TRANSFER_BIT, 0, 0, nullptr, 0, nullptr, 1, &barrier);
    VkClearColorValue color = {{(float)(n % 32) / 32, 0.3f, 0.5f, 1}};
    vkCmdClearColorImage(commands, images[index], VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, &color, 1, &barrier.subresourceRange);
    barrier.srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT, barrier.dstAccessMask = 0;
    barrier.oldLayout = VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, barrier.newLayout = VK_IMAGE_LAYOUT_PRESENT_SRC_KHR;
    vkCmdPipelineBarrier(commands, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT, 0, 0, nullptr, 0, nullptr, 1, &barrier);
    vkEndCommandBuffer(commands);
    VkPipelineStageFlags stage = VK_PIPELINE_STAGE_TRANSFER_BIT;
    VkSubmitInfo T(SUBMIT_INFO, submit);
    submit.waitSemaphoreCount = 1, submit.pWaitSemaphores = &acquired, submit.pWaitDstStageMask = &stage;
    submit.commandBufferCount = 1, submit.pCommandBuffers = &commands;
    submit.signalSemaphoreCount = 1, submit.pSignalSemaphores = &drawn;
    if ((result = vkQueueSubmit(queue, 1, &submit, VK_NULL_HANDLE)))
        return result;
    VkPresentInfoKHR T(PRESENT_INFO_KHR, present);
    present.waitSemaphoreCount = 1, present.pWaitSemaphores = &drawn;
    present.swapchainCount = 1, present.pSwapchains = &chain, present.pImageIndices = &index;
    result = vkQueuePresentKHR(queue, &present);
    vkQueueWaitIdle(queue);
    return result;
}

static void messages(DWORD ms)
{
    const double end = now_us() + ms * 1000.0;
    do
    {
        MSG message;
        while (PeekMessageA(&message, nullptr, 0, 0, PM_REMOVE))
            DispatchMessageA(&message);
        Sleep(1);
    } while (now_us() < end);
}

// `count` swap chains of a frame each, and what the presents said.
static void remake(const char *name, uint32_t width, uint32_t height, int count, bool pass_old, bool new_surface)
{
    int suboptimal = 0;
    VkResult result = VK_SUCCESS;
    char text[96];
    for (int i = 0; i < count && result >= 0; ++i)
    {
        if (new_surface)
        {
            if (chain)
                vkDestroySwapchainKHR(device, chain, nullptr), chain = VK_NULL_HANDLE;
            vkDestroySurfaceKHR(instance, surface, nullptr);
            result = make_surface();
        }
        if (result >= 0 && (result = make_chain(width, height, pass_old)) >= 0)
            result = frame(i);
        suboptimal += result == VK_SUBOPTIMAL_KHR;
        messages(0);
    }
    snprintf(text, sizeof text, "%s_made", name);
    check(text, result >= 0, "VkResult %d", result);
    snprintf(text, sizeof text, "%s_optimal", name);
    check(text, !suboptimal, "%d of %d presents said VK_SUBOPTIMAL_KHR", suboptimal, count);
}

int main(int argc, char **argv)
{
    start("remade-vulkan", argc, argv);
    const char *given = option(argc, argv, "--count");
    const int count = given ? atoi(given) : 60;
    HMODULE loader = LoadLibraryA("vulkan-1.dll");
    auto get = loader ? (PFN_vkGetInstanceProcAddr)(void *)GetProcAddress(loader, "vkGetInstanceProcAddr") : nullptr;
    if (!check("loader", get))
        return finish(3);
    const char *const instance_extensions[] = {VK_KHR_SURFACE_EXTENSION_NAME, VK_KHR_WIN32_SURFACE_EXTENSION_NAME};
    const char *const device_extensions[] = {VK_KHR_SWAPCHAIN_EXTENSION_NAME};
    VkApplicationInfo T(APPLICATION_INFO, app);
    app.apiVersion = VK_API_VERSION_1_1;
    VkInstanceCreateInfo T(INSTANCE_CREATE_INFO, ici);
    ici.pApplicationInfo = &app, ici.enabledExtensionCount = 2, ici.ppEnabledExtensionNames = instance_extensions;
    auto create = (PFN_vkCreateInstance)get(nullptr, "vkCreateInstance");
    if (!check("instance", !create(&ici, nullptr, &instance)))
        return finish(3);
#define X(n) n = (PFN_##n)get(instance, #n);
    FUNCS(X)
#undef X
    uint32_t one = 1;
    vkEnumeratePhysicalDevices(instance, &one, &physical);
    float priority = 1;
    VkDeviceQueueCreateInfo T(DEVICE_QUEUE_CREATE_INFO, qci);
    qci.queueCount = 1, qci.pQueuePriorities = &priority;
    VkDeviceCreateInfo T(DEVICE_CREATE_INFO, dci);
    dci.queueCreateInfoCount = 1, dci.pQueueCreateInfos = &qci, dci.enabledExtensionCount = 1, dci.ppEnabledExtensionNames = device_extensions;
    if (!check("device", one && !vkCreateDevice(physical, &dci, nullptr, &device)))
        return finish(3);
    vkGetDeviceQueue(device, 0, 0, &queue);
    VkCommandPoolCreateInfo T(COMMAND_POOL_CREATE_INFO, cpi);
    cpi.flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT;
    VkCommandPool pool;
    vkCreateCommandPool(device, &cpi, nullptr, &pool);
    VkCommandBufferAllocateInfo T(COMMAND_BUFFER_ALLOCATE_INFO, cai);
    cai.commandPool = pool, cai.commandBufferCount = 1;
    vkAllocateCommandBuffers(device, &cai, &commands);
    VkSemaphoreCreateInfo T(SEMAPHORE_CREATE_INFO, sci);
    vkCreateSemaphore(device, &sci, nullptr, &acquired), vkCreateSemaphore(device, &sci, nullptr, &drawn);

    WNDCLASSA type = {};
    type.lpfnWndProc = DefWindowProcA, type.lpszClassName = "HydraRemade";
    RegisterClassA(&type);
    const uint32_t width = 320, height = 240;
    window = CreateWindowExA(WS_EX_NOACTIVATE, "HydraRemade", "Hydra swap chain test", WS_POPUP, 40, 80, width, height, nullptr, nullptr, nullptr, nullptr);
    ShowWindow(window, SW_SHOWNOACTIVATE);
    messages(500);
    if (!check("surface", !make_surface()))
        return finish(3);
    VkSurfaceCapabilitiesKHR caps = {};
    vkGetPhysicalDeviceSurfaceCapabilitiesKHR(physical, surface, &caps);
    info("extent", "%ux%u, %u to %u images", caps.currentExtent.width, caps.currentExtent.height, caps.minImageCount, caps.maxImageCount);
    // A program that knows nothing of DPI is told a smaller screen than the display mode has.
    DEVMODEW mode = {};
    mode.dmSize = sizeof mode;
    EnumDisplaySettingsW(nullptr, ENUM_CURRENT_SETTINGS, &mode);
    const int told = GetSystemMetrics(SM_CXSCREEN);
    check("window_is_scaled", (int)mode.dmPelsWidth > told, "the screen has %lu dots, told are %d", mode.dmPelsWidth, told);

    // One swap chain for many frames, as a game wants it.
    int suboptimal = 0;
    VkResult result = make_chain(width, height, false);
    for (int i = 0; i < count && result >= 0; ++i, messages(0))
        suboptimal += (result = frame(i)) == VK_SUBOPTIMAL_KHR;
    check("scaled_presents", result >= 0, "VkResult %d", result);
    check("scaled_optimal", !suboptimal, "%d of %d presents said VK_SUBOPTIMAL_KHR", suboptimal, count);
    remake("same_size", width, height, count, true, false);
    remake("destroyed_first", width, height, count, false, false);
    remake("new_surface", width, height, count, false, true);
    // A window that has really changed still says so.
    make_chain(width, height, true);
    frame(0);
    SetWindowPos(window, nullptr, 0, 0, width / 2, height / 2, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
    messages(300);
    VkResult said = frame(1);
    check("resized_said", said == VK_SUBOPTIMAL_KHR || said == VK_ERROR_OUT_OF_DATE_KHR, "VkResult %d", said);
    DestroyWindow(window);
    return finish(0);
}
