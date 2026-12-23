use std::ffi::c_void;

use windows::Win32::Foundation::{HMODULE, RECT};
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_SHADER_RESOURCE, D3D11_BLEND_DESC,
    D3D11_BLEND_INV_SRC_ALPHA, D3D11_BLEND_ONE, D3D11_BLEND_OP_ADD, D3D11_BLEND_SRC_ALPHA,
    D3D11_BUFFER_DESC, D3D11_COLOR_WRITE_ENABLE_ALL, D3D11_COMMONSHADER_INPUT_RESOURCE_SLOT_COUNT,
    D3D11_COMPARISON_NEVER, D3D11_CPU_ACCESS_WRITE, D3D11_CULL_NONE, D3D11_DEPTH_STENCIL_DESC,
    D3D11_FILL_SOLID, D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_MAP_WRITE_DISCARD,
    D3D11_MAPPED_SUBRESOURCE, D3D11_RASTERIZER_DESC, D3D11_RENDER_TARGET_BLEND_DESC,
    D3D11_RENDER_TARGET_VIEW_DESC, D3D11_RENDER_TARGET_VIEW_DESC_0, D3D11_RTV_DIMENSION_TEXTURE2D,
    D3D11_RTV_DIMENSION_TEXTURE2DMS, D3D11_SAMPLER_DESC, D3D11_SUBRESOURCE_DATA,
    D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DYNAMIC, D3D11_USAGE_IMMUTABLE,
    D3D11_VIEWPORT, ID3D11BlendState, ID3D11Buffer, ID3D11ClassInstance, ID3D11DepthStencilState,
    ID3D11DepthStencilView, ID3D11Device, ID3D11DeviceContext, ID3D11DomainShader,
    ID3D11GeometryShader, ID3D11HullShader, ID3D11InputLayout, ID3D11PixelShader,
    ID3D11RasterizerState, ID3D11RenderTargetView, ID3D11SamplerState, ID3D11ShaderResourceView,
    ID3D11Texture2D, ID3D11VertexShader,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::IDXGISwapChain;

use crate::format::view_format;
use hydra_overlay_client::frame::StagedFrame;

const VERTEX_SHADER: &[u8] = include_bytes!("../shaders/overlay_vs.dxbc");
const PIXEL_SHADER: &[u8] = include_bytes!("../shaders/overlay_ps.dxbc");
const VIEWPORT_LIMIT: usize = 16;
const TARGET_LIMIT: usize = 8;
const RESOURCE_LIMIT: usize = D3D11_COMMONSHADER_INPUT_RESOURCE_SLOT_COUNT as usize;

pub(crate) struct OverlayTexture {
    texture: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    width: u32,
    height: u32,
    uploaded_seq: u32,
}

pub(crate) struct Dx11Renderer {
    device: ID3D11Device,
    vertex_shader: ID3D11VertexShader,
    pixel_shader: ID3D11PixelShader,
    sampler: ID3D11SamplerState,
    blend: ID3D11BlendState,
    rasterizer: ID3D11RasterizerState,
    depth: ID3D11DepthStencilState,
    constants: ID3D11Buffer,
    view_format: DXGI_FORMAT,
    texture: Option<OverlayTexture>,
}

const CLASS_INSTANCE_LIMIT: usize = 256;

struct Shader<T> {
    shader: Option<T>,
    instances: [Option<ID3D11ClassInstance>; CLASS_INSTANCE_LIMIT],
    count: u32,
}

impl<T> Default for Shader<T> {
    fn default() -> Self {
        Self {
            shader: None,
            instances: std::array::from_fn(|_| None),
            count: CLASS_INSTANCE_LIMIT as u32,
        }
    }
}

impl<T> Shader<T> {
    fn instances(&self) -> &[Option<ID3D11ClassInstance>] {
        &self.instances[..(self.count as usize).min(CLASS_INSTANCE_LIMIT)]
    }
}

