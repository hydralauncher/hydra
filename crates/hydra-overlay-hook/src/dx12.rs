use std::ffi::c_void;
use std::mem::ManuallyDrop;

use windows::Win32::Foundation::{CloseHandle, HANDLE, RECT};
use windows::Win32::Graphics::Direct3D::{D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob};
use windows::Win32::Graphics::Direct3D12::{
    D3D_ROOT_SIGNATURE_VERSION_1, D3D12_BLEND_INV_SRC_ALPHA, D3D12_BLEND_ONE, D3D12_BLEND_OP_ADD,
    D3D12_BLEND_SRC_ALPHA, D3D12_COLOR_WRITE_ENABLE_ALL, D3D12_COMMAND_LIST_TYPE_DIRECT,
    D3D12_COMPARISON_FUNC_NEVER, D3D12_CPU_DESCRIPTOR_HANDLE, D3D12_CPU_PAGE_PROPERTY_UNKNOWN,
    D3D12_CULL_MODE_NONE, D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING, D3D12_DESCRIPTOR_HEAP_DESC,
    D3D12_DESCRIPTOR_HEAP_FLAG_NONE, D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
    D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, D3D12_DESCRIPTOR_HEAP_TYPE_RTV, D3D12_DESCRIPTOR_RANGE,
    D3D12_DESCRIPTOR_RANGE_TYPE_SRV, D3D12_FENCE_FLAG_NONE, D3D12_FILL_MODE_SOLID,
    D3D12_FILTER_MIN_MAG_MIP_LINEAR, D3D12_GRAPHICS_PIPELINE_STATE_DESC, D3D12_HEAP_FLAG_NONE,
    D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_DEFAULT, D3D12_HEAP_TYPE_UPLOAD,
    D3D12_MEMORY_POOL_UNKNOWN, D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
    D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE, D3D12_RENDER_TARGET_BLEND_DESC,
    D3D12_RENDER_TARGET_VIEW_DESC, D3D12_RENDER_TARGET_VIEW_DESC_0, D3D12_RESOURCE_BARRIER,
    D3D12_RESOURCE_BARRIER_0, D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
    D3D12_RESOURCE_BARRIER_FLAG_NONE, D3D12_RESOURCE_BARRIER_TYPE_TRANSITION, D3D12_RESOURCE_DESC,
    D3D12_RESOURCE_DIMENSION_BUFFER, D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_FLAG_NONE,
    D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_GENERIC_READ,
    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_PRESENT,
    D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATES, D3D12_RESOURCE_TRANSITION_BARRIER,
    D3D12_ROOT_CONSTANTS, D3D12_ROOT_DESCRIPTOR_TABLE, D3D12_ROOT_PARAMETER,
    D3D12_ROOT_PARAMETER_0, D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
    D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE, D3D12_ROOT_SIGNATURE_DESC,
    D3D12_ROOT_SIGNATURE_FLAG_NONE, D3D12_RTV_DIMENSION_TEXTURE2D, D3D12_SHADER_BYTECODE,
    D3D12_SHADER_RESOURCE_VIEW_DESC, D3D12_SHADER_RESOURCE_VIEW_DESC_0,
    D3D12_SHADER_VISIBILITY_PIXEL, D3D12_SRV_DIMENSION_TEXTURE2D,
    D3D12_STATIC_BORDER_COLOR_TRANSPARENT_BLACK, D3D12_STATIC_SAMPLER_DESC, D3D12_TEX2D_RTV,
    D3D12_TEX2D_SRV, D3D12_TEXTURE_ADDRESS_MODE_CLAMP, D3D12_TEXTURE_COPY_LOCATION,
    D3D12_TEXTURE_COPY_LOCATION_0, D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
    D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX, D3D12_TEXTURE_LAYOUT_ROW_MAJOR, D3D12_VIEWPORT,
    D3D12SerializeRootSignature, ID3D12CommandAllocator, ID3D12CommandList, ID3D12CommandQueue,
    ID3D12DescriptorHeap, ID3D12Device, ID3D12Fence, ID3D12GraphicsCommandList,
    ID3D12PipelineState, ID3D12Resource, ID3D12RootSignature,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{IDXGISwapChain, IDXGISwapChain3};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::Interface;

use crate::format::view_format;
use crate::guard::Submitting;
use hydra_overlay_client::frame::StagedFrame;

const VERTEX_SHADER: &[u8] = include_bytes!("../shaders/overlay_vs.dxbc");
const PIXEL_SHADER: &[u8] = include_bytes!("../shaders/overlay_ps.dxbc");
const PITCH_ALIGNMENT: u32 = 256;
const CONSTANTS: u32 = 4;
static RETIRED: std::sync::Mutex<Vec<Dx12Renderer>> = std::sync::Mutex::new(Vec::new());

struct FrameSlot {
    allocator: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList,
    fence_value: u64,
}

struct OverlayTexture {
    resource: ID3D12Resource,
    upload: ID3D12Resource,
    mapped: *mut u8,
    pitch: u32,
    width: u32,
    height: u32,
    uploaded_seq: u32,
    upload_value: u64,
    initialized: bool,
}

pub(crate) struct Dx12Renderer {
    device: ID3D12Device,
    root_signature: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
    rtv_heap: ID3D12DescriptorHeap,
    rtv_step: u32,
    srv_heap: ID3D12DescriptorHeap,
    slots: Vec<FrameSlot>,
    fence: ID3D12Fence,
    event: HANDLE,
    last_value: u64,
    signaled: bool,
    texture: Option<OverlayTexture>,
    view_format: DXGI_FORMAT,
    srgb: bool,
}

unsafe impl Send for Dx12Renderer {}

fn transition(
    resource: &ID3D12Resource,
    before: D3D12_RESOURCE_STATES,
    after: D3D12_RESOURCE_STATES,
) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                pResource: unsafe { std::mem::transmute_copy(resource) },
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                StateBefore: before,
                StateAfter: after,
            }),
        },
    }
}

