use std::path::PathBuf;

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(input), Some(output)) = (args.next(), args.next()) else {
        eprintln!("usage: image_probe <input> <output.png>");
        std::process::exit(2);
    };
    let bytes = std::fs::read(PathBuf::from(&input)).expect("read input");
    let Some(image) = hydra_media::images::open_bytes(&bytes) else {
        eprintln!("{input}: not decoded");
        std::process::exit(1);
    };
    let rgba = image.into_rgba8();
    let opaque = rgba.pixels().filter(|p| p.0[3] > 0).count();
    println!(
        "{input}: {}x{} visible pixels {opaque}/{}",
        rgba.width(),
        rgba.height(),
        rgba.width() * rgba.height()
    );
    rgba.save(&output).expect("write output");
}