struct SavedState {
    viewports: [D3D11_VIEWPORT; VIEWPORT_LIMIT],
    viewport_count: u32,
    scissors: [RECT; VIEWPORT_LIMIT],
    scissor_count: u32,
    rasterizer: Option<ID3D11RasterizerState>,
    blend: Option<ID3D11BlendState>,
    blend_factor: [f32; 4],
    sample_mask: u32,
    depth: Option<ID3D11DepthStencilState>,
    stencil_ref: u32,
    vertex_resources: [Option<ID3D11ShaderResourceView>; RESOURCE_LIMIT],
    hull_resources: [Option<ID3D11ShaderResourceView>; RESOURCE_LIMIT],
    domain_resources: [Option<ID3D11ShaderResourceView>; RESOURCE_LIMIT],
    geometry_resources: [Option<ID3D11ShaderResourceView>; RESOURCE_LIMIT],
    pixel_resources: [Option<ID3D11ShaderResourceView>; RESOURCE_LIMIT],
    compute_resources: [Option<ID3D11ShaderResourceView>; RESOURCE_LIMIT],
    sampler: [Option<ID3D11SamplerState>; 1],
    constants: [Option<ID3D11Buffer>; 1],
    pixel_shader: Shader<ID3D11PixelShader>,
    vertex_shader: Shader<ID3D11VertexShader>,
    geometry_shader: Shader<ID3D11GeometryShader>,
    hull_shader: Shader<ID3D11HullShader>,
    domain_shader: Shader<ID3D11DomainShader>,
    topology: windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY,
    input_layout: Option<ID3D11InputLayout>,
    targets: [Option<ID3D11RenderTargetView>; TARGET_LIMIT],
    depth_view: Option<ID3D11DepthStencilView>,
}

impl SavedState {
    unsafe fn capture(context: &ID3D11DeviceContext) -> Self {
        let mut saved = Self {
            viewports: [D3D11_VIEWPORT::default(); VIEWPORT_LIMIT],
            viewport_count: VIEWPORT_LIMIT as u32,
            scissors: [RECT::default(); VIEWPORT_LIMIT],
            scissor_count: VIEWPORT_LIMIT as u32,
            rasterizer: None,
            blend: None,
            blend_factor: [0.0; 4],
            sample_mask: 0,
            depth: None,
            stencil_ref: 0,
            vertex_resources: [const { None }; RESOURCE_LIMIT],
            hull_resources: [const { None }; RESOURCE_LIMIT],
            domain_resources: [const { None }; RESOURCE_LIMIT],
            geometry_resources: [const { None }; RESOURCE_LIMIT],
            pixel_resources: [const { None }; RESOURCE_LIMIT],
            compute_resources: [const { None }; RESOURCE_LIMIT],
            sampler: [None],
            constants: [None],
            pixel_shader: Shader::default(),
            vertex_shader: Shader::default(),
            geometry_shader: Shader::default(),
            hull_shader: Shader::default(),
            domain_shader: Shader::default(),
            topology: D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
            input_layout: None,
            targets: Default::default(),
            depth_view: None,
        };
        unsafe {
            context.RSGetViewports(
                &mut saved.viewport_count,
                Some(saved.viewports.as_mut_ptr()),
            );
            context.RSGetScissorRects(&mut saved.scissor_count, Some(saved.scissors.as_mut_ptr()));
            saved.rasterizer = context.RSGetState().ok();
            context.OMGetBlendState(
                Some(&mut saved.blend),
                Some(&mut saved.blend_factor),
                Some(&mut saved.sample_mask),
            );
            context.OMGetDepthStencilState(Some(&mut saved.depth), Some(&mut saved.stencil_ref));
            context.VSGetShaderResources(0, Some(&mut saved.vertex_resources));
            context.HSGetShaderResources(0, Some(&mut saved.hull_resources));
            context.DSGetShaderResources(0, Some(&mut saved.domain_resources));
            context.GSGetShaderResources(0, Some(&mut saved.geometry_resources));
            context.PSGetShaderResources(0, Some(&mut saved.pixel_resources));
            context.CSGetShaderResources(0, Some(&mut saved.compute_resources));
            context.PSGetSamplers(0, Some(&mut saved.sampler));
            context.PSGetConstantBuffers(0, Some(&mut saved.constants));
            let binding = &mut saved.pixel_shader;
            context.PSGetShader(
                &mut binding.shader,
                Some(binding.instances.as_mut_ptr()),
                Some(&mut binding.count),
            );
            let binding = &mut saved.vertex_shader;
            context.VSGetShader(
                &mut binding.shader,
                Some(binding.instances.as_mut_ptr()),
                Some(&mut binding.count),
            );
            let binding = &mut saved.geometry_shader;
            context.GSGetShader(
                &mut binding.shader,
                Some(binding.instances.as_mut_ptr()),
                Some(&mut binding.count),
            );
            let binding = &mut saved.hull_shader;
            context.HSGetShader(
                &mut binding.shader,
                Some(binding.instances.as_mut_ptr()),
                Some(&mut binding.count),
            );
            let binding = &mut saved.domain_shader;
            context.DSGetShader(
                &mut binding.shader,
                Some(binding.instances.as_mut_ptr()),
                Some(&mut binding.count),
            );
            saved.topology = context.IAGetPrimitiveTopology();
            saved.input_layout = context.IAGetInputLayout().ok();
            context.OMGetRenderTargets(Some(&mut saved.targets), Some(&mut saved.depth_view));
        }
        saved
    }