fn required<T>(value: Option<T>) -> windows::core::Result<T> {
    value.ok_or_else(windows::core::Error::empty)
}

fn buffer_description(width: u64) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Alignment: 0,
        Width: width,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_UNKNOWN,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_NONE,
    }
}

fn heap(kind: windows::Win32::Graphics::Direct3D12::D3D12_HEAP_TYPE) -> D3D12_HEAP_PROPERTIES {
    D3D12_HEAP_PROPERTIES {
        Type: kind,
        CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_UNKNOWN,
        MemoryPoolPreference: D3D12_MEMORY_POOL_UNKNOWN,
        CreationNodeMask: 1,
        VisibleNodeMask: 1,
    }
}

impl Dx12Renderer {
    pub(crate) fn new(
        device: ID3D12Device,
        swap_format: DXGI_FORMAT,
        buffers: u32,
    ) -> windows::core::Result<Self> {
        let (view_format, srgb) = view_format(swap_format);
        let buffers = buffers.clamp(1, 16);
        let root_signature = create_root_signature(&device)?;
        let pipeline = create_pipeline(&device, &root_signature, view_format)?;
        let rtv_heap: ID3D12DescriptorHeap = unsafe {
            device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                NumDescriptors: buffers,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
                NodeMask: 0,
            })
        }?;
        let srv_heap: ID3D12DescriptorHeap = unsafe {
            device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: 1,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })
        }?;
        let mut slots = Vec::with_capacity(buffers as usize);
        for _ in 0..buffers {
            let allocator: ID3D12CommandAllocator =
                unsafe { device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT) }?;
            let list: ID3D12GraphicsCommandList = unsafe {
                device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None)
            }?;
            unsafe { list.Close() }?;
            slots.push(FrameSlot {
                allocator,
                list,
                fence_value: 0,
            });
        }
        let fence: ID3D12Fence = unsafe { device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }?;
        let event = unsafe { CreateEventW(None, false, false, None) }?;
        let rtv_step =
            unsafe { device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV) };
        Ok(Self {
            device,
            root_signature,
            pipeline,
            rtv_heap,
            rtv_step,
            srv_heap,
            slots,
            fence,
            event,
            last_value: 0,
            signaled: true,
            texture: None,
            view_format,
            srgb,
        })
    }

    fn complete(&self) -> bool {
        (self.signaled && unsafe { self.fence.GetCompletedValue() } >= self.last_value)
            || unsafe { self.device.GetDeviceRemovedReason() }.is_err()
    }

    pub(crate) fn wait_idle(&self, milliseconds: u32) -> bool {
        if !self.complete()
            && self.signaled
            && unsafe { self.fence.SetEventOnCompletion(self.last_value, self.event) }.is_ok()
        {
            unsafe { WaitForSingleObject(self.event, milliseconds) };
        }
        self.complete()
    }

    pub(crate) fn retire(self) {
        if !self.complete() {
            RETIRED
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .push(self);
        }
    }

    pub(crate) fn reap() {
        RETIRED
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .retain(|renderer| !renderer.complete());
    }

    pub(crate) fn draw(
        &mut self,
        swap_chain: &IDXGISwapChain,
        queue: &ID3D12CommandQueue,
        frame: &StagedFrame,
        region: (u32, u32),
    ) -> windows::core::Result<Option<(u32, u32)>> {
        let swap_chain3: IDXGISwapChain3 = swap_chain.cast()?;
        let index = unsafe { swap_chain3.GetCurrentBackBufferIndex() } as usize;
        let completed = unsafe { self.fence.GetCompletedValue() };
        let Some(slot) = self.slots.get(index) else {
            return Err(windows::core::Error::empty());
        };
        if completed < slot.fence_value {
            return Ok(None);
        }
        if !self.ensure_texture(frame)? {
            return Ok(None);
        }
        if self.texture.as_ref().is_some_and(|texture| {
            texture.uploaded_seq != frame.seq && completed < texture.upload_value
        }) {
            return Ok(None);
        }
        let buffer: ID3D12Resource = unsafe { swap_chain.GetBuffer(index as u32) }?;
        let buffer_desc = unsafe { buffer.GetDesc() };
        let target = D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: unsafe { self.rtv_heap.GetCPUDescriptorHandleForHeapStart() }.ptr
                + index * self.rtv_step as usize,
        };
        unsafe {
            self.device.CreateRenderTargetView(
                &buffer,
                Some(&D3D12_RENDER_TARGET_VIEW_DESC {
                    Format: self.view_format,
                    ViewDimension: D3D12_RTV_DIMENSION_TEXTURE2D,
                    Anonymous: D3D12_RENDER_TARGET_VIEW_DESC_0 {
                        Texture2D: D3D12_TEX2D_RTV {
                            MipSlice: 0,
                            PlaneSlice: 0,
                        },
                    },
                }),
                target,
            );
        }
        let width = region.0.clamp(1, buffer_desc.Width as u32);
        let height = region.1.clamp(1, buffer_desc.Height);
        let placement = frame
            .placement
            .target(frame.width, frame.height, width, height);
        let upload = self.upload_pending(frame, completed);
        if upload {
            self.write_upload(frame);
        }
        let slot = &self.slots[index];
        let texture = self
            .texture
            .as_ref()
            .ok_or_else(windows::core::Error::empty)?;
        unsafe {
            slot.allocator.Reset()?;
            slot.list.Reset(&slot.allocator, &self.pipeline)?;
            slot.list.SetDescriptorHeaps(&[Some(self.srv_heap.clone())]);
            if upload {
                self.record_upload(&slot.list, texture);
            }
            slot.list.ResourceBarrier(&[transition(
                &buffer,
                D3D12_RESOURCE_STATE_PRESENT,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
            )]);
            slot.list.OMSetRenderTargets(1, Some(&target), false, None);
            slot.list.RSSetViewports(&[D3D12_VIEWPORT {
                TopLeftX: placement.x,
                TopLeftY: placement.y,
                Width: placement.width,
                Height: placement.height,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]);
            slot.list.RSSetScissorRects(&[RECT {
                left: placement.x.floor() as i32,
                top: placement.y.floor() as i32,
                right: (placement.x + placement.width).ceil() as i32,
                bottom: (placement.y + placement.height).ceil() as i32,
            }]);
            slot.list.SetGraphicsRootSignature(&self.root_signature);
            let constants = [if self.srgb { 1.0f32 } else { 0.0 }, 0.0, 0.0, 0.0];
            slot.list.SetGraphicsRoot32BitConstants(
                0,
                CONSTANTS,
                constants.as_ptr().cast::<c_void>(),
                0,
            );
            slot.list.SetGraphicsRootDescriptorTable(
                1,
                self.srv_heap.GetGPUDescriptorHandleForHeapStart(),
            );
            slot.list
                .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            slot.list.DrawInstanced(3, 1, 0, 0);
            slot.list.ResourceBarrier(&[transition(
                &buffer,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
                D3D12_RESOURCE_STATE_PRESENT,
            )]);
            slot.list.Close()?;
        }
        let list: ID3D12CommandList = slot.list.cast()?;
        let value = self.last_value + 1;
        {
            let _submitting = Submitting::begin();
            unsafe {
                queue.ExecuteCommandLists(&[Some(list)]);
                self.signaled = queue.Signal(&self.fence, value).is_ok();
                if !self.signaled {
                    return Err(windows::core::Error::empty());
                }
            }
        }
        self.last_value = value;
        self.slots[index].fence_value = value;
        if let Some(texture) = self.texture.as_mut()
            && upload
        {
            texture.upload_value = value;
            texture.uploaded_seq = frame.seq;
        }
        Ok(Some((buffer_desc.Width as u32, buffer_desc.Height)))
    }

    fn upload_pending(&self, frame: &StagedFrame, completed: u64) -> bool {
        self.texture.as_ref().is_some_and(|texture| {
            texture.uploaded_seq != frame.seq && completed >= texture.upload_value
        })
    }

    fn write_upload(&self, frame: &StagedFrame) {
        let Some(texture) = self.texture.as_ref() else {
            return;
        };
        let row = frame.width as usize * 4;
        for index in 0..frame.height as usize {
            unsafe {
                std::ptr::copy_nonoverlapping(
                    frame.pixels.as_ptr().add(index * row),
                    texture.mapped.add(index * texture.pitch as usize),
                    row,
                );
            }
        }
    }

    unsafe fn record_upload(&self, list: &ID3D12GraphicsCommandList, texture: &OverlayTexture) {
        unsafe {
            if texture.initialized {
                list.ResourceBarrier(&[transition(
                    &texture.resource,
                    D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                    D3D12_RESOURCE_STATE_COPY_DEST,
                )]);
            }
            let destination = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&texture.resource),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    SubresourceIndex: 0,
                },
            };
            let source = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&texture.upload),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint:
                            windows::Win32::Graphics::Direct3D12::D3D12_SUBRESOURCE_FOOTPRINT {
                                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                                Width: texture.width,
                                Height: texture.height,
                                Depth: 1,
                                RowPitch: texture.pitch,
                            },
                    },
                },
            };
            list.CopyTextureRegion(&destination, 0, 0, 0, &source, None);
            list.ResourceBarrier(&[transition(
                &texture.resource,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            )]);
        }
    }

    fn ensure_texture(&mut self, frame: &StagedFrame) -> windows::core::Result<bool> {
        if self
            .texture
            .as_ref()
            .is_some_and(|texture| texture.width == frame.width && texture.height == frame.height)
        {
            if let Some(texture) = self.texture.as_mut() {
                texture.initialized = texture.initialized || texture.uploaded_seq != 0;
            }
            return Ok(true);
        }
        if !self.complete() {
            return Ok(false);
        }
        let pitch = (frame.width * 4).div_ceil(PITCH_ALIGNMENT) * PITCH_ALIGNMENT;
        let mut resource: Option<ID3D12Resource> = None;
        unsafe {
            self.device.CreateCommittedResource(
                &heap(D3D12_HEAP_TYPE_DEFAULT),
                D3D12_HEAP_FLAG_NONE,
                &D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                    Alignment: 0,
                    Width: u64::from(frame.width),
                    Height: frame.height,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Layout: windows::Win32::Graphics::Direct3D12::D3D12_TEXTURE_LAYOUT_UNKNOWN,
                    Flags: D3D12_RESOURCE_FLAG_NONE,
                },
                D3D12_RESOURCE_STATE_COPY_DEST,
                None,
                &mut resource,
            )
        }?;
        let resource = required(resource)?;
        let mut upload: Option<ID3D12Resource> = None;
        unsafe {
            self.device.CreateCommittedResource(
                &heap(D3D12_HEAP_TYPE_UPLOAD),
                D3D12_HEAP_FLAG_NONE,
                &buffer_description(u64::from(pitch) * u64::from(frame.height)),
                D3D12_RESOURCE_STATE_GENERIC_READ,
                None,
                &mut upload,
            )
        }?;
        let upload = required(upload)?;
        let mut mapped = std::ptr::null_mut();
        unsafe { upload.Map(0, None, Some(&mut mapped)) }?;
        unsafe {
            self.device.CreateShaderResourceView(
                &resource,
                Some(&D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                    ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                        Texture2D: D3D12_TEX2D_SRV {
                            MostDetailedMip: 0,
                            MipLevels: 1,
                            PlaneSlice: 0,
                            ResourceMinLODClamp: 0.0,
                        },
                    },
                }),
                self.srv_heap.GetCPUDescriptorHandleForHeapStart(),
            );
        }
        self.texture = Some(OverlayTexture {
            resource,
            upload,
            mapped: mapped.cast(),
            pitch,
            width: frame.width,
            height: frame.height,
            uploaded_seq: 0,
            upload_value: 0,
            initialized: false,
        });
        Ok(true)
    }
}

