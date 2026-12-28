use super::super::model::{Kind, Notice, Pictures, Tier};

pub const LIT: f32 = 3_080.0;
pub const RUN: (f32, f32) = (3_450.0, 5_050.0);
pub const HIT: f32 = 5_200.0;
pub const STRIPES: [u32; 5] = [0xf8c802, 0xfc5812, 0xfb0026, 0xc80078, 0x7300a4];
pub const ERROR: u32 = 0xff8494;
pub const BARS: [Option<(f32, f32)>; 4] =
    [None, Some((640.0, 880.0)), Some((1_000.0, 1_400.0)), None];
pub const TUBE: [(f32, f32, f32, f32, f32); 4] = [
    (430.0, 700.0, 90.0, 370.0, 600.0),
    (520.0, 900.0, 90.0, 470.0, 700.0),
    (900.0, 1_250.0, 90.0, 600.0, 820.0),
    (430.0, 700.0, 90.0, 800.0, 1_080.0),
];

const FLYING_ICONS_MAX: usize = 400;
const HOLD_WITH_HEADLINE: f32 = 5_600.0;
const HOLD_PLAIN: f32 = 4_600.0;

pub struct Look {
    pub sw: f32,
    pub h: f32,
    pub w: f32,
    pub flip: (f32, f32),
    pub open: (f32, f32),
    pub txt: f32,
    pub roll: f32,
    pub hold: f32,
    pub out: f32,
    pub burst: f32,
    pub n: usize,
    pub accent: u32,
    pub light: u32,
    pub dark: u32,
    pub edge: (u32, f32),
}

