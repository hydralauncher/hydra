use std::collections::HashMap;

use ash::vk;
use hydra_overlay_protocol::SessionView;
use parking_lot::Mutex;

use crate::renderer::Renderer;
use crate::texture::Texture;

const TEARDOWN_WAIT_NANOS: u64 = 1_000_000_000;

struct Slot {
    view: vk::ImageView,
    framebuffer: vk::Framebuffer,
    fence: vk::Fence,
    semaphore: vk::Semaphore,
    descriptor_set: vk::DescriptorSet,
    texture: Option<Texture>,
    uploaded_seq: u32,
    placement: hydra_overlay_protocol::Placement,
    previous_placement: Option<hydra_overlay_protocol::Placement>,
    family: Option<u32>,
    previous: Option<Texture>,
}

struct Commands {
    pool: vk::CommandPool,
    buffers: Vec<vk::CommandBuffer>,
}

struct State {
    slots: Vec<Slot>,
    commands: HashMap<u32, Commands>,
    scratch: Vec<u8>,
}

pub(crate) struct Target {
    device: ash::Device,
    memory: vk::PhysicalDeviceMemoryProperties,
    extent: vk::Extent2D,
    render_pass: vk::RenderPass,
    pipeline: vk::Pipeline,
    descriptor_pool: vk::DescriptorPool,
    texture_format: vk::Format,
    state: Mutex<State>,
}

pub(crate) struct Submission<'a> {
    pub(crate) queue: vk::Queue,
    pub(crate) family: u32,
    pub(crate) image: usize,
    pub(crate) waits: &'a [vk::Semaphore],
}

impl Target {
    pub(crate) fn new(
        device: ash::Device,
        renderer: &Renderer,
        memory: vk::PhysicalDeviceMemoryProperties,
        images: &[vk::Image],
        format: vk::Format,
        extent: vk::Extent2D,
    ) -> Result<Self, vk::Result> {
        let target = Self {
            device,
            memory,
            extent,
            render_pass: vk::RenderPass::null(),
            pipeline: vk::Pipeline::null(),
            descriptor_pool: vk::DescriptorPool::null(),
            texture_format: if matches!(
                format,
                vk::Format::B8G8R8A8_SRGB | vk::Format::R8G8B8A8_SRGB
            ) {
                vk::Format::R8G8B8A8_SRGB
            } else {
                vk::Format::R8G8B8A8_UNORM
            },
            state: Mutex::new(State {
                slots: Vec::with_capacity(images.len()),
                commands: HashMap::new(),
                scratch: Vec::new(),
            }),
        };
        target.build(renderer, images, format)
    }

    fn build(
        mut self,
        renderer: &Renderer,
        images: &[vk::Image],
        format: vk::Format,
    ) -> Result<Self, vk::Result> {
        self.render_pass = self.create_render_pass(format)?;
        self.pipeline = renderer.create_pipeline(self.render_pass)?;
        self.create_descriptors(renderer, images.len())?;
        for image in images {
            let slot = self.create_slot(*image, format)?;
            self.state.get_mut().slots.push(slot);
        }
        self.allocate_descriptors(renderer)?;
        Ok(self)
    }

