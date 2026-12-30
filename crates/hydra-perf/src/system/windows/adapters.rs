//! The graphics cards DXGI lists, to name the one a game loads.

use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
};

/// Each hardware adapter's LUID, as `GPU Engine` counters spell it, and its name.
pub struct Adapters(Vec<(u64, String)>);

impl Adapters {
    pub fn list() -> Self {
        let mut found = Vec::new();
        // SAFETY: plain DXGI calls; each result is checked before use.
        let factory = unsafe { CreateDXGIFactory1::<IDXGIFactory1>() };
        if let Ok(factory) = factory {
            let adapters = (0..).map_while(|index| unsafe { factory.EnumAdapters1(index) }.ok());
            for adapter in adapters {
                // SAFETY: the adapter is live.
                let Ok(description) = (unsafe { adapter.GetDesc1() }) else {
                    continue;
                };
                if description.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                    continue;
                }
                let luid = description.AdapterLuid;
                let text = &description.Description;
                let length = text
                    .iter()
                    .position(|unit| *unit == 0)
                    .unwrap_or(text.len());
                let name = String::from_utf16_lossy(&text[..length]);
                let name = name.trim();
                if !name.is_empty() {
                    found.push((
                        u64::from(luid.HighPart as u32) << 32 | u64::from(luid.LowPart),
                        name.to_string(),
                    ));
                }
            }
        }
        Self(found)
    }

    /// The name of `adapter`; a machine's only card needs no match.
    pub fn name(&self, adapter: Option<u64>) -> Option<String> {
        let found = match self.0.as_slice() {
            [only] => Some(only),
            cards => cards.iter().find(|(luid, _)| Some(*luid) == adapter),
        };
        found.map(|(_, name)| name.clone())
    }
}