    unsafe fn restore(self, context: &ID3D11DeviceContext) {
        unsafe {
            context.RSSetViewports(Some(&self.viewports[..self.viewport_count as usize]));
            context.RSSetScissorRects(Some(&self.scissors[..self.scissor_count as usize]));
            context.RSSetState(self.rasterizer.as_ref());
            context.OMSetBlendState(
                self.blend.as_ref(),
                Some(&self.blend_factor),
                self.sample_mask,
            );
            context.OMSetDepthStencilState(self.depth.as_ref(), self.stencil_ref);
            context.OMSetRenderTargets(Some(&self.targets), self.depth_view.as_ref());
            context.VSSetShaderResources(0, Some(&self.vertex_resources));
            context.HSSetShaderResources(0, Some(&self.hull_resources));
            context.DSSetShaderResources(0, Some(&self.domain_resources));
            context.GSSetShaderResources(0, Some(&self.geometry_resources));
            context.PSSetShaderResources(0, Some(&self.pixel_resources));
            context.CSSetShaderResources(0, Some(&self.compute_resources));
            context.PSSetSamplers(0, Some(&self.sampler));
            context.PSSetConstantBuffers(0, Some(&self.constants));
            context.PSSetShader(
                self.pixel_shader.shader.as_ref(),
                Some(self.pixel_shader.instances()),
            );
            context.VSSetShader(
                self.vertex_shader.shader.as_ref(),
                Some(self.vertex_shader.instances()),
            );
            context.GSSetShader(
                self.geometry_shader.shader.as_ref(),
                Some(self.geometry_shader.instances()),
            );
            context.HSSetShader(
                self.hull_shader.shader.as_ref(),
                Some(self.hull_shader.instances()),
            );
            context.DSSetShader(
                self.domain_shader.shader.as_ref(),
                Some(self.domain_shader.instances()),
            );
            context.IASetPrimitiveTopology(self.topology);
            context.IASetInputLayout(self.input_layout.as_ref());
        }
    }
}

