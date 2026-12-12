use hydra_overlay_host::protocol::reason;

pub fn reason_text(code: u32) -> &'static str {
    match code {
        reason::HOOKS_FAILED => "the hooks could not be installed yet",
        reason::PANIC => "the hook paused after an internal error",
        reason::QUEUE_PENDING => "waiting for the Direct3D 12 command queue",
        reason::RENDERER_FAILED => "the renderer failed and will retry",
        reason::DEVICE_REMOVED => "the device was removed or reset",
        reason::DX10_PASSTHROUGH => "Direct3D 10 is not drawn yet",
        reason::UPLOAD_FAILED => "the frame upload failed and will retry",
        reason::NO_SESSION => "no session found yet",
        reason::UNSUPPORTED_SWAP_CHAIN => "an unsupported swap chain",
        reason::NO_GRAPHICS_QUEUE => "the present queue has no graphics support right now",
        reason::VULKAN_SETUP => "the Vulkan overlay target failed and will retry",
        reason::GL_UNSUPPORTED => "this OpenGL context is too old or not desktop OpenGL",
        reason::GL_ERROR => "the OpenGL draw raised an error and will retry",
        _ => "an unknown reason",
    }
}
