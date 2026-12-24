use std::ffi::c_void;

use windows::Win32::Graphics::Direct3D::{
    D3D_PRIMITIVE_TOPOLOGY, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
};
use windows::Win32::Graphics::Direct3D10::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::IDXGISwapChain;
use windows::core::BOOL;

use crate::format::view_format;
use hydra_overlay_client::frame::StagedFrame;

const VERTEX_SHADER: &[u8] = include_bytes!("../shaders/overlay_vs.dxbc");
const PIXEL_SHADER: &[u8] = include_bytes!("../shaders/overlay_ps.dxbc");
const VIEWPORT_LIMIT: usize = 16;
const TARGET_LIMIT: usize = 8;
const RESOURCE_LIMIT: usize = D3D10_COMMONSHADER_INPUT_RESOURCE_SLOT_COUNT as usize;

pub(crate) struct OverlayTexture {
    texture: ID3D10Texture2D,
    view: ID3D10ShaderResourceView,
    width: u32,
    height: u32,
    uploaded_seq: u32,
}

pub(crate) struct Dx10Renderer {
    device: ID3D10Device,
    vertex_shader: ID3D10VertexShader,
    pixel_shader: ID3D10PixelShader,
    sampler: ID3D10SamplerState,
    blend: ID3D10BlendState,
    rasterizer: ID3D10RasterizerState,
    depth: ID3D10DepthStencilState,
    constants: ID3D10Buffer,
    view_format: DXGI_FORMAT,
    texture: Option<OverlayTexture>,
}

struct SavedState {
    viewports: [D3D10_VIEWPORT; VIEWPORT_LIMIT],
    viewport_count: u32,
    rasterizer: Option<ID3D10RasterizerState>,
    blend: Option<ID3D10BlendState>,
    blend_factor: [f32; 4],
    sample_mask: u32,
    depth: Option<ID3D10DepthStencilState>,
    stencil_ref: u32,
    vertex_resources: [Option<ID3D10ShaderResourceView>; RESOURCE_LIMIT],
    geometry_resources: [Option<ID3D10ShaderResourceView>; RESOURCE_LIMIT],
    pixel_resources: [Option<ID3D10ShaderResourceView>; RESOURCE_LIMIT],
    sampler: [Option<ID3D10SamplerState>; 1],
    constants: [Option<ID3D10Buffer>; 1],
    pixel_shader: Option<ID3D10PixelShader>,
    vertex_shader: Option<ID3D10VertexShader>,
    geometry_shader: Option<ID3D10GeometryShader>,
    topology: D3D_PRIMITIVE_TOPOLOGY,
    input_layout: Option<ID3D10InputLayout>,
    targets: [Option<ID3D10RenderTargetView>; TARGET_LIMIT],
    depth_view: Option<ID3D10DepthStencilView>,
    predicate: Option<ID3D10Predicate>,
    predicate_value: BOOL,
}

impl SavedState {
    unsafe fn capture(device: &ID3D10Device) -> Self {
        let mut saved = Self {
            viewports: [D3D10_VIEWPORT::default(); VIEWPORT_LIMIT],
            viewport_count: VIEWPORT_LIMIT as u32,
            rasterizer: None,
            blend: None,
            blend_factor: [0.0; 4],
            sample_mask: 0,
            depth: None,
            stencil_ref: 0,
            vertex_resources: [const { None }; RESOURCE_LIMIT],
            geometry_resources: [const { None }; RESOURCE_LIMIT],
            pixel_resources: [const { None }; RESOURCE_LIMIT],
            sampler: [None],
            constants: [None],
            pixel_shader: None,
            vertex_shader: None,
            geometry_shader: None,
            topology: D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
            input_layout: None,
            targets: Default::default(),
            depth_view: None,
            predicate: None,
            predicate_value: BOOL::default(),
        };
        unsafe {
            device.RSGetViewports(
                &mut saved.viewport_count,
                Some(saved.viewports.as_mut_ptr()),
            );
            saved.rasterizer = device.RSGetState().ok();
            device.OMGetBlendState(
                Some(&mut saved.blend),
                Some(&mut saved.blend_factor),
                Some(&mut saved.sample_mask),
            );
            device.OMGetDepthStencilState(Some(&mut saved.depth), Some(&mut saved.stencil_ref));
            device.VSGetShaderResources(0, Some(&mut saved.vertex_resources));
            device.GSGetShaderResources(0, Some(&mut saved.geometry_resources));
            device.PSGetShaderResources(0, Some(&mut saved.pixel_resources));
            device.PSGetSamplers(0, Some(&mut saved.sampler));
            device.PSGetConstantBuffers(0, Some(&mut saved.constants));
            saved.pixel_shader = device.PSGetShader().ok();
            saved.vertex_shader = device.VSGetShader().ok();
            saved.geometry_shader = device.GSGetShader().ok();
            saved.topology = device.IAGetPrimitiveTopology();
            saved.input_layout = device.IAGetInputLayout().ok();
            device.OMGetRenderTargets(Some(&mut saved.targets), Some(&mut saved.depth_view));
            device.GetPredication(Some(&mut saved.predicate), Some(&mut saved.predicate_value));
        }
        saved
    }