impl Dx11Renderer {
    pub(crate) fn new(
        device: ID3D11Device,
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
        let initial = D3D11_SUBRESOURCE_DATA {
            pSysMem: flag.as_ptr().cast::<c_void>(),
            ..Default::default()
        };
        unsafe {
            device.CreateVertexShader(VERTEX_SHADER, None, Some(&mut vertex_shader))?;
            device.CreatePixelShader(PIXEL_SHADER, None, Some(&mut pixel_shader))?;
            device.CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    ComparisonFunc: D3D11_COMPARISON_NEVER,
                    MaxLOD: f32::MAX,
                    ..Default::default()
                },
                Some(&mut sampler),
            )?;
            let mut targets = [D3D11_RENDER_TARGET_BLEND_DESC::default(); 8];
            targets[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_SRC_ALPHA,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            device.CreateBlendState(
                &D3D11_BLEND_DESC {
                    RenderTarget: targets,
                    ..Default::default()
                },
                Some(&mut blend),
            )?;
            device.CreateRasterizerState(
                &D3D11_RASTERIZER_DESC {
                    FillMode: D3D11_FILL_SOLID,
                    CullMode: D3D11_CULL_NONE,
                    DepthClipEnable: true.into(),
                    ..Default::default()
                },
                Some(&mut rasterizer),
            )?;
            device
                .CreateDepthStencilState(&D3D11_DEPTH_STENCIL_DESC::default(), Some(&mut depth))?;
            device.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: size_of_val(&flag) as u32,
                    Usage: D3D11_USAGE_IMMUTABLE,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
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
        let context = unsafe { self.device.GetImmediateContext() }?;
        self.upload(&context, frame)?;
        let buffer: ID3D11Texture2D = unsafe { swap_chain.GetBuffer(0) }?;
        let mut buffer_desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { buffer.GetDesc(&mut buffer_desc) };
        let multisampled = buffer_desc.SampleDesc.Count > 1;
        let target_desc = D3D11_RENDER_TARGET_VIEW_DESC {
            Format: self.view_format,
            ViewDimension: if multisampled {
                D3D11_RTV_DIMENSION_TEXTURE2DMS
            } else {
                D3D11_RTV_DIMENSION_TEXTURE2D
            },
            Anonymous: D3D11_RENDER_TARGET_VIEW_DESC_0::default(),
        };
        let mut target = None;
        unsafe {
            self.device
                .CreateRenderTargetView(&buffer, Some(&target_desc), Some(&mut target))
        }?;
        let target = required(target)?;
        let width = region.0.clamp(1, buffer_desc.Width);
        let height = region.1.clamp(1, buffer_desc.Height);
        let placement = frame
            .placement
            .target(frame.width, frame.height, width, height);
        let texture = self
            .texture
            .as_ref()
            .ok_or_else(windows::core::Error::empty)?;
        let saved = unsafe { SavedState::capture(&context) };
        unsafe {
            context.OMSetRenderTargets(Some(&[Some(target)]), None::<&ID3D11DepthStencilView>);
            context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: placement.x,
                TopLeftY: placement.y,
                Width: placement.width,
                Height: placement.height,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]));
            context.RSSetState(&self.rasterizer);
            context.OMSetBlendState(&self.blend, Some(&[0.0; 4]), u32::MAX);
            context.OMSetDepthStencilState(&self.depth, 0);
            context.IASetInputLayout(None::<&ID3D11InputLayout>);
            context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.VSSetShader(&self.vertex_shader, None);
            context.GSSetShader(None::<&ID3D11GeometryShader>, None);
            context.HSSetShader(None::<&ID3D11HullShader>, None);
            context.DSSetShader(None::<&ID3D11DomainShader>, None);
            context.PSSetShader(&self.pixel_shader, None);
            context.PSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
            context.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            context.PSSetShaderResources(0, Some(&[Some(texture.view.clone())]));
            context.Draw(3, 0);
            saved.restore(&context);
        }
        Ok((buffer_desc.Width, buffer_desc.Height))
    }

    fn upload(
        &mut self,
        context: &ID3D11DeviceContext,
        frame: &StagedFrame,
    ) -> windows::core::Result<()> {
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
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe {
            context.Map(
                &texture.texture,
                0,
                D3D11_MAP_WRITE_DISCARD,
                0,
                Some(&mut mapped),
            )
        }?;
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
        unsafe { context.Unmap(&texture.texture, 0) };
        texture.uploaded_seq = frame.seq;
        Ok(())
    }

    fn create_texture(&self, width: u32, height: u32) -> windows::core::Result<OverlayTexture> {
        let mut texture = None;
        unsafe {
            self.device.CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Width: width,
                    Height: height,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_DYNAMIC,
                    BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                    CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                    MiscFlags: 0,
                },
                None,
                Some(&mut texture),
            )
        }?;
        let texture = required(texture)?;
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

#[allow(dead_code)]
const _: Option<HMODULE> = None;
