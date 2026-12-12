//! The checkout links: the checkout page with its payment token and the
//! Hydra Cloud page, plus the cloud gift types the gift modal reads.
//!
//! The payment token comes from POST /auth/payment; this module only builds
//! the URLs, so the rules are testable.

use reqwest::Url;
use serde_json::Value;

/// Where the checkout opens: `path` ("/", "/gift" or "/gifts/<id>") and the
/// gift's recipient.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CheckoutOptions {
    pub path: Option<String>,
    pub recipient_id: Option<String>,
}

impl CheckoutOptions {
    /// The profile's gift button: `/gift` for `recipient_id`.
    pub fn gift_for(recipient_id: &str) -> Self {
        Self {
            path: Some("/gift".into()),
            recipient_id: Some(recipient_id.into()),
        }
    }

    /// A received gift's page: `/gifts/<giftId>`.
    pub fn gift_page(gift_id: &str) -> Self {
        Self {
            path: Some(format!("/gifts/{gift_id}")),
            recipient_id: None,
        }
    }
}

/// An encoded id: 8 ASCII letters or digits.
pub fn is_encoded_id(value: &str) -> bool {
    value.len() == 8 && value.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// The paths the checkout may open: "/", "/gift" or "/gifts/<encoded id>".
pub fn is_allowed_path(path: &str) -> bool {
    path == "/" || path == "/gift" || path.strip_prefix("/gifts/").is_some_and(is_encoded_id)
}

/// `MAIN_VITE_CHECKOUT_URL` with the allowed path, `recipientId` when it is
/// an encoded id, and the payment `token` (an existing parameter of the same
/// name is replaced). Paths and ids that fail the checks are dropped instead
/// of failing the checkout. The page has analytics of its own: `analytics=0`
/// when the user switched usage data off.
pub fn checkout_url(
    base: &str,
    options: &CheckoutOptions,
    token: &str,
    usage_data: bool,
) -> Option<Url> {
    let mut url = Url::parse(base).ok()?;
    if let Some(path) = options.path.as_deref().filter(|p| is_allowed_path(p)) {
        url.set_path(path);
    }
    let recipient = options
        .recipient_id
        .as_deref()
        .filter(|id| is_encoded_id(id));
    let mut pairs: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(k, _)| k != "token" && (recipient.is_none() || k != "recipientId"))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    if let Some(recipient) = recipient {
        pairs.push(("recipientId".into(), recipient.into()));
    }
    pairs.push(("token".into(), token.into()));
    if !usage_data {
        pairs.push(("analytics".into(), "0".into()));
    }
    url.query_pairs_mut().clear().extend_pairs(pairs);
    Some(url)
}

/// The Hydra Cloud page: `/cloud` on `MAIN_VITE_CHECKOUT_URL`.
pub fn cloud_page_url(base: &str) -> Option<Url> {
    Url::parse(base).ok()?.join("/cloud").ok()
}

/// The modal's iframe src: the cloud page with
/// `?lng=<lang>[&feature=<feature>]` appended (plain concatenation). The page
/// has analytics of its own: `&analytics=0` when the user switched usage
/// data off.
pub fn cloud_page_src(base: &str, lang: &str, feature: &str, usage_data: bool) -> Option<String> {
    let url = cloud_page_url(base)?;
    let mut src = format!("{url}?lng={lang}");
    if !feature.is_empty() {
        src.push_str("&feature=");
        src.push_str(feature);
    }
    if !usage_data {
        src.push_str("&analytics=0");
    }
    Some(src)
}

/// The language without its region (`pt` for `pt-BR`), "en" when empty.
pub fn page_language(language: &str) -> String {
    match language.split('-').next() {
        Some(lang) if !lang.is_empty() => lang.to_string(),
        _ => "en".into(),
    }
}

/// The notification type of a received cloud gift.
pub const GIFT_NOTIFICATION: &str = "CLOUD_GIFT_RECEIVED";
/// A gift's status until it is accepted.
pub const GIFT_PENDING: &str = "PENDING_ACCEPTANCE";

/// GET /cloud-gifts/:id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CloudGift {
    pub id: String,
    pub duration_months: i64,
    pub message: Option<String>,
    pub status: String,
    pub buyer_id: String,
    pub buyer_name: String,
    pub buyer_picture: Option<String>,
}

impl CloudGift {
    pub fn from_json(id: &str, value: &Value) -> Option<Self> {
        let text = |v: Option<&Value>| v.and_then(Value::as_str).map(str::to_string);
        let buyer = value.get("buyer");
        Some(Self {
            id: id.to_string(),
            duration_months: value
                .get("durationMonths")
                .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)))
                .unwrap_or(0),
            message: text(value.get("message")).filter(|m| !m.is_empty()),
            status: text(value.get("status"))?,
            buyer_id: text(buyer.and_then(|b| b.get("id"))).unwrap_or_default(),
            buyer_name: text(buyer.and_then(|b| b.get("displayName"))).unwrap_or_default(),
            buyer_picture: text(buyer.and_then(|b| b.get("profileImageUrl")))
                .filter(|p| !p.is_empty()),
        })
    }

    pub fn is_pending(&self) -> bool {
        self.status == GIFT_PENDING
    }
}

/// The gift id of a CLOUD_GIFT_RECEIVED notification (`variables.giftId`),
/// or None for any other notification.
pub fn gift_id_of(notification: &Value) -> Option<String> {
    if notification.get("type").and_then(Value::as_str) != Some(GIFT_NOTIFICATION) {
        return None;
    }
    notification
        .get("variables")
        .and_then(|v| v.get("giftId"))
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
}

/// The localStorage key that hides a gift's modal for good.
pub fn suppression_key(gift_id: &str) -> String {
    format!("cloudGiftModalSuppressed:{gift_id}")
}