    unsafe fn restore(self, device: &ID3D10Device) {
        let viewports = (self.viewport_count as usize).min(VIEWPORT_LIMIT);
        unsafe {
            device.RSSetViewports(Some(&self.viewports[..viewports]));
            device.RSSetState(self.rasterizer.as_ref());
            device.OMSetBlendState(self.blend.as_ref(), &self.blend_factor, self.sample_mask);
            device.OMSetDepthStencilState(self.depth.as_ref(), self.stencil_ref);
            device.OMSetRenderTargets(Some(&self.targets), self.depth_view.as_ref());
            device.VSSetShaderResources(0, Some(&self.vertex_resources));
            device.GSSetShaderResources(0, Some(&self.geometry_resources));
            device.PSSetShaderResources(0, Some(&self.pixel_resources));
            device.PSSetSamplers(0, Some(&self.sampler));
            device.PSSetConstantBuffers(0, Some(&self.constants));
            device.PSSetShader(self.pixel_shader.as_ref());
            device.VSSetShader(self.vertex_shader.as_ref());
            device.GSSetShader(self.geometry_shader.as_ref());
            device.IASetPrimitiveTopology(self.topology);
            device.IASetInputLayout(self.input_layout.as_ref());
            device.SetPredication(self.predicate.as_ref(), self.predicate_value.as_bool());
        }
    }
}

impl Dx10Renderer {
    pub(crate) fn new(
        device: ID3D10Device,
        swap_format: DXGI_FORMAT,
    ) -> windows::core::Result<Self> {
        let (view_format, srgb) = view_format(swap_format);
        let mut vertex_shader = None;
        let mut pixel_shader = None;
        let mut sampler = None;
        let mut blend = None;
        let mut rasterizer = None;
        let mut depth = None;
        let mut constants = None;
        let flag = [if srgb { 1.0f32 } else { 0.0 }, 0.0, 0.0, 0.0];
        let initial = D3D10_SUBRESOURCE_DATA {
            pSysMem: flag.as_ptr().cast::<c_void>(),
            ..Default::default()
        };
        unsafe {
            device.CreateVertexShader(VERTEX_SHADER, Some(&mut vertex_shader))?;
            device.CreatePixelShader(PIXEL_SHADER, Some(&mut pixel_shader))?;
            device.CreateSamplerState(
                &D3D10_SAMPLER_DESC {
                    Filter: D3D10_FILTER_MIN_MAG_MIP_LINEAR,
                    AddressU: D3D10_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D10_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D10_TEXTURE_ADDRESS_CLAMP,
                    ComparisonFunc: D3D10_COMPARISON_NEVER,
                    MaxLOD: f32::MAX,
                    ..Default::default()
                },
                Some(&mut sampler),
            )?;
            let mut blended = [BOOL::default(); TARGET_LIMIT];
            blended[0] = true.into();
            let mut mask = [0u8; TARGET_LIMIT];
            mask[0] = D3D10_COLOR_WRITE_ENABLE_ALL.0 as u8;
            device.CreateBlendState(
                &D3D10_BLEND_DESC {
                    AlphaToCoverageEnable: false.into(),
                    BlendEnable: blended,
                    SrcBlend: D3D10_BLEND_SRC_ALPHA,
                    DestBlend: D3D10_BLEND_INV_SRC_ALPHA,
                    BlendOp: D3D10_BLEND_OP_ADD,
                    SrcBlendAlpha: D3D10_BLEND_ONE,
                    DestBlendAlpha: D3D10_BLEND_INV_SRC_ALPHA,
                    BlendOpAlpha: D3D10_BLEND_OP_ADD,
                    RenderTargetWriteMask: mask,
                },
                Some(&mut blend),
            )?;
            device.CreateRasterizerState(
                &D3D10_RASTERIZER_DESC {
                    FillMode: D3D10_FILL_SOLID,
                    CullMode: D3D10_CULL_NONE,
                    DepthClipEnable: true.into(),
                    ..Default::default()
                },
                Some(&mut rasterizer),
            )?;
            device
                .CreateDepthStencilState(&D3D10_DEPTH_STENCIL_DESC::default(), Some(&mut depth))?;
            device.CreateBuffer(
                &D3D10_BUFFER_DESC {
                    ByteWidth: size_of_val(&flag) as u32,
                    Usage: D3D10_USAGE_IMMUTABLE,
                    BindFlags: D3D10_BIND_CONSTANT_BUFFER.0 as u32,
                    ..Default::default()
                },
                Some(&initial),
                Some(&mut constants),
            )?;
        }
        Ok(Self {
            device,
            vertex_shader: required(vertex_shader)?,
            pixel_shader: required(pixel_shader)?,
            sampler: required(sampler)?,
            blend: required(blend)?,
            rasterizer: required(rasterizer)?,
            depth: required(depth)?,
            constants: required(constants)?,
            view_format,
            texture: None,
        })
    }

