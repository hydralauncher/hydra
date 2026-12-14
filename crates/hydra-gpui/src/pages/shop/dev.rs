#[derive(Default, Clone)]
pub struct Hooks {
    pub skeleton: bool,
    pub slow: u64,
}

impl Hooks {
    pub fn read() -> Hooks {
        let Ok(spec) = std::env::var("HYDRA_DEV_SHOP") else {
            return Hooks::default();
        };
        let mut hooks = Hooks::default();
        for pair in spec.split(',') {
            let Some((key, value)) = pair.split_once('=') else {
                continue;
            };
            match key.trim() {
                "skeleton" => hooks.skeleton = value == "1",
                "slow" => hooks.slow = value.parse().unwrap_or(0),
                _ => {}
            }
        }
        hooks
    }
}
