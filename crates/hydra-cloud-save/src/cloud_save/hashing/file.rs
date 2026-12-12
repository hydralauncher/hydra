use std::fs::File;
use std::io::Read;

use sha2::{Digest, Sha256};

pub fn hash_file(file_path: &str) -> Result<String, String> {
    let mut file = File::open(file_path).map_err(|error| error.to_string())?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }

    Ok(format!("{:x}", hasher.finalize()))
}
