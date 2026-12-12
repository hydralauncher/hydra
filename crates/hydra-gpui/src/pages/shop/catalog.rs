//! The designer's prototype catalog (v4.2.0). There is no shop API yet and
//! no real frame sets, so every item shows the sample Aurora frame.

#[derive(Clone, Debug, PartialEq)]
pub struct ShopItem {
    pub id: &'static str,
    pub name: &'static str,
    pub price: i64,
    pub is_animated: bool,
    pub level_required: Option<i64>,
    pub is_new: bool,
    pub is_owned: bool,
    pub is_equipped: bool,
    /// The featured item's description
    pub description: Option<&'static str>,
}

const fn item(id: &'static str, name: &'static str, price: i64, is_animated: bool) -> ShopItem {
    ShopItem {
        id,
        name,
        price,
        is_animated,
        level_required: None,
        is_new: false,
        is_owned: false,
        is_equipped: false,
        description: None,
    }
}

const fn owned(mut item: ShopItem) -> ShopItem {
    item.is_owned = true;
    item
}

const fn new(mut item: ShopItem) -> ShopItem {
    item.is_new = true;
    item
}

const fn level(mut item: ShopItem, level: i64) -> ShopItem {
    item.level_required = Some(level);
    item
}

pub const FEATURED_ITEM: ShopItem = ShopItem {
    description: Some(
        "Faixas de luz verde, azul e violeta que se dobram em volta do seu avatar, como a aurora boreal vista do norte.",
    ),
    ..new(item("a-aurora", "Aurora", 1800, true))
};

pub const SHOP_ITEMS: [ShopItem; 17] = [
    owned(item("a-glitch", "Glitch", 600, true)),
    level(item("a-pulse", "Pulso", 500, true), 15),
    owned(item("a-orbit", "Órbita", 900, true)),
    owned(new(item("a-arcade", "Fliperama", 800, true))),
    item("a-snake", "Cobrinha", 700, true),
    item("a-bolt", "Relâmpago", 1200, true),
    item("a-embers", "Brasas", 1100, true),
    item("a-rays", "Raios de sol", 1400, true),
    owned(item("a-silver", "Metal · Prata", 1000, true)),
    level(item("a-gold", "Metal · Ouro", 2500, true), 30),
    owned(item("a-sakura", "Sakura", 1500, true)),
    ShopItem {
        is_equipped: true,
        ..owned(item("f-tracejada", "Tracejada", 400, false))
    },
    owned(item("f-dupla", "Dupla", 750, false)),
    level(item("f-colchetes", "Colchetes", 600, false), 15),
    owned(new(item("f-pontilhada", "Pontilhada", 900, false))),
    item("f-orbita", "Órbita", 1200, false),
    level(item("f-hidra", "Hidra", 1500, false), 30),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    All,
    Animated,
    Simple,
}

impl Category {
    pub const ALL: [Category; 3] = [Category::All, Category::Animated, Category::Simple];

    pub fn key(self) -> &'static str {
        match self {
            Category::All => "all",
            Category::Animated => "animated",
            Category::Simple => "simple",
        }
    }

    pub fn holds(self, item: &ShopItem) -> bool {
        match self {
            Category::All => true,
            Category::Animated => item.is_animated,
            Category::Simple => !item.is_animated,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Owned,
    Locked,
    Short,
    Buy,
}

pub fn state(item: &ShopItem, level: i64, coins: i64) -> State {
    if item.is_owned {
        return State::Owned;
    }
    if item.level_required.is_some_and(|required| required > level) {
        return State::Locked;
    }
    if coins >= item.price {
        State::Buy
    } else {
        State::Short
    }
}

/// The items a tab shows (`hide_owned` leaves the owned ones out).
pub fn visible(category: Category, hide_owned: bool) -> impl Iterator<Item = &'static ShopItem> {
    SHOP_ITEMS
        .iter()
        .filter(move |item| category.holds(item) && (!hide_owned || !item.is_owned))
}
