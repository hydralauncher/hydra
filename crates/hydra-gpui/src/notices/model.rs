use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{App, RenderImage, SharedString};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Tier {
    #[default]
    Common,
    Rare,
    Ultra,
    Platinum,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Achievement,
    Several,
    Across,
    Download,
    Halted,
    Extracted,
    Update,
    Request,
    Playing,
    Chat,
    Missed,
    Support,
    Captured,
    SavedLocally,
    CaptureFailed,
    Uploading,
    Uploaded,
    UploadFailed,
    Climb,
    Lead,
    LeadFriends,
    Top3,
    Top100,
    MissingPhoto,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lines {
    pub title: SharedString,
    pub body: SharedString,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Picture {
    Url(String),
    File(PathBuf),
    Embedded(&'static [u8]),
    Tile {
        sheet: &'static [u8],
        cell: u32,
        index: u32,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rival {
    pub name: SharedString,
    pub picture: Option<Picture>,
}

pub type Click = Rc<dyn Fn(&mut App)>;

#[derive(Clone)]
pub struct Notice {
    pub kind: Kind,
    pub tier: Tier,
    pub classic: bool,
    pub hidden: bool,
    pub headline: Option<Lines>,
    pub lines: Lines,
    pub game: Option<SharedString>,
    pub picture: Option<Picture>,
    pub fan: Vec<Picture>,
    pub thumb: Option<Picture>,
    pub art: Option<Picture>,
    pub others: Vec<Picture>,
    pub points: Option<i64>,
    pub rarity: Option<SharedString>,
    pub roll: Vec<i64>,
    pub total: Option<i64>,
    pub percent: Option<u32>,
    pub rivals: Vec<Rival>,
    pub on_click: Option<Click>,
    pub group: Option<SharedString>,
    pub silent: bool,
}

impl Notice {
    pub fn new(kind: Kind, title: impl Into<SharedString>, body: impl Into<SharedString>) -> Self {
        Self {
            kind,
            tier: Tier::Common,
            classic: false,
            hidden: false,
            headline: None,
            lines: Lines {
                title: title.into(),
                body: body.into(),
            },
            game: None,
            picture: None,
            fan: Vec::new(),
            thumb: None,
            art: None,
            others: Vec::new(),
            points: None,
            rarity: None,
            roll: Vec::new(),
            total: None,
            percent: None,
            rivals: Vec::new(),
            on_click: None,
            group: None,
            silent: false,
        }
    }
}

#[derive(Clone, Default)]
pub struct Pictures {
    pub picture: Option<Arc<RenderImage>>,
    pub fan: Vec<Arc<RenderImage>>,
    pub thumb: Option<Arc<RenderImage>>,
    pub art: Option<Arc<RenderImage>>,
    pub others: Vec<Arc<RenderImage>>,
    pub rivals: Vec<Option<Arc<RenderImage>>>,
}
