use std::path::PathBuf;

const DEFAULT_SAMPLE_EVERY: usize = 10;
const PASSES: usize = 2;

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(input), Some(output)) = (args.next(), args.next()) else {
        eprintln!("usage: webm_probe <input.webm> <output dir> [every Nth frame]");
        std::process::exit(2);
    };
    let every: usize = args
        .next()
        .and_then(|v| v.parse().ok())
        .unwrap_or(DEFAULT_SAMPLE_EVERY);
    let bytes = std::fs::read(PathBuf::from(&input)).expect("read input");
    let Some(webm) = hydra_media::webm::Webm::parse(&bytes) else {
        eprintln!("{input}: not a VP8/VP9 WebM");
        std::process::exit(1);
    };
    let (w, h) = webm.size();
    println!(
        "{input}: {w}x{h}, {} units, alpha {}, loop {:?}",
        webm.len(),
        webm.has_alpha(),
        webm.duration()
    );
    std::fs::create_dir_all(&output).expect("output dir");
    for pass in 0..PASSES {
        let started = std::time::Instant::now();
        let frames = webm.frames().expect("decoders");
        let mut total = std::time::Duration::ZERO;
        let mut count = 0usize;
        for (i, frame) in frames.enumerate() {
            let frame = frame.expect("frame");
            let delay: std::time::Duration = frame.delay().into();
            total += delay;
            count += 1;
            let image = frame.into_buffer();
            if pass == 0 && i % every == 0 {
                let (clear, solid) = image.pixels().fold((0, 0), |(c, s), p| {
                    (c + usize::from(p.0[3] == 0), s + usize::from(p.0[3] == 255))
                });
                println!("frame {i}: delay {delay:?}, transparent {clear}, opaque {solid}");
                image
                    .save(PathBuf::from(&output).join(format!("f{i:03}.png")))
                    .expect("write png");
            }
        }
        println!(
            "pass {pass}: {count} frames, {total:?} of delays, decoded in {:?}",
            started.elapsed()
        );
    }
}