impl Drop for Dx12Renderer {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.event);
        }
    }
}

fn create_root_signature(device: &ID3D12Device) -> windows::core::Result<ID3D12RootSignature> {
    let range = D3D12_DESCRIPTOR_RANGE {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
        NumDescriptors: 1,
        BaseShaderRegister: 0,
        RegisterSpace: 0,
        OffsetInDescriptorsFromTableStart: u32::MAX,
    };
    let parameters = [
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                Constants: D3D12_ROOT_CONSTANTS {
                    ShaderRegister: 0,
                    RegisterSpace: 0,
                    Num32BitValues: CONSTANTS,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
        },
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                    NumDescriptorRanges: 1,
                    pDescriptorRanges: &range,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
        },
    ];
    let sampler = D3D12_STATIC_SAMPLER_DESC {
        Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
        AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        MipLODBias: 0.0,
        MaxAnisotropy: 1,
        ComparisonFunc: D3D12_COMPARISON_FUNC_NEVER,
        BorderColor: D3D12_STATIC_BORDER_COLOR_TRANSPARENT_BLACK,
        MinLOD: 0.0,
        MaxLOD: f32::MAX,
        ShaderRegister: 0,
        RegisterSpace: 0,
        ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
    };
    let description = D3D12_ROOT_SIGNATURE_DESC {
        NumParameters: parameters.len() as u32,
        pParameters: parameters.as_ptr(),
        NumStaticSamplers: 1,
        pStaticSamplers: &sampler,
        Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
    };
    let mut blob: Option<ID3DBlob> = None;
    unsafe {
        D3D12SerializeRootSignature(&description, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)
    }?;
    let blob = required(blob)?;
    let bytes = unsafe {
        std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize())
    };
    unsafe { device.CreateRootSignature(0, bytes) }
}