    pub(crate) fn draw(
        &mut self,
        swap_chain: &IDXGISwapChain,
        frame: &StagedFrame,
        region: (u32, u32),
    ) -> windows::core::Result<(u32, u32)> {
        self.upload(frame)?;
        let device = &self.device;
        let buffer: ID3D10Texture2D = unsafe { swap_chain.GetBuffer(0) }?;
        let mut buffer_desc = D3D10_TEXTURE2D_DESC::default();
        unsafe { buffer.GetDesc(&mut buffer_desc) };
        let multisampled = buffer_desc.SampleDesc.Count > 1;
        let target_desc = D3D10_RENDER_TARGET_VIEW_DESC {
            Format: self.view_format,
            ViewDimension: if multisampled {
                D3D10_RTV_DIMENSION_TEXTURE2DMS
            } else {
                D3D10_RTV_DIMENSION_TEXTURE2D
            },
            Anonymous: D3D10_RENDER_TARGET_VIEW_DESC_0::default(),
        };
        let mut target = None;
        unsafe {
            self.device
                .CreateRenderTargetView(&buffer, Some(&target_desc), Some(&mut target))
        }?;
        let targets = [Some(required(target)?)];
        let width = region.0.clamp(1, buffer_desc.Width);
        let height = region.1.clamp(1, buffer_desc.Height);
        let placement = frame
            .placement
            .target(frame.width, frame.height, width, height);
        let texture = self
            .texture
            .as_ref()
            .ok_or_else(windows::core::Error::empty)?;
        let saved = unsafe { SavedState::capture(device) };
        unsafe {
            device.OMSetRenderTargets(Some(&targets), None::<&ID3D10DepthStencilView>);
            device.RSSetViewports(Some(&[D3D10_VIEWPORT {
                TopLeftX: placement.x.round() as i32,
                TopLeftY: placement.y.round() as i32,
                Width: placement.width.round().max(1.0) as u32,
                Height: placement.height.round().max(1.0) as u32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]));
            device.RSSetState(&self.rasterizer);
            device.OMSetBlendState(&self.blend, &[0.0; 4], u32::MAX);
            device.OMSetDepthStencilState(&self.depth, 0);
            device.IASetInputLayout(None::<&ID3D10InputLayout>);
            device.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            device.VSSetShader(&self.vertex_shader);
            device.GSSetShader(None::<&ID3D10GeometryShader>);
            device.SetPredication(None::<&ID3D10Predicate>, false);
            device.PSSetShader(&self.pixel_shader);
            device.PSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            device.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            device.PSSetShaderResources(0, Some(&[Some(texture.view.clone())]));
            device.Draw(3, 0);
            saved.restore(device);
        }
        Ok((buffer_desc.Width, buffer_desc.Height))
    }

    fn upload(&mut self, frame: &StagedFrame) -> windows::core::Result<()> {
        let current = self.texture.as_ref().is_some_and(|texture| {
            texture.width == frame.width
                && texture.height == frame.height
                && texture.uploaded_seq == frame.seq
        });
        if current {
            return Ok(());
        }
        let reusable = self
            .texture
            .as_ref()
            .is_some_and(|texture| texture.width == frame.width && texture.height == frame.height);
        if !reusable {
            self.texture = Some(self.create_texture(frame.width, frame.height)?);
        }
        let texture = self
            .texture
            .as_mut()
            .ok_or_else(windows::core::Error::empty)?;
        let mapped = unsafe { texture.texture.Map(0, D3D10_MAP_WRITE_DISCARD, 0) }?;
        let row = frame.width as usize * 4;
        let pitch = mapped.RowPitch as usize;
        let destination = mapped.pData.cast::<u8>();
        for index in 0..frame.height as usize {
            unsafe {
                std::ptr::copy_nonoverlapping(
                    frame.pixels.as_ptr().add(index * row),
                    destination.add(index * pitch),
                    row,
                );
            }
        }
        unsafe { texture.texture.Unmap(0) };
        texture.uploaded_seq = frame.seq;
        Ok(())
    }

    fn create_texture(&self, width: u32, height: u32) -> windows::core::Result<OverlayTexture> {
        let texture = unsafe {
            self.device.CreateTexture2D(
                &D3D10_TEXTURE2D_DESC {
                    Width: width,
                    Height: height,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D10_USAGE_DYNAMIC,
                    BindFlags: D3D10_BIND_SHADER_RESOURCE.0 as u32,
                    CPUAccessFlags: D3D10_CPU_ACCESS_WRITE.0 as u32,
                    MiscFlags: 0,
                },
                None,
            )
        }?;
        let mut view = None;
        unsafe {
            self.device
                .CreateShaderResourceView(&texture, None, Some(&mut view))
        }?;
        Ok(OverlayTexture {
            texture,
            view: required(view)?,
            width,
            height,
            uploaded_seq: 0,
        })
    }
}

fn required<T>(value: Option<T>) -> windows::core::Result<T> {
    value.ok_or_else(windows::core::Error::empty)
}