pub const TIERS: [Look; 4] = [
    Look {
        sw: 72.0,
        h: 72.0,
        w: 400.0,
        flip: (430.0, 640.0),
        open: (560.0, 980.0),
        txt: 780.0,
        roll: 2_500.0,
        hold: 0.0,
        out: 520.0,
        burst: 0.0,
        n: 0,
        accent: 0xffffff,
        light: 0xffffff,
        dark: 0x8e919b,
        edge: (0xffffff, 0.16),
    },
    Look {
        sw: 72.0,
        h: 72.0,
        w: 440.0,
        flip: (520.0, 740.0),
        open: (700.0, 1_160.0),
        txt: 940.0,
        roll: 2_700.0,
        hold: 6_000.0,
        out: 620.0,
        burst: 640.0,
        n: 12,
        accent: 0xf0b83a,
        light: 0xffe9b0,
        dark: 0x6b4710,
        edge: (0xf0b83a, 0.5),
    },
    Look {
        sw: 76.0,
        h: 76.0,
        w: 460.0,
        flip: (900.0, 1_100.0),
        open: (1_060.0, 1_540.0),
        txt: 1_300.0,
        roll: 3_200.0,
        hold: 6_800.0,
        out: 780.0,
        burst: 1_000.0,
        n: 20,
        accent: 0xb98cff,
        light: 0xf1e6ff,
        dark: 0x3f2378,
        edge: (0xb98cff, 0.55),
    },
    Look {
        sw: 88.0,
        h: 88.0,
        w: 480.0,
        flip: (430.0, 640.0),
        open: (560.0, 980.0),
        txt: 780.0,
        roll: 2_500.0,
        hold: 9_700.0,
        out: 1_000.0,
        burst: HIT,
        n: 28,
        accent: 0x35dccb,
        light: 0xdcfffa,
        dark: 0x0a4f52,
        edge: (0x35dccb, 0.6),
    },
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fx {
    None,
    Fill,
    Tiles,
    Coil,
    Ripple,
    Iris,
    Climb,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Glyph {
    Download,
    Archive,
    Warn,
    Person,
    User,
    Chat,
    Images,
    Sync,
}

impl Glyph {
    pub fn path(self) -> &'static str {
        match self {
            Glyph::Download => {
                "M224,144v64a8,8,0,0,1-8,8H40a8,8,0,0,1-8-8V144a8,8,0,0,1,16,0v56H208V144a8,8,0,0,1,16,0Zm-101.66,5.66a8,8,0,0,0,11.32,0l40-40a8,8,0,0,0-11.32-11.32L136,124.69V32a8,8,0,0,0-16,0v92.69L93.66,98.34a8,8,0,0,0-11.32,11.32Z"
            }
            Glyph::Archive => {
                "M224,48H32A16,16,0,0,0,16,64V88a16,16,0,0,0,16,16v88a16,16,0,0,0,16,16H208a16,16,0,0,0,16-16V104a16,16,0,0,0,16-16V64A16,16,0,0,0,224,48ZM208,192H48V104H208ZM224,88H32V64H224V88ZM96,136a8,8,0,0,1,8-8h48a8,8,0,0,1,0,16H104A8,8,0,0,1,96,136Z"
            }
            Glyph::Warn => {
                "M128,24A104,104,0,1,0,232,128,104.11,104.11,0,0,0,128,24Zm-8,56a8,8,0,0,1,16,0v56a8,8,0,0,1-16,0Zm8,104a12,12,0,1,1,12-12A12,12,0,0,1,128,184Z"
            }
            Glyph::Person => {
                "M256,136a8,8,0,0,1-8,8H232v16a8,8,0,0,1-16,0V144H200a8,8,0,0,1,0-16h16V112a8,8,0,0,1,16,0v16h16A8,8,0,0,1,256,136Zm-57.87,58.85a8,8,0,0,1-12.26,10.3C165.75,181.19,138.09,168,108,168s-57.75,13.19-77.87,37.15a8,8,0,0,1-12.25-10.3c14.94-17.78,33.52-30.41,54.17-37.17a68,68,0,1,1,71.9,0C164.6,164.44,183.18,177.07,198.13,194.85ZM108,152a52,52,0,1,0-52-52A52.06,52.06,0,0,0,108,152Z"
            }
            Glyph::User => {
                "M128,24A104,104,0,1,0,232,128,104.11,104.11,0,0,0,128,24ZM74.08,197.5a64,64,0,0,1,107.84,0,87.83,87.83,0,0,1-107.84,0ZM96,120a32,32,0,1,1,32,32A32,32,0,0,1,96,120Zm97.76,66.41a79.66,79.66,0,0,0-36.06-28.75,48,48,0,1,0-59.4,0,79.66,79.66,0,0,0-36.06,28.75,88,88,0,1,1,131.52,0Z"
            }
            Glyph::Chat => {
                "M232,128A104,104,0,0,1,79.12,219.82L45.07,231.17a16,16,0,0,1-20.24-20.24l11.35-34.05A104,104,0,1,1,232,128Z"
            }
            Glyph::Images => {
                "M216,40H72A16,16,0,0,0,56,56V72H40A16,16,0,0,0,24,88V200a16,16,0,0,0,16,16H184a16,16,0,0,0,16-16V184h16a16,16,0,0,0,16-16V56A16,16,0,0,0,216,40ZM72,56H216v62.75l-10.07-10.06a16,16,0,0,0-22.63,0l-20,20-44-44a16,16,0,0,0-22.62,0L72,109.37ZM184,200H40V88H56v80a16,16,0,0,0,16,16H184Zm32-32H72V132l36-36,49.66,49.66a8,8,0,0,0,11.31,0L194.63,120,216,141.38V168ZM160,84a12,12,0,1,1,12,12A12,12,0,0,1,160,84Z"
            }
            Glyph::Sync => {
                "M224,48V96a8,8,0,0,1-8,8H168a8,8,0,0,1,0-16h28.69L182.06,73.37a79.56,79.56,0,0,0-56.13-23.43h-.45A79.52,79.52,0,0,0,69.59,72.71,8,8,0,0,1,58.41,61.27a96,96,0,0,1,135,.79L208,76.69V48a8,8,0,0,1,16,0ZM186.41,183.29a80,80,0,0,1-112.47-.66L59.31,168H88a8,8,0,0,0,0-16H40a8,8,0,0,0-8,8v48a8,8,0,0,0,16,0V179.31l14.63,14.63A95.43,95.43,0,0,0,130,222.06h.53a95.36,95.36,0,0,0,67.07-27.33,8,8,0,0,0-11.18-11.44Z"
            }
        }
    }
}

pub struct Spec {
    pub ach: bool,
    pub classic: bool,
    pub hidden: bool,
    pub tier: usize,
    pub headline: bool,
    pub fx: Fx,
    pub lim: f32,
    pub halted: bool,
    pub dots: bool,
    pub glyph: Option<Glyph>,
    pub symbol: Option<Glyph>,
    pub err: bool,
    pub wide: bool,
    pub pic: bool,
    pub fan: usize,
    pub thumb: bool,
    pub percent: Option<u32>,
    pub roll: Vec<i64>,
    pub hash: bool,
    pub tail: Option<i64>,
    pub others: usize,
    pub flying: bool,
    pub points: Option<i64>,
    pub rarity: bool,
}

impl Spec {
    pub fn of(notice: &Notice) -> Spec {
        let kind = notice.kind;
        let ach = matches!(kind, Kind::Achievement | Kind::Several | Kind::Across);
        let tier = if ach {
            match notice.tier {
                Tier::Common => 0,
                Tier::Rare => 1,
                Tier::Ultra => 2,
                Tier::Platinum => 3,
            }
        } else {
            0
        };
        let platinum = tier == 3;
        let climb = matches!(
            kind,
            Kind::Climb | Kind::Lead | Kind::LeadFriends | Kind::Top3 | Kind::Top100
        );
        let symbol = match kind {
            Kind::Missed => Some(Glyph::Chat),
            Kind::CaptureFailed | Kind::UploadFailed => Some(Glyph::Warn),
            Kind::Uploading | Kind::Uploaded => Some(Glyph::Images),
            Kind::MissingPhoto => Some(Glyph::User),
            _ => None,
        };
        let glyph = match kind {
            Kind::Download | Kind::SavedLocally => Some(Glyph::Download),
            Kind::Halted => Some(Glyph::Warn),
            Kind::Extracted => Some(Glyph::Archive),
            Kind::Update => Some(Glyph::Sync),
            Kind::Request => Some(Glyph::Person),
            Kind::Chat | Kind::Support => Some(Glyph::Chat),
            _ => None,
        };
        let fx = match kind {
            Kind::Download | Kind::Halted => Fx::Fill,
            Kind::Extracted => Fx::Tiles,
            Kind::Update => Fx::Coil,
            Kind::Request | Kind::Playing | Kind::Chat | Kind::Support => Fx::Ripple,
            Kind::Captured | Kind::SavedLocally => Fx::Iris,
            _ if climb => Fx::Climb,
            _ => Fx::None,
        };
        let total = notice
            .roll
            .last()
            .copied()
            .or(notice.total)
            .or_else(|| (!notice.others.is_empty()).then(|| notice.others.len() as i64 + 1))
            .filter(|total| *total > 0);
        let others = if platinum {
            total
                .map(|total| (total - 1).max(0) as usize)
                .unwrap_or(notice.others.len())
                .min(FLYING_ICONS_MAX)
        } else {
            0
        };
        let ranked = climb || kind == Kind::MissingPhoto;
        let roll = if ranked {
            notice.roll.clone()
        } else {
            Vec::new()
        };
        Spec {
            ach,
            classic: ach && notice.classic,
            hidden: ach && notice.hidden,
            tier,
            headline: ach && !platinum && notice.headline.is_some(),
            fx: if tier > 0 { Fx::None } else { fx },
            lim: if kind == Kind::Halted { 0.62 } else { 1.0 },
            halted: kind == Kind::Halted,
            dots: matches!(kind, Kind::Chat | Kind::Missed | Kind::Support),
            glyph,
            symbol,
            err: matches!(
                kind,
                Kind::Halted | Kind::CaptureFailed | Kind::UploadFailed
            ),
            wide: matches!(kind, Kind::Captured | Kind::SavedLocally),
            pic: notice.picture.is_some(),
            fan: if matches!(kind, Kind::Several | Kind::Across) {
                notice.fan.len().min(3)
            } else {
                0
            },
            thumb: notice.thumb.is_some(),
            percent: notice.percent,
            roll,
            hash: ranked,
            tail: if platinum {
                notice.total.or(total)
            } else {
                None
            },
            others,
            flying: platinum && !notice.others.is_empty(),
            points: if ach { notice.points } else { None },
            rarity: ach && notice.rarity.is_some(),
        }
    }

    pub fn shown(notice: &Notice, pictures: &Pictures) -> Spec {
        let mut spec = Spec::of(notice);
        spec.pic = pictures.picture.is_some();
        spec.fan = spec.fan.min(pictures.fan.len());
        spec.thumb = pictures.thumb.is_some();
        spec
    }

    pub fn look(&self) -> &'static Look {
        &TIERS[self.tier]
    }

    pub fn platinum(&self) -> bool {
        self.tier == 3
    }

    pub fn climbs(&self) -> usize {
        if self.fx == Fx::Climb {
            self.roll.len().saturating_sub(1)
        } else {
            0
        }
    }

    pub fn has_roll(&self) -> bool {
        (self.platinum() && self.tail.is_some()) || !self.roll.is_empty()
    }

    pub fn hold(&self) -> f32 {
        let look = self.look();
        if look.hold > 0.0 {
            look.hold
        } else if self.ach && self.headline {
            HOLD_WITH_HEADLINE
        } else {
            HOLD_PLAIN
        }
    }

    pub fn exit(&self) -> f32 {
        if self.classic {
            TUBE[self.tier].4
        } else {
            self.look().out
        }
    }

    pub fn width(&self) -> f32 {
        if self.tier == 0 && (self.ach || !self.roll.is_empty()) {
            424.0
        } else {
            self.look().w
        }
    }
}
