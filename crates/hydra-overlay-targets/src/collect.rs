use hydra_overlay_protocol::{TargetEntry, TargetKind};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::Direct3D12::{
    D3D12_COMMAND_LIST_TYPE_DIRECT, D3D12_COMMAND_QUEUE_DESC, D3D12_COMMAND_QUEUE_FLAG_NONE,
    D3D12CreateDevice, ID3D12CommandQueue, ID3D12Device,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_DISCARD,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter, IDXGIDevice, IDXGIFactory, IDXGIFactory2,
    IDXGIFactory4, IDXGISwapChain, IDXGISwapChain1, IDXGISwapChain2, IDXGISwapChain3,
};
use windows::core::Interface;

use crate::module::{ModuleIdentity, locate};

#[derive(Debug, thiserror::Error)]
pub enum CollectError {
    #[error("{operation} failed: {source}")]
    Windows {
        operation: &'static str,
        #[source]
        source: windows::core::Error,
    },
}

fn windows(operation: &'static str) -> impl FnOnce(windows::core::Error) -> CollectError {
    move |source| CollectError::Windows { operation, source }
}

#[derive(Debug, Default)]
pub struct Collected {
    pub modules: Vec<ModuleIdentity>,
    pub entries: Vec<TargetEntry>,
    pub errors: Vec<CollectError>,
}

type Addresses = Vec<(TargetKind, usize)>;

pub fn collect() -> Collected {
    let mut addresses = Addresses::new();
    let mut errors = Vec::new();
    for group in [collect_dxgi(), collect_d3d12_queue()] {
        match group {
            Ok(found) => addresses.extend(found),
            Err(error) => errors.push(error),
        }
    }
    let mut collected = describe(&addresses);
    collected.errors = errors;
    collected
}

pub fn describe(addresses: &[(TargetKind, usize)]) -> Collected {
    let mut collected = Collected::default();
    for (kind, address) in addresses {
        let Some(located) = locate(*address) else {
            continue;
        };
        let module = collected
            .modules
            .iter()
            .position(|known| *known == located.identity)
            .unwrap_or_else(|| {
                collected.modules.push(located.identity.clone());
                collected.modules.len() - 1
            }) as u32;
        let entry = TargetEntry {
            kind: *kind,
            module,
            rva: located.rva,
        };
        if !collected.entries.contains(&entry) {
            collected.entries.push(entry);
        }
    }
    collected
}

pub fn collect_dxgi() -> Result<Addresses, CollectError> {
    let mut device: Option<ID3D11Device> = None;
    unsafe {
        D3D11CreateDevice(
            None::<&IDXGIAdapter>,
            D3D_DRIVER_TYPE_WARP,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&[D3D_FEATURE_LEVEL_11_0]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )
    }
    .map_err(windows("D3D11CreateDevice"))?;
    let device =
        device.ok_or_else(|| windows("D3D11CreateDevice")(windows::core::Error::empty()))?;
    let adapter = unsafe {
        device
            .cast::<IDXGIDevice>()
            .and_then(|dxgi| dxgi.GetAdapter())
    }
    .map_err(windows("IDXGIDevice::GetAdapter"))?;
    let factory: IDXGIFactory2 =
        unsafe { adapter.GetParent() }.map_err(windows("IDXGIAdapter::GetParent"))?;
    let swap_chain =
        unsafe { factory.CreateSwapChainForComposition(&device, &description(), None) }
            .map_err(windows("CreateSwapChainForComposition"))?;
    let mut addresses = swap_chain_addresses(&swap_chain)?;
    addresses.extend(factory_addresses(&factory)?);
    Ok(addresses)
}

pub fn collect_d3d12_queue() -> Result<Addresses, CollectError> {
    let factory: IDXGIFactory4 =
        unsafe { CreateDXGIFactory1() }.map_err(windows("CreateDXGIFactory1"))?;
    let adapter: IDXGIAdapter =
        unsafe { factory.EnumWarpAdapter() }.map_err(windows("EnumWarpAdapter"))?;
    let mut device: Option<ID3D12Device> = None;
    unsafe { D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device) }
        .map_err(windows("D3D12CreateDevice"))?;
    let device =
        device.ok_or_else(|| windows("D3D12CreateDevice")(windows::core::Error::empty()))?;
    let queue: ID3D12CommandQueue = unsafe {
        device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
            Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
            Flags: D3D12_COMMAND_QUEUE_FLAG_NONE,
            ..Default::default()
        })
    }
    .map_err(windows("CreateCommandQueue"))?;
    let mut addresses = vec![(
        TargetKind::ExecuteCommandLists,
        queue.vtable().ExecuteCommandLists as usize,
    )];
    let swap_chain = unsafe { factory.CreateSwapChainForComposition(&queue, &description(), None) }
        .map_err(windows("CreateSwapChainForComposition"))?;
    addresses.extend(swap_chain_addresses(&swap_chain)?);
    addresses.extend(factory_addresses(
        &factory.cast().map_err(windows("QueryInterface"))?,
    )?);
    Ok(addresses)
}

fn description() -> DXGI_SWAP_CHAIN_DESC1 {
    DXGI_SWAP_CHAIN_DESC1 {
        Width: 2,
        Height: 2,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        Scaling: DXGI_SCALING_STRETCH,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
        AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
        ..Default::default()
    }
}

fn swap_chain_addresses(swap_chain: &IDXGISwapChain1) -> Result<Addresses, CollectError> {
    let base: IDXGISwapChain = swap_chain.cast().map_err(windows("QueryInterface"))?;
    let second: IDXGISwapChain2 = swap_chain.cast().map_err(windows("QueryInterface"))?;
    let third: IDXGISwapChain3 = swap_chain.cast().map_err(windows("QueryInterface"))?;
    Ok(vec![
        (TargetKind::Present, base.vtable().Present as usize),
        (
            TargetKind::ResizeBuffers,
            base.vtable().ResizeBuffers as usize,
        ),
        (TargetKind::Present1, swap_chain.vtable().Present1 as usize),
        (
            TargetKind::SetSourceSize,
            second.vtable().SetSourceSize as usize,
        ),
        (
            TargetKind::ResizeBuffers1,
            third.vtable().ResizeBuffers1 as usize,
        ),
        (
            TargetKind::SetColorSpace1,
            third.vtable().SetColorSpace1 as usize,
        ),
    ])
}

fn factory_addresses(factory: &IDXGIFactory2) -> Result<Addresses, CollectError> {
    let base: IDXGIFactory = factory.cast().map_err(windows("QueryInterface"))?;
    Ok(vec![
        (
            TargetKind::CreateSwapChain,
            base.vtable().CreateSwapChain as usize,
        ),
        (
            TargetKind::CreateSwapChainForHwnd,
            factory.vtable().CreateSwapChainForHwnd as usize,
        ),
        (
            TargetKind::CreateSwapChainForCoreWindow,
            factory.vtable().CreateSwapChainForCoreWindow as usize,
        ),
        (
            TargetKind::CreateSwapChainForComposition,
            factory.vtable().CreateSwapChainForComposition as usize,
        ),
    ])
}