fn create_pipeline(
    device: &ID3D12Device,
    root_signature: &ID3D12RootSignature,
    format: DXGI_FORMAT,
) -> windows::core::Result<ID3D12PipelineState> {
    let mut targets = [D3D12_RENDER_TARGET_BLEND_DESC::default(); 8];
    targets[0] = D3D12_RENDER_TARGET_BLEND_DESC {
        BlendEnable: true.into(),
        SrcBlend: D3D12_BLEND_SRC_ALPHA,
        DestBlend: D3D12_BLEND_INV_SRC_ALPHA,
        BlendOp: D3D12_BLEND_OP_ADD,
        SrcBlendAlpha: D3D12_BLEND_ONE,
        DestBlendAlpha: D3D12_BLEND_INV_SRC_ALPHA,
        BlendOpAlpha: D3D12_BLEND_OP_ADD,
        RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
        ..Default::default()
    };
    let mut formats = [DXGI_FORMAT_UNKNOWN; 8];
    formats[0] = format;
    let mut description = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
        pRootSignature: unsafe { std::mem::transmute_copy(root_signature) },
        VS: D3D12_SHADER_BYTECODE {
            pShaderBytecode: VERTEX_SHADER.as_ptr().cast(),
            BytecodeLength: VERTEX_SHADER.len(),
        },
        PS: D3D12_SHADER_BYTECODE {
            pShaderBytecode: PIXEL_SHADER.as_ptr().cast(),
            BytecodeLength: PIXEL_SHADER.len(),
        },
        SampleMask: u32::MAX,
        PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
        NumRenderTargets: 1,
        RTVFormats: formats,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        ..Default::default()
    };
    description.BlendState.RenderTarget = targets;
    description.RasterizerState.FillMode = D3D12_FILL_MODE_SOLID;
    description.RasterizerState.CullMode = D3D12_CULL_MODE_NONE;
    description.RasterizerState.DepthClipEnable = true.into();
    unsafe { device.CreateGraphicsPipelineState(&description) }
}