    fn create_descriptors(&mut self, _renderer: &Renderer, count: usize) -> Result<(), vk::Result> {
        let sizes = [
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(count as u32),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::SAMPLER)
                .descriptor_count(count as u32),
        ];
        self.descriptor_pool = unsafe {
            self.device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .max_sets(count as u32)
                    .pool_sizes(&sizes),
                None,
            )?
        };
        Ok(())
    }

    fn allocate_descriptors(&mut self, renderer: &Renderer) -> Result<(), vk::Result> {
        let state = self.state.get_mut();
        let layouts = vec![renderer.set_layout; state.slots.len()];
        let sets = unsafe {
            self.device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(self.descriptor_pool)
                    .set_layouts(&layouts),
            )?
        };
        for (slot, set) in state.slots.iter_mut().zip(sets) {
            slot.descriptor_set = set;
            let sampler = [vk::DescriptorImageInfo::default().sampler(renderer.sampler)];
            unsafe {
                self.device.update_descriptor_sets(
                    &[vk::WriteDescriptorSet::default()
                        .dst_set(set)
                        .dst_binding(1)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&sampler)],
                    &[],
                );
            }
        }
        Ok(())
    }

    fn create_render_pass(&self, format: vk::Format) -> Result<vk::RenderPass, vk::Result> {
        let attachments = [vk::AttachmentDescription::default()
            .format(format)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::LOAD)
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::PRESENT_SRC_KHR)
            .final_layout(vk::ImageLayout::PRESENT_SRC_KHR)];
        let references = [vk::AttachmentReference::default()
            .attachment(0)
            .layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)];
        let subpasses = [vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&references)];
        let dependencies = [
            vk::SubpassDependency::default()
                .src_subpass(vk::SUBPASS_EXTERNAL)
                .dst_subpass(0)
                .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
                .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
                .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
                .dst_access_mask(
                    vk::AccessFlags::COLOR_ATTACHMENT_READ
                        | vk::AccessFlags::COLOR_ATTACHMENT_WRITE,
                ),
            vk::SubpassDependency::default()
                .src_subpass(0)
                .dst_subpass(vk::SUBPASS_EXTERNAL)
                .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
                .dst_stage_mask(vk::PipelineStageFlags::BOTTOM_OF_PIPE)
                .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
                .dst_access_mask(vk::AccessFlags::empty()),
        ];
        unsafe {
            self.device.create_render_pass(
                &vk::RenderPassCreateInfo::default()
                    .attachments(&attachments)
                    .subpasses(&subpasses)
                    .dependencies(&dependencies),
                None,
            )
        }
    }

    fn create_slot(&self, image: vk::Image, format: vk::Format) -> Result<Slot, vk::Result> {
        let mut slot = Slot {
            view: vk::ImageView::null(),
            framebuffer: vk::Framebuffer::null(),
            fence: vk::Fence::null(),
            semaphore: vk::Semaphore::null(),
            descriptor_set: vk::DescriptorSet::null(),
            texture: None,
            uploaded_seq: 0,
            placement: Default::default(),
            previous_placement: None,
            family: None,
            previous: None,
        };
        if let Err(error) = self.fill_slot(&mut slot, image, format) {
            self.destroy_slot(&slot);
            return Err(error);
        }
        Ok(slot)
    }

    fn fill_slot(
        &self,
        slot: &mut Slot,
        image: vk::Image,
        format: vk::Format,
    ) -> Result<(), vk::Result> {
        unsafe {
            slot.view = self.device.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(image)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(format)
                    .subresource_range(crate::texture::color_range()),
                None,
            )?;
            let attachments = [slot.view];
            slot.framebuffer = self.device.create_framebuffer(
                &vk::FramebufferCreateInfo::default()
                    .render_pass(self.render_pass)
                    .attachments(&attachments)
                    .width(self.extent.width)
                    .height(self.extent.height)
                    .layers(1),
                None,
            )?;
            slot.fence = self.signaled_fence()?;
            slot.semaphore = self
                .device
                .create_semaphore(&vk::SemaphoreCreateInfo::default(), None)?;
        }
        Ok(())
    }

    fn signaled_fence(&self) -> Result<vk::Fence, vk::Result> {
        unsafe {
            self.device.create_fence(
                &vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED),
                None,
            )
        }
    }

    fn destroy_slot(&self, slot: &Slot) {
        unsafe {
            self.device.destroy_semaphore(slot.semaphore, None);
            self.device.destroy_fence(slot.fence, None);
            self.device.destroy_framebuffer(slot.framebuffer, None);
            self.device.destroy_image_view(slot.view, None);
        }
    }

    pub(crate) fn extent(&self) -> vk::Extent2D {
        self.extent
    }

    pub(crate) fn draw(
        &self,
        renderer: &Renderer,
        view: &SessionView,
        submission: &Submission<'_>,
    ) -> Result<Option<(vk::Semaphore, u32)>, vk::Result> {
        let Some(mut state) = self.state.try_lock() else {
            return Ok(None);
        };
        let Some(slot) = state.slots.get(submission.image) else {
            return Ok(None);
        };
        match unsafe { self.device.get_fence_status(slot.fence) } {
            Ok(true) => {}
            Ok(false) => return Ok(None),
            Err(error) => return Err(error),
        }
        let uploaded =
            self.refresh_texture(&mut state, view, submission.image, submission.family)?;
        if !state.slots[submission.image]
            .texture
            .as_ref()
            .is_some_and(|texture| {
                (texture.initialized
                    && state.slots[submission.image].family == Some(submission.family))
                    || uploaded.is_some()
            })
        {
            return Ok(None);
        }
        let recorded = self
            .command_buffer(&mut state, submission)
            .and_then(|command_buffer| {
                self.record(
                    renderer,
                    &mut state,
                    command_buffer,
                    submission.image,
                    uploaded.is_some(),
                )
                .map(|()| command_buffer)
            });
        let command_buffer = match recorded {
            Ok(command_buffer) => command_buffer,
            Err(error) => {
                self.rollback(&mut state, submission.image);
                return Err(error);
            }
        };
        let slot = &state.slots[submission.image];
        let (semaphore, fence) = (slot.semaphore, slot.fence);
        let command_buffers = [command_buffer];
        let signals = [semaphore];
        let stages = vec![vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT; submission.waits.len()];
        let submit = vk::SubmitInfo::default()
            .wait_semaphores(submission.waits)
            .wait_dst_stage_mask(&stages)
            .command_buffers(&command_buffers)
            .signal_semaphores(&signals);
        let submitted = unsafe {
            match self.device.reset_fences(&[fence]) {
                Ok(()) => self.device.queue_submit(submission.queue, &[submit], fence),
                Err(error) => {
                    self.rollback(&mut state, submission.image);
                    return Err(error);
                }
            }
        };
        match submitted {
            Ok(()) => {
                if let Some(seq) = uploaded {
                    let slot = &mut state.slots[submission.image];
                    if let Some(texture) = slot.texture.as_mut() {
                        texture.initialized = true;
                    }
                    slot.uploaded_seq = seq;
                    slot.previous_placement = None;
                    slot.family = Some(submission.family);
                    if let Some(mut previous) = slot.previous.take() {
                        previous.destroy(&self.device);
                    }
                }
                Ok(Some((
                    semaphore,
                    state.slots[submission.image].uploaded_seq,
                )))
            }
            Err(error) => {
                self.rollback(&mut state, submission.image);
                self.rearm(&mut state, submission.image);
                Err(error)
            }
        }
    }

    fn rearm(&self, state: &mut State, image: usize) {
        if let Ok(fence) = self.signaled_fence() {
            let slot = &mut state.slots[image];
            unsafe { self.device.destroy_fence(slot.fence, None) };
            slot.fence = fence;
        }
    }

    fn refresh_texture(
        &self,
        state: &mut State,
        view: &SessionView,
        image: usize,
        family: u32,
    ) -> Result<Option<u32>, vk::Result> {
        let slot = &state.slots[image];
        if slot.family == Some(family)
            && slot
                .texture
                .as_ref()
                .is_some_and(|texture| texture.initialized)
            && slot.uploaded_seq == view.frame_seq()
        {
            return Ok(None);
        }
        let Some(frame) = view.copy_frame(&mut state.scratch) else {
            return Ok(None);
        };
        let slot = &mut state.slots[image];
        let fits = slot
            .texture
            .as_ref()
            .is_some_and(|texture| texture.fits(frame.width, frame.height))
            && slot.family.is_none_or(|owner| owner == family);
        if fits && slot.uploaded_seq == frame.seq {
            return Ok(None);
        }
        if !fits {
            let texture = Texture::create(
                &self.device,
                &self.memory,
                frame.width,
                frame.height,
                self.texture_format,
            )?;
            self.bind_texture(slot.descriptor_set, &texture);
            slot.previous = slot.texture.replace(texture);
        }
        if let Some(texture) = slot.texture.as_mut() {
            texture.pixels()[..state.scratch.len()].copy_from_slice(&state.scratch);
        }
        slot.previous_placement = Some(slot.placement);
        slot.placement = frame.placement;
        Ok(Some(frame.seq))
    }

    fn rollback(&self, state: &mut State, image: usize) {
        let slot = &mut state.slots[image];
        if let Some(placement) = slot.previous_placement.take() {
            slot.placement = placement;
        }
        if let Some(previous) = slot.previous.take() {
            self.bind_texture(slot.descriptor_set, &previous);
            if let Some(mut failed) = slot.texture.replace(previous) {
                failed.destroy(&self.device);
            }
        }
    }

    fn bind_texture(&self, set: vk::DescriptorSet, texture: &Texture) {
        let image = [vk::DescriptorImageInfo::default()
            .image_view(texture.view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        unsafe {
            self.device.update_descriptor_sets(
                &[vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&image)],
                &[],
            );
        }
    }

    fn command_buffer(
        &self,
        state: &mut State,
        submission: &Submission<'_>,
    ) -> Result<vk::CommandBuffer, vk::Result> {
        if !state.commands.contains_key(&submission.family) {
            let commands = self.create_commands(submission.family, state.slots.len())?;
            state.commands.insert(submission.family, commands);
        }
        Ok(state.commands[&submission.family].buffers[submission.image])
    }

    fn create_commands(&self, family: u32, images: usize) -> Result<Commands, vk::Result> {
        unsafe {
            let pool = self.device.create_command_pool(
                &vk::CommandPoolCreateInfo::default()
                    .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER)
                    .queue_family_index(family),
                None,
            )?;
            let allocated = self.device.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(images as u32),
            );
            match allocated {
                Ok(buffers) => Ok(Commands { pool, buffers }),
                Err(error) => {
                    self.device.destroy_command_pool(pool, None);
                    Err(error)
                }
            }
        }
    }

    fn record(
        &self,
        renderer: &Renderer,
        state: &mut State,
        command_buffer: vk::CommandBuffer,
        image: usize,
        upload: bool,
    ) -> Result<(), vk::Result> {
        let area = vk::Rect2D {
            offset: vk::Offset2D { x: 0, y: 0 },
            extent: self.extent,
        };
        let texture = state.slots[image]
            .texture
            .as_ref()
            .ok_or(vk::Result::ERROR_INITIALIZATION_FAILED)?;
        let placement = state.slots[image].placement.target(
            texture.extent.width,
            texture.extent.height,
            self.extent.width,
            self.extent.height,
        );
        let viewport = vk::Viewport {
            x: placement.x,
            y: placement.y,
            width: placement.width,
            height: placement.height,
            min_depth: 0.0,
            max_depth: 1.0,
        };
        let x = placement.x.floor() as i32;
        let y = placement.y.floor() as i32;
        let scissor = vk::Rect2D {
            offset: vk::Offset2D { x, y },
            extent: vk::Extent2D {
                width: (placement.x + placement.width).ceil() as u32 - x as u32,
                height: (placement.y + placement.height).ceil() as u32 - y as u32,
            },
        };
        let framebuffer = state.slots[image].framebuffer;
        let device = &self.device;
        unsafe {
            device.reset_command_buffer(command_buffer, vk::CommandBufferResetFlags::empty())?;
            device.begin_command_buffer(
                command_buffer,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
            if upload && let Some(texture) = state.slots[image].texture.as_mut() {
                texture.record_upload(device, command_buffer);
            }
            device.cmd_begin_render_pass(
                command_buffer,
                &vk::RenderPassBeginInfo::default()
                    .render_pass(self.render_pass)
                    .framebuffer(framebuffer)
                    .render_area(area),
                vk::SubpassContents::INLINE,
            );
            device.cmd_bind_pipeline(
                command_buffer,
                vk::PipelineBindPoint::GRAPHICS,
                self.pipeline,
            );
            device.cmd_set_viewport(command_buffer, 0, &[viewport]);
            device.cmd_set_scissor(command_buffer, 0, &[scissor]);
            device.cmd_bind_descriptor_sets(
                command_buffer,
                vk::PipelineBindPoint::GRAPHICS,
                renderer.pipeline_layout,
                0,
                &[state.slots[image].descriptor_set],
                &[],
            );
            device.cmd_draw(command_buffer, 3, 1, 0, 0);
            device.cmd_end_render_pass(command_buffer);
            device.end_command_buffer(command_buffer)?;
        }
        Ok(())
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        let mut state = std::mem::replace(
            self.state.get_mut(),
            State {
                slots: Vec::new(),
                commands: HashMap::new(),
                scratch: Vec::new(),
            },
        );
        unsafe {
            let fences: Vec<_> = state.slots.iter().map(|slot| slot.fence).collect();
            let finished = fences.is_empty()
                || matches!(
                    self.device
                        .wait_for_fences(&fences, true, TEARDOWN_WAIT_NANOS),
                    Ok(()) | Err(vk::Result::ERROR_DEVICE_LOST)
                );
            if !finished {
                return;
            }
            for slot in &mut state.slots {
                if let Some(texture) = slot.texture.as_mut() {
                    texture.destroy(&self.device);
                }
                if let Some(texture) = slot.previous.as_mut() {
                    texture.destroy(&self.device);
                }
                self.destroy_slot(slot);
            }
            for commands in state.commands.values() {
                self.device.destroy_command_pool(commands.pool, None);
            }
            self.device
                .destroy_descriptor_pool(self.descriptor_pool, None);
            self.device.destroy_pipeline(self.pipeline, None);
            self.device.destroy_render_pass(self.render_pass, None);
        }
    }
}
