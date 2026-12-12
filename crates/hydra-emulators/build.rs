// The `cloud_save_*` codes in this crate, for the analytics (`ERROR_CODES`).
include!("../hydra-analytics/error_codes_build.rs");

fn main() {
    write_error_codes();
}
