use gpui::App;

#[cfg(windows)]
pub fn start(cx: &mut App) {
    sheet::start(cx);
}

#[cfg(not(windows))]
pub fn start(_cx: &mut App) {}

#[cfg(windows)]
mod sheet {
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;
    use std::sync::Arc;
    use std::time::Duration;

    use anyhow::{Context as _, Result};
    use gpui::{
        AnyElement, App, AppContext, Context, DevicePixels, IntoElement, OffscreenWindowOptions,
        ParentElement, Render, RenderImage, Size, Styled, Window, div, px,
    };
    use gpui_windows::DirectXOffscreenRenderer;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_TEXTURE2D_DESC,
        D3D11_USAGE_STAGING, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
    };
    use windows::core::Interface;

    use super::super::draw::{col, paint};
    use super::super::spec::Spec;
    use super::super::{Area, BOX_HEIGHT, BOX_WIDTH, Scene, frame, render, render_stage, stage};
    use crate::images::render_image;
    use crate::notices::model::{Kind, Lines, Notice, Picture, Pictures, Rival, Tier};

    const SILKSONG: &str = "Hollow Knight: Silksong";
    const WORLD: &str = "Super Mario World";

    struct Sample {
        name: &'static str,
        notice: Notice,
        pictures: Pictures,
    }

    struct Shot {
        file: String,
        sample: Rc<Sample>,
        t: f32,
        screen: Option<Arc<RenderImage>>,
    }

    struct Canvas(Rc<RefCell<Option<Rc<Shot>>>>);

    impl Render for Canvas {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let root = div().relative().size_full().overflow_hidden();
            let Some(shot) = self.0.borrow().clone() else {
                return root;
            };
            compose(root, &shot, window, cx)
        }
    }

    fn compose(root: gpui::Div, shot: &Shot, window: &mut Window, cx: &mut App) -> gpui::Div {
        let sample = &shot.sample;
        let area = match shot.screen {
            Some(_) => Area {
                x: 8.0,
                y: 32.0,
                width: 1_280.0,
                height: 720.0,
            },
            None => Area {
                x: 0.0,
                y: 0.0,
                width: BOX_WIDTH,
                height: BOX_HEIGHT,
            },
        };
        let scene = Scene {
            notice: &sample.notice,
            pictures: &sample.pictures,
            t: shot.t,
            anchor: 0.0,
            area,
        };
        let card: AnyElement = render(&scene, window, cx);
        match &shot.screen {
            Some(screen) => {
                let screen = screen.clone();
                let mut root = root.child(paint(move |b| {
                    b.cover((0.0, 0.0, 1_280.0, 720.0), 0.0, 1.0, &screen)
                }));
                if let Some(stage) = render_stage(&scene, window, cx) {
                    root = root.child(div().absolute().top_0().left_0().child(stage));
                }
                root.child(div().absolute().left(px(-8.0)).top(px(-32.0)).child(card))
            }
            None => {
                let spec = Spec::of(&sample.notice);
                let f = Rc::new(frame::compute(&spec, shot.t, 0.0, area));
                root.bg(col(0x1c1d21, 1.0))
                    .child(stage::flight(&spec, &sample.pictures, &f, (0.0, 0.0)))
                    .child(div().absolute().top_0().left_0().child(card))
            }
        }
    }

    fn blob(folder: &Path, name: &str) -> Option<image::RgbaImage> {
        let bytes = std::fs::read(folder.join(name))
            .inspect_err(|error| log::warn!("notice sheet: {name}: {error}"))
            .ok()?;
        Some(image::load_from_memory(&bytes).ok()?.into_rgba8())
    }

    fn picture(folder: &Path, name: &str) -> Option<Arc<RenderImage>> {
        blob(folder, name).map(render_image)
    }

    fn icons(
        folder: &Path,
        name: &str,
        cell: u32,
        count: usize,
        skip: bool,
    ) -> Vec<Arc<RenderImage>> {
        let Some(sheet) = blob(folder, name) else {
            return Vec::new();
        };
        (0..count)
            .map(|i| {
                let index = if skip && i >= 3 { i + 1 } else { i } as u32;
                let tile = image::imageops::crop_imm(
                    &sheet,
                    (index % 28) * cell,
                    (index / 28) * cell,
                    cell,
                    cell,
                );
                render_image(tile.to_image())
            })
            .collect()
    }

    #[allow(clippy::too_many_lines)]
    fn samples(folder: &Path) -> Vec<Sample> {
        let load = |name: &str| picture(folder, name);
        let dance = "09b7a7ec0a2289d0fe1b839b8939da2e";
        let hunter = "a970b99ba03a25f8bb131e417243a758";
        let heart = "5eb7a86028863d4df92e4ec0cb0175ff";
        let angel = "9b64a2ce7fbb8612eac86237c25123e3";
        let judge = "f6cf1109d27e5ec666d53263bc8f7393";
        let fate = "f5b37f35d587dc1fd8fbaf79d662eef0";
        let charon = "f70f09bede3ae44dca94c9c9cbd6b996";
        let hades = "f7bfe50730e94681c290c385cf40b033";
        let elden = "4da564e4b6368a9a1124d1885a6d5d10";
        let cyber = "70ce622cf2a8d5978fd2026ddc90e826";
        let zag = "576d216340ca32d6040d18cc22141e72";
        let hornet = "4254b92ddaae1766c50d7a6afe9b8fec";
        let shot = "b12e5644bed532fdc615cedc76a920c3";
        let support = "375260f85b7a86a827f4a5c33a3f6687";
        let dragon = "6d9a8906a47f08518756ab5982009e29";
        let yoshi = "8e0934c19217fa53911c1f5fabaa3b4d";
        let mini = "6d6d8b68f4f829623d43692885506185";
        let file = |name: &str| Picture::File(folder.join(name));

        let mut out = Vec::new();
        let mut add = |name: &'static str, notice: Notice, pictures: Pictures| {
            out.push(Sample {
                name,
                notice,
                pictures,
            });
        };
        let achievement = |eyebrow: &str,
                           progress: String,
                           title: &str,
                           body: &str,
                           points: i64,
                           rarity: &str,
                           tier: Tier| {
            let mut n = Notice::new(Kind::Achievement, title.to_owned(), body.to_owned());
            n.headline = Some(Lines {
                title: eyebrow.to_owned().into(),
                body: progress.into(),
            });
            n.points = Some(points);
            n.rarity = Some(rarity.to_owned().into());
            n.tier = tier;
            n
        };
        let with = |mut n: Notice, name: &str| {
            n.picture = Some(file(name));
            let pictures = Pictures {
                picture: load(name),
                ..Default::default()
            };
            (n, pictures)
        };
        let silk = |count: u32| format!("{count} of 56 in {SILKSONG}");
        let world = |count: u32| format!("{count} of 89 in {WORLD}");

        let (n, p) = with(
            achievement(
                "Achievement unlocked",
                silk(23),
                "Last Dance",
                "Defeat the Cogwork Dancers",
                462,
                "57%",
                Tier::Common,
            ),
            dance,
        );
        add("common", n, p);
        let (mut n, p) = with(
            achievement(
                "Rare hidden achievement",
                silk(41),
                "Daughter of the Depths",
                "Defeat Plasmidia",
                2204,
                "6.1%",
                Tier::Rare,
            ),
            angel,
        );
        n.hidden = true;
        add("hidden", n, p);
        let (n, p) = with(
            achievement(
                "Rare achievement",
                silk(47),
                "True Hunter",
                "Receive the Hunter’s Memento",
                2039,
                "9.7%",
                Tier::Rare,
            ),
            hunter,
        );
        add("rare", n, p);
        let (n, p) = with(
            achievement(
                "Ultra rare achievement",
                silk(54),
                "Steel Heart",
                "Achieve 100% game completion and finish the game in Steel Soul mode",
                2343,
                "3.2%",
                Tier::Ultra,
            ),
            heart,
        );
        add("ultra", n, p);

        let platinum = |title: &str, body: &str, game: &str, count: i64, rarity: &str| {
            let mut n = Notice::new(Kind::Achievement, title.to_owned(), body.to_owned());
            n.tier = Tier::Platinum;
            n.game = Some(game.to_owned().into());
            n.rarity = Some(rarity.to_owned().into());
            n.roll = vec![count - 1, count];
            n.total = Some(count);
            n
        };
        let (mut n, mut p) = with(
            platinum(
                "Steel Heart",
                "Achieve 100% game completion and finish the game in Steel Soul mode",
                SILKSONG,
                56,
                "3.2%",
            ),
            heart,
        );
        p.art = load("a97ed4b8540559266ce06a08f1540418");
        p.others = icons(folder, "70e7e80e342b91a4149fa56f37b77875", 72, 55, true);
        n.others = vec![file(heart); 55];
        add("platinum", n, p);

        let several = |kind: Kind, title: &str, body: String, names: [&str; 3]| {
            let mut n = Notice::new(kind, title.to_owned(), body);
            n.fan = names.iter().map(|name| file(name)).collect();
            let p = Pictures {
                fan: names.iter().filter_map(|name| load(name)).collect(),
                ..Default::default()
            };
            (n, p)
        };
        let (n, p) = several(
            Kind::Several,
            "5 new achievements",
            silk(21),
            [judge, dance, angel],
        );
        add("several", n, p);
        let (n, p) = several(
            Kind::Across,
            "12 new achievements",
            "Across 3 games".into(),
            [charon, judge, fate],
        );
        add("across", n, p);

        for (name, tier, pic, eyebrow, count, title, body, points, rarity) in [
            (
                "classic",
                Tier::Common,
                dragon,
                "Achievement unlocked",
                11,
                "Unleash The Dragon",
                "Collect 5 Dragon Coins in a level",
                2,
                "84.1%",
            ),
            (
                "classicRare",
                Tier::Rare,
                yoshi,
                "Rare achievement",
                54,
                "Color by Yoshi - Blue",
                "Riding BLUE YOSHI press the BLUE SWITCH",
                10,
                "8.4%",
            ),
            (
                "classicUltra",
                Tier::Ultra,
                mini,
                "Ultra rare achievement",
                87,
                "Mini-Mario vs the World SPECIAL",
                "From Gnarly reach and beat Funky in one Session without using Power-Ups except the P-Balloon",
                50,
                "1.9%",
            ),
        ] {
            let (mut n, p) = with(
                achievement(eyebrow, world(count), title, body, points, rarity, tier),
                pic,
            );
            n.classic = true;
            add(name, n, p);
        }
        let (mut n, mut p) = with(
            platinum(
                "Mini-Mario vs the World SPECIAL",
                "From Gnarly reach and beat Funky in one Session without using Power-Ups except the P-Balloon",
                WORLD,
                89,
                "1.9%",
            ),
            mini,
        );
        n.classic = true;
        p.art = load("f956e025327e80cc42c2c78712363197");
        p.others = icons(folder, "35d2f9579841436faca35163d104388b", 64, 88, false);
        n.others = vec![file(mini); 88];
        add("classicPlatinum", n, p);

        for (name, kind, pic, title, body) in [
            (
                "download",
                Kind::Download,
                Some(elden),
                "Download complete",
                "ELDEN RING is ready to install",
            ),
            (
                "halted",
                Kind::Halted,
                Some(cyber),
                "Download halted",
                "Cyberpunk 2077 was halted because you ran out of storage space",
            ),
            (
                "extracted",
                Kind::Extracted,
                Some(hades),
                "Extraction complete",
                "Hades extracted successfully",
            ),
            (
                "update",
                Kind::Update,
                None,
                "Version 5.0.5 available",
                "Restart Hydra to install the update",
            ),
            (
                "request",
                Kind::Request,
                Some(zag),
                "New friend request",
                "zagreus sent you a friend request",
            ),
            (
                "playing",
                Kind::Playing,
                Some(hornet),
                "silkstep started playing",
                "Hades",
            ),
            (
                "chat",
                Kind::Chat,
                Some(zag),
                "zagreus sent you a message",
                "one more run and I’m off, join?",
            ),
            (
                "missed",
                Kind::Missed,
                None,
                "7 new messages",
                "From 3 friends",
            ),
            (
                "support",
                Kind::Support,
                Some(support),
                "Hydra Support replied",
                "Your save is back. Can you check?",
            ),
            (
                "captured",
                Kind::Captured,
                Some(shot),
                "Screenshot captured",
                SILKSONG,
            ),
            (
                "local",
                Kind::SavedLocally,
                Some(shot),
                "Screenshot saved locally",
                SILKSONG,
            ),
            (
                "capfail",
                Kind::CaptureFailed,
                None,
                "Screenshot failed",
                "Your disk is full. Free up space and try again",
            ),
            (
                "uploading",
                Kind::Uploading,
                None,
                "Uploading screenshots",
                "2 of 3 uploaded",
            ),
            (
                "uploaded",
                Kind::Uploaded,
                None,
                "Screenshots uploaded",
                "3 screenshots were uploaded and are under review",
            ),
            (
                "upfail",
                Kind::UploadFailed,
                None,
                "Screenshot upload failed",
                "1 screenshot could not be uploaded. Retry it in My Screenshots",
            ),
        ] {
            let mut n = Notice::new(kind, title, body);
            if kind == Kind::Uploading {
                n.percent = Some(66);
            }
            let mut p = Pictures::default();
            if let Some(pic) = pic {
                n.picture = Some(file(pic));
                p.picture = load(pic);
            }
            if kind == Kind::Playing {
                n.thumb = Some(file(hades));
                p.thumb = load(hades);
            }
            add(name, n, p);
        }

        for (name, kind, roll, title, body) in [
            (
                "climb",
                Kind::Climb,
                vec![15, 14, 13, 12],
                "You climbed the leaderboard",
                "You are now #12 in Playtime this week.",
            ),
            (
                "lead",
                Kind::Lead,
                vec![3, 2, 1],
                "You took the lead",
                "You are now #1 in Playtime this week.",
            ),
            (
                "friends",
                Kind::LeadFriends,
                vec![2, 1],
                "You took the lead among friends",
                "You are now #1 in Playtime this week.",
            ),
            (
                "top3",
                Kind::Top3,
                vec![6, 5, 4, 3],
                "You made the top 3",
                "You are now #3 in Achievements this week.",
            ),
            (
                "top100",
                Kind::Top100,
                vec![101, 100, 99, 98],
                "You made the top 100",
                "You are now #98 in Achievements this week.",
            ),
            (
                "photo",
                Kind::MissingPhoto,
                vec![8],
                "Only a profile photo away",
                "Add one to show up on the leaderboard",
            ),
        ] {
            let mut n = Notice::new(kind, title, body);
            n.roll = roll;
            let mut p = Pictures::default();
            if kind != Kind::MissingPhoto {
                n.picture = Some(file(hornet));
                p.picture = load(hornet);
                for (rival, pic) in [("zagreus", zag), ("last.judge", judge), ("obol", charon)] {
                    n.rivals.push(Rival {
                        name: rival.into(),
                        picture: Some(file(pic)),
                    });
                    p.rivals.push(load(pic));
                }
            }
            add(name, n, p);
        }
        out
    }

    const MOTION: [(&str, &[(&str, f32)]); 7] = [
        (
            "common",
            &[
                ("common", 200.0),
                ("common", 590.0),
                ("common", 740.0),
                ("common", 1_500.0),
                ("common", 3_600.0),
                ("common", 5_790.0),
                ("common", 6_050.0),
            ],
        ),
        (
            "download",
            &[
                ("download", 640.0),
                ("halted", 2_600.0),
                ("extracted", 600.0),
                ("captured", 690.0),
                ("request", 760.0),
                ("chat", 1_120.0),
                ("climb", 1_640.0),
            ],
        ),
        (
            "climb",
            &[
                ("climb", 860.0),
                ("climb", 1_200.0),
                ("climb", 1_440.0),
                ("climb", 1_720.0),
                ("climb", 2_020.0),
                ("climb", 2_300.0),
                ("climb", 3_600.0),
            ],
        ),
        (
            "rare",
            &[
                ("rare", 240.0),
                ("rare", 760.0),
                ("rare", 1_050.0),
                ("rare", 1_900.0),
                ("rare", 4_500.0),
                ("rare", 6_200.0),
                ("rare", 6_500.0),
            ],
        ),
        (
            "ultra",
            &[
                ("ultra", 840.0),
                ("ultra", 1_120.0),
                ("ultra", 1_330.0),
                ("ultra", 2_400.0),
                ("ultra", 5_500.0),
                ("ultra", 7_230.0),
                ("ultra", 7_490.0),
            ],
        ),
        (
            "platinum",
            &[
                ("platinum", 2_000.0),
                ("platinum", 3_440.0),
                ("platinum", 4_500.0),
                ("platinum", 5_240.0),
                ("platinum", 5_540.0),
                ("platinum", 7_500.0),
                ("platinum", 10_340.0),
            ],
        ),
        (
            "classic",
            &[
                ("classicRare", 90.0),
                ("classicRare", 590.0),
                ("classicRare", 790.0),
                ("classicRare", 960.0),
                ("classicRare", 1_300.0),
                ("classicRare", 3_240.0),
                ("classicRare", 6_420.0),
            ],
        ),
    ];

    const CLASSIC_PLATINUM: [f32; 7] = [
        2_000.0, 3_440.0, 4_500.0, 5_260.0, 5_700.0, 7_500.0, 10_540.0,
    ];

    fn shots(folder: &Path, blobs: &Path) -> Vec<Shot> {
        let samples: Vec<Rc<Sample>> = samples(blobs).into_iter().map(Rc::new).collect();
        let find = |name: &str| samples.iter().find(|s| s.name == name).cloned();
        let mut out = Vec::new();
        let card = |sample: Rc<Sample>, file: String, t: f32| Shot {
            file,
            sample,
            t,
            screen: None,
        };
        let frames = MOTION
            .iter()
            .flat_map(|row| row.1.iter().copied())
            .chain(CLASSIC_PLATINUM.iter().map(|&t| ("classicPlatinum", t)));
        for (name, t) in frames {
            if let Some(sample) = find(name) {
                out.push(card(sample, format!("{name}-{t:05.0}"), t));
            }
        }
        for sample in &samples {
            let hold = Spec::of(&sample.notice).hold();
            out.push(card(
                sample.clone(),
                format!("hold-{}", sample.name),
                hold - 300.0,
            ));
            let mut notice = sample.notice.clone();
            notice.rarity = None;
            notice.rivals.truncate(1);
            out.push(card(
                Rc::new(Sample {
                    name: sample.name,
                    notice,
                    pictures: Pictures::default(),
                }),
                format!("bare-{}", sample.name),
                hold - 300.0,
            ));
        }
        for (name, screen) in [
            ("platinum", "ee2465c3894712c8850528cab113f115"),
            ("classicPlatinum", "27fbf5e7d1529c412384980238f28625"),
        ] {
            let (Some(sample), Some(screen)) = (find(name), picture(blobs, screen)) else {
                continue;
            };
            for t in [3_440.0, 4_500.0, 5_240.0, 5_540.0, 7_500.0] {
                out.push(Shot {
                    file: format!("stage-{name}-{t:05.0}"),
                    sample: sample.clone(),
                    t,
                    screen: Some(screen.clone()),
                });
            }
        }
        for shot in &mut out {
            shot.file = folder
                .join(format!("{}.png", shot.file))
                .to_string_lossy()
                .into_owned();
        }
        out
    }

    fn save(renderer: &DirectXOffscreenRenderer, file: &str) -> Result<()> {
        let target = renderer.target_raw().context("no target")?;
        let (device, context) = renderer.device_raw().context("no device")?;
        let target = unsafe { ID3D11Texture2D::from_raw_borrowed(&target) }.context("target")?;
        let device = unsafe { ID3D11Device::from_raw_borrowed(&device) }.context("device")?;
        let context =
            unsafe { ID3D11DeviceContext::from_raw_borrowed(&context) }.context("context")?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { target.GetDesc(&mut desc) };
        desc.Usage = D3D11_USAGE_STAGING;
        desc.BindFlags = 0;
        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        desc.MiscFlags = 0;
        let mut staging = None;
        unsafe { device.CreateTexture2D(&desc, None, Some(&mut staging))? };
        let staging = staging.context("no staging texture")?;
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe {
            context.CopyResource(&staging, target);
            context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        }
        let mut rgba = image::RgbaImage::new(desc.Width, desc.Height);
        for (y, row) in rgba.rows_mut().enumerate() {
            let source = unsafe {
                std::slice::from_raw_parts(
                    mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize),
                    desc.Width as usize * 4,
                )
            };
            for (pixel, bgra) in row.zip(source.as_chunks::<4>().0) {
                *pixel = image::Rgba([bgra[2], bgra[1], bgra[0], 255]);
            }
        }
        unsafe { context.Unmap(&staging, 0) };
        rgba.save(file)?;
        Ok(())
    }

    fn size(shot: &Shot) -> (Size<DevicePixels>, f32) {
        let (w, h, scale) = if shot.screen.is_some() {
            (1_280, 720, 1.0)
        } else {
            let scale = std::env::var("HYDRA_DEV_NOTICE_SCALE")
                .ok()
                .and_then(|v| v.parse::<f32>().ok())
                .unwrap_or(2.0);
            ((600.0 * scale) as i32, (220.0 * scale) as i32, scale)
        };
        (
            Size {
                width: DevicePixels(w),
                height: DevicePixels(h),
            },
            scale,
        )
    }

    fn draw(shots: Vec<Shot>, cx: &mut App) -> Result<()> {
        let content = Rc::new(RefCell::new(None));
        let renderer = DirectXOffscreenRenderer::new(None)?;
        let root = content.clone();
        let window = cx.open_offscreen_window(
            OffscreenWindowOptions {
                size: Size {
                    width: DevicePixels(1_200),
                    height: DevicePixels(440),
                },
                scale_factor: 2.0,
            },
            Box::new(renderer.clone()),
            move |_, cx| cx.new(|_| Canvas(root)),
        )?;
        for shot in shots {
            let (size, scale) = size(&shot);
            let file = shot.file.clone();
            *content.borrow_mut() = Some(Rc::new(shot));
            window.resize(size, scale, cx);
            window.force_frame(cx)?;
            window.force_frame(cx)?;
            save(&renderer, &file)?;
        }
        Ok(())
    }

    pub fn start(cx: &mut App) {
        let Some(folder) = std::env::var_os("HYDRA_DEV_NOTICE_SHEET").map(PathBuf::from) else {
            return;
        };
        let blobs = std::env::var_os("HYDRA_DEV_NOTICE_BLOBS")
            .map(PathBuf::from)
            .unwrap_or_default();
        if let Err(error) = std::fs::create_dir_all(&folder) {
            log::error!("notice sheet folder: {error}");
            return;
        }
        cx.spawn(async move |cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1_500))
                .await;
            cx.update(|cx| {
                if let Err(error) = draw(shots(&folder, &blobs), cx) {
                    log::error!("notice sheet: {error:#}");
                }
                cx.quit();
            });
        })
        .detach();
    }
}
