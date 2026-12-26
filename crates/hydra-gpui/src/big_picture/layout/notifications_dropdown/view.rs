//! How the list, its menu and its dialogs are drawn.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, img, prelude::*, px, svg,
};
use hydra_bp_nav::screen_actions::{ScreenActionDefinition, ScreenActions};
use hydra_bp_nav::{FocusDirection, FocusOverrideTarget, FocusOverrides};
use serde_json::Value;

use super::{
    CLEAR_ALL_ID, CLOSE_ID, Dialog, LAYER_ID, LOADING_ID, Load, MARK_ALL_ID, Older, RETRY_ID,
    RETRY_OLDER_ID, Row, Target, open_on_desktop, press,
};
use crate::app::tr;
use crate::big_picture::app::BigPicture;
use crate::big_picture::components::context_menu::{ContextMenu, ContextMenuItem};
use crate::big_picture::components::tv_dialog::{
    Hint, Pad, Rows, Sizes, TvButton, TvDialog, hints, paragraph,
};
use crate::big_picture::components::{exact, icon, outline};
use crate::big_picture::nav::{self, Handler, elements::FocusItem, elements::Group, layout as ids};
use crate::big_picture::router::Route;
use crate::big_picture::theme::{self, white};
use crate::components::leaderboard_notification as leaderboard;
use crate::images::Recipe;
use crate::pages::notifications_data::{Content, content, is_read, stays_until_answered, text};
use crate::theme::hex;

const REGION_ID: &str = "sidebar-notifications-dropdown-region";
const SCROLL_ID: &str = "sidebar-notifications-dropdown-scroll";
const DIALOG_LAYER_ID: &str = "notifications-dialog-layer";
const CANCEL_ID: &str = "notifications-dialog-cancel";
const CONFIRM_ID: &str = "notifications-dialog-confirm";
const GAME_ID: &str = "notifications-dialog-game";
const DESKTOP_ID: &str = "notifications-dialog-desktop";
/// Beside the bell, and as far from the window's top and bottom.
const OFFSET: f32 = 16.;
/// The list's left edge while the sidebar's bell isn't drawn yet.
const LEFT_WITHOUT_BELL: f32 = 344.;
const MARGIN: f32 = 24.;
/// The panel's width on a TV, and on a handheld.
const WIDTH: f32 = 1080.;
const WIDTH_HANDHELD: f32 = 912.;
const RADIUS: f32 = 4.;
const PANEL_RADIUS: f32 = 12.;
const SHADOW_Y: f32 = 24.;
const SHADOW_BLUR: f32 = 40.;
/// Buttons this high or higher are a TV's.
const TV_BUTTON: f32 = 60.;
/// Above and below a row, as a share of the gap.
const ROW_PADDING: f32 = 0.6;
/// Line heights, as a share of the text size.
const TITLE_LINE: f32 = 1.2;
const BODY_LINE: f32 = 1.3;
const SMALL_LINE: f32 = 1.35;
const EMPTY_LINE: f32 = 1.45;
/// An icon and a badge, as a share of the picture they are in.
const ICON_SHARE: f32 = 0.5;
const BADGE_SHARE: f32 = 0.68;
/// The unread dot, as a share of the small text.
const DOT_SHARE: f32 = 0.9;
/// The bell of the empty list, as a share of an icon.
const EMPTY_ICON: f32 = 1.6;

const UNREAD_TITLE: u32 = 0xffffff;
const UNREAD_TEXT: u32 = 0xb4b4b4;
const READ_TITLE: u32 = 0xb4b4b4;
const READ_TEXT: u32 = 0x8f8f8f;
const FOCUSED_ROW: u32 = 0x1a1a1a;
const PICTURE_BACKGROUND: u32 = 0x1c1c1c;

/// The sizes only the list has.
struct Panel {
    sizes: Sizes,
    width: f32,
    picture: f32,
}

impl Panel {
    fn of(window: &Window) -> Self {
        let sizes = Sizes::of(window);
        let tv = sizes.button >= TV_BUTTON;
        Panel {
            sizes,
            width: if tv { WIDTH } else { WIDTH_HANDHELD },
            // a picture as high as a button
            picture: sizes.button,
        }
    }
}

fn overrides(targets: [(FocusDirection, Option<String>); 4]) -> FocusOverrides {
    targets
        .into_iter()
        .fold(FocusOverrides::new(), |overrides, (direction, id)| {
            overrides.with(
                direction,
                id.map_or(FocusOverrideTarget::Block, FocusOverrideTarget::item),
            )
        })
}

/// The box of a row, with the focus' look.
fn row_box(id: &str, sizes: &Sizes, click: Option<Handler>) -> gpui::Stateful<gpui::Div> {
    let focused = nav::is_focus_visible(id);
    div()
        .id(SharedString::from(id.to_string()))
        .relative()
        .w_full()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(sizes.gap))
        .px(px(sizes.gap))
        .py(px((sizes.gap * ROW_PADDING).round()))
        .rounded(px(8.))
        .when(focused, |d| {
            d.bg(hex(FOCUSED_ROW))
                .child(outline(3., -3., 8., white(1.)))
        })
        .when(nav::pointer_events() && click.is_some(), |d| {
            d.cursor_pointer().hover(|s| s.bg(white(0.05)))
        })
}

fn title_text(text: impl IntoElement, sizes: &Sizes) -> gpui::Div {
    div()
        .text_size(px(sizes.body))
        .line_height(px((sizes.body * BODY_LINE).round()))
        .font_weight(FontWeight::BOLD)
        .child(text)
}

fn small_text(text: impl IntoElement, sizes: &Sizes) -> gpui::Div {
    div()
        .text_size(px(sizes.small))
        .line_height(px((sizes.small * SMALL_LINE).round()))
        .child(text)
}

/// The icon in a picture's place.
fn glyph(row: &Row, content: &Content, size: f32) -> AnyElement {
    let color = hex(0xcecece);
    let asset = |path: SharedString| {
        svg()
            .path(path)
            .size(px((size * ICON_SHARE).round()))
            .text_color(color)
            .into_any_element()
    };
    if content.glyph == "ra" {
        let side = px((size * BADGE_SHARE).round());
        return img(SharedString::from("icons/retroachievements.png"))
            .size(side)
            .into_any_element();
    }
    if let Some(info) = leaderboard_info(row) {
        return asset(if info.missing_photo {
            crate::assets::icon("device-camera-24")
        } else {
            crate::pages::leaderboards::metric_icon(&info.metric)
        });
    }
    if content.glyph == "package" {
        return asset(crate::assets::icon("package-24"));
    }
    let name = match content.glyph {
        "person" => "user",
        "star" => "star-fill",
        "comment" => "chat-circle-fill",
        "thumbsup" => "thumbs-up-fill",
        "heart" => "heart-fill",
        "gift" => "gift",
        "trophy" => "trophy",
        "sync" => "arrow-clockwise",
        "download" => "download-simple",
        _ => "bell",
    };
    icon(name, (size * ICON_SHARE).round(), color).into_any_element()
}

fn leaderboard_info(row: &Row) -> Option<leaderboard::Info> {
    (!row.local())
        .then(|| leaderboard::Info::parse(&row.value))
        .flatten()
}

/// The library's icon of a game.
fn library_icon(shop: &str, object_id: &str) -> Option<String> {
    crate::big_picture::library::games()
        .iter()
        .find(|g| g.shop() == shop && g.object_id() == object_id)
        .and_then(|g| {
            g.get("customIconUrl")
                .or_else(|| g.get("iconUrl"))
                .and_then(Value::as_str)
                .map(str::to_string)
        })
}

/// The game a leaderboard notification is about, as its page's path.
fn board_game(row: &Row) -> Option<String> {
    let game = leaderboard_info(row)?.game?;
    Some(format!("/game/{}/{}", game.shop, game.object_id))
}

/// Why a notification has no page here, for its dialog.
fn desktop_note(kind: &str) -> Option<&'static str> {
    match kind {
        "LEADERBOARD_MISSING_PHOTO" => Some("You can change your photo in the desktop window."),
        "LEADERBOARD_RANK_CHANGED" => Some("Leaderboards are in the desktop window."),
        "RETROACHIEVEMENTS_CREDENTIALS_INVALID" | "RETROACHIEVEMENTS_CREDENTIALS_RESTORED" => {
            Some("RetroAchievements is set up in the desktop window, in Settings, Integrations.")
        }
        _ => None,
    }
}

impl BigPicture {
    /// The notification's picture, else its game's.
    fn notifications_picture_url(&mut self, row: &Row, cx: &mut Context<Self>) -> Option<String> {
        let picture = text(&row.value, "pictureUrl");
        if !picture.is_empty() {
            return Some(picture);
        }
        if let Some(info) = leaderboard_info(row) {
            let game = info.game?;
            return library_icon(&game.shop, &game.object_id)
                .or_else(|| self.notifications_game_picture(&game, cx));
        }
        // the others of the account have an icon of their own
        if !row.local() {
            return None;
        }
        let path = row.destination()?;
        match Route::parse(&path) {
            Route::Game { shop, object_id } => library_icon(&shop, &object_id),
            _ => None,
        }
    }

    fn notifications_game_picture(
        &mut self,
        game: &leaderboard::Game,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        let key = format!("{}:{}", game.shop, game.object_id);
        let pictures = &mut self.sidebar.notifications.game_pictures;
        if let Some(known) = pictures.get(&key) {
            return known.clone();
        }
        pictures.insert(key.clone(), None);
        let this = cx.entity().downgrade();
        leaderboard::load_assets(game, move |assets, cx| {
            let url = assets
                .and_then(|assets| leaderboard::nullish(&assets, &["iconUrl", "coverImageUrl"]));
            let _ = this.update(cx, |root, cx| {
                root.sidebar.notifications.game_pictures.insert(key, url);
                cx.notify();
            });
        });
        None
    }

    /// The pictures of the rows, asked for at the size the dialogs need.
    fn notifications_pictures(
        &mut self,
        rows: &[Row],
        window: &Window,
        cx: &mut Context<Self>,
    ) -> HashMap<String, String> {
        let mut urls = HashMap::new();
        for row in rows {
            if let Some(url) = self.notifications_picture_url(row, cx) {
                urls.insert(row.key.clone(), url);
            }
        }
        let side = (Sizes::of(window).picture() * window.scale_factor()).ceil() as u32;
        let images = &mut self.sidebar.notifications.images;
        images.set_wanted(urls.values().cloned().collect::<HashSet<_>>());
        for url in urls.values() {
            images.request(url, Recipe::ChromiumSquare { px: side }, side);
        }
        urls
    }

    /// The picture at `size`, or the icon in its place.
    fn notifications_picture(
        &self,
        row: &Row,
        url: Option<&String>,
        content: &Content,
        size: f32,
    ) -> AnyElement {
        let image = url.and_then(|url| {
            self.sidebar
                .notifications
                .images
                .get(url)
                .map(|art| art.image.clone())
        });
        match image {
            Some(image) => img(image)
                .flex_none()
                .size(px(size))
                .rounded(px(RADIUS))
                .into_any_element(),
            None => div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(size))
                .rounded(px(RADIUS))
                .bg(hex(PICTURE_BACKGROUND))
                // nothing while the picture loads
                .when(url.is_none(), |d| d.child(glyph(row, content, size)))
                .into_any_element(),
        }
    }

    fn notifications_menu_items(
        &self,
        row: &Row,
        size: f32,
        cx: &mut Context<Self>,
    ) -> Vec<ContextMenuItem> {
        let run = |f: fn(&mut BigPicture, &Row, &mut Context<BigPicture>), cx: &mut _| {
            let row = row.clone();
            press(cx, move |root, _, cx| f(root, &row, cx))
        };
        let mut items = Vec::new();
        let target = row.target();
        if target == Target::Update {
            items.push(
                ContextMenuItem::new("update-now", "Update Now")
                    .icon("arrow-clockwise", size)
                    .on_select(run(
                        |root, row, cx| root.notifications_open_item(&row.key, cx),
                        cx,
                    )),
            );
        }
        if row.local()
            && let Target::Page(path) = &target
            && matches!(Route::parse(path), Route::Game { .. })
        {
            items.push(
                ContextMenuItem::new("open-game", "Open Game")
                    .icon("game-controller", size)
                    .on_select(run(
                        |root, row, cx| root.notifications_open_item(&row.key, cx),
                        cx,
                    )),
            );
        }
        if row.friend_request() {
            items.push(
                ContextMenuItem::new("accept-friend-request", "Accept Request")
                    .icon("user-check", size)
                    .on_select(run(
                        |root, row, cx| {
                            root.notifications_answer_friend_request(row, "ACCEPTED", cx)
                        },
                        cx,
                    )),
            );
            items.push(
                ContextMenuItem::new("refuse-friend-request", "Refuse Request")
                    .icon("user-minus", size)
                    .on_select(run(
                        |root, row, cx| {
                            root.notifications_answer_friend_request(row, "REFUSED", cx)
                        },
                        cx,
                    )),
            );
        }
        if !is_read(&row.value) {
            items.push(
                ContextMenuItem::new("mark-read", "Mark as Read")
                    .icon("check-circle", size)
                    .on_select(run(
                        |root, row, cx| root.notifications_mark_read(row, cx),
                        cx,
                    )),
            );
        }
        // the server keeps the friend requests
        if !stays_until_answered(&row.value) {
            items.push(
                ContextMenuItem::new("dismiss", "Dismiss Notification")
                    .icon("trash", size)
                    .danger(true)
                    .on_select(run(|root, row, cx| root.notifications_dismiss(row, cx), cx)),
            );
        }
        items
    }

    fn render_notifications_menu(
        &mut self,
        rows: &[Row],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (key, position) = self.sidebar.notifications.menu.clone()?;
        let items = rows
            .iter()
            .find(|row| row.key == key)
            .map(|row| self.notifications_menu_items(row, Sizes::of(window).small, cx))
            .unwrap_or_default();
        if items.is_empty() {
            self.sidebar.notifications.menu = None;
            return None;
        }
        Some(
            ContextMenu {
                key: "notifications".into(),
                items,
                position,
                on_close: press(cx, |root, _, cx| {
                    root.sidebar.notifications.menu = None;
                    cx.notify();
                }),
                restore_focus_id: None,
            }
            .render_large(window),
        )
    }

    fn render_notifications_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let motion = self.sidebar.notifications.dialog_motion.clone();
        if !motion.mounted(Instant::now()) {
            self.sidebar.notifications.dialog = None;
            return None;
        }
        let close = press(cx, |root, _, cx| root.notifications_close_dialog(cx));
        let sizes = Sizes::of(window);
        let button = |id: &str, label: SharedString| TvButton::new(id, label);
        let cancel = |label: &str| button(CANCEL_ID, exact(label)).on_click(close.clone());
        let mut body: Vec<AnyElement> = Vec::new();
        let (title, back_label, footer) = match self.sidebar.notifications.dialog.as_ref()? {
            Dialog::Clear { requests } => {
                body.push(paragraph(
                    tr("notifications_page.clear_all_description"),
                    &sizes,
                ));
                if *requests {
                    body.push(paragraph(
                        tr("notifications_page.clear_all_friend_requests"),
                        &sizes,
                    ));
                }
                let clear = button(CONFIRM_ID, tr("notifications_page.clear_all"))
                    .icon("trash")
                    .on_click(press(cx, |root, _, cx| {
                        root.notifications_close_dialog(cx);
                        root.notifications_clear_all(cx);
                    }));
                (
                    tr("notifications_page.clear_all_title"),
                    "Cancel",
                    vec![cancel("Cancel"), clear],
                )
            }
            Dialog::Update(row) => {
                body.push(paragraph(text(&row.value, "description"), &sizes));
                let update =
                    button(CONFIRM_ID, exact("Update Now")).on_click(press(cx, |root, _, cx| {
                        root.notifications_close_dialog(cx);
                        // a refused restart is told once no list is open
                        root.notifications_close(cx);
                        cx.defer(crate::services::app_update::restart);
                    }));
                (
                    text(&row.value, "title").into(),
                    "Cancel",
                    vec![cancel("Cancel"), update],
                )
            }
            Dialog::Details(row) => {
                let row = row.clone();
                let content = content(&row.value, row.local(), &self.sidebar.notifications.badges);
                let url = self.notifications_picture_url(&row, cx);
                let picture =
                    self.notifications_picture(&row, url.as_ref(), &content, sizes.picture());
                body.push(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(sizes.gap))
                        .child(picture)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(paragraph(content.description, &sizes)),
                        )
                        .into_any_element(),
                );
                body.extend(desktop_note(&row.kind()).map(|note| {
                    small_text(exact(note), &sizes)
                        .text_color(theme::text_secondary())
                        .into_any_element()
                }));
                let mut footer = vec![cancel("Close")];
                footer.extend(board_game(&row).map(|path| {
                    button(GAME_ID, exact("Open Game")).on_click(press(cx, move |root, _, cx| {
                        root.notifications_close_dialog(cx);
                        root.navigate(&path, false, cx);
                    }))
                }));
                footer.extend(row.destination().map(|path| {
                    button(DESKTOP_ID, exact("Open on desktop"))
                        .icon("monitor")
                        .on_click(Handler::new(move |_, cx| open_on_desktop(path.clone(), cx)))
                }));
                (content.title.into(), "Close", footer)
            }
        };
        let buttons: Vec<String> = footer.iter().map(|b| b.id().to_string()).collect();
        TvDialog {
            layer_id: DIALOG_LAYER_ID,
            title,
            initial_focus: CANCEL_ID.into(),
            back_label,
            on_close: close,
            busy: false,
            narrow: true,
            rows: Rows::new([buttons]),
            footer,
        }
        .element(&motion, window, |_, _, _| body)
    }

    /// A row that is not a notification: loading, or a failure with Retry.
    #[allow(clippy::too_many_arguments)]
    fn notifications_notice(
        &self,
        id: &'static str,
        name: &'static str,
        title: SharedString,
        detail: Option<SharedString>,
        targets: FocusOverrides,
        retry: Option<Handler>,
        panel: &Panel,
    ) -> AnyElement {
        let sizes = &panel.sizes;
        let el = row_box(id, sizes, retry.clone())
            .min_h(px(panel.picture + sizes.gap))
            .child(icon(name, sizes.icon, white(1.)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(3.))
                    .child(title_text(title.clone(), sizes).text_color(white(1.)))
                    .children(
                        detail.map(|detail| small_text(detail, sizes).text_color(hex(UNREAD_TEXT))),
                    ),
            )
            .when(retry.is_some(), |d| {
                d.child(
                    title_text(tr("big_picture.screenshots_retry"), sizes)
                        .flex_none()
                        .text_color(white(1.)),
                )
            });
        let mut item = FocusItem::new(id)
            .label(title.to_string())
            .navigation_overrides(targets);
        if let Some(retry) = retry {
            item = item.on_click(retry);
        }
        item.wrap(el).into_any_element()
    }

    fn notifications_row(
        &self,
        row: &Row,
        url: Option<&String>,
        targets: FocusOverrides,
        panel: &Panel,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let sizes = &panel.sizes;
        let id = row.focus_id();
        let read = is_read(&row.value);
        let content = content(&row.value, row.local(), &self.sidebar.notifications.badges);
        let now = crate::app::now_ms();
        let created =
            hydra_core::library::parse_iso_millis(&text(&row.value, "createdAt")).unwrap_or(now);
        let date =
            hydra_i18n::date::format_distance(crate::app::i18n().language(), created, now, true);
        let (title_color, text_color) = if read {
            (hex(READ_TITLE), hex(READ_TEXT))
        } else {
            (hex(UNREAD_TITLE), hex(UNREAD_TEXT))
        };
        let open = {
            let key = row.key.clone();
            press(cx, move |root, _, cx| {
                root.notifications_open_item(&key, cx)
            })
        };
        // Y: the menu at the row's right edge
        let menu = {
            let (key, id) = (row.key.clone(), id.clone());
            press(cx, move |root, _, cx| {
                let at = nav::item_bounds(&id)
                    .map(|b| (f32::from(b.right()), f32::from(b.top())))
                    .unwrap_or_default();
                root.notifications_open_menu(key.clone(), at, cx);
            })
        };
        let dot = (sizes.small * DOT_SHARE).round();
        let picture = div()
            .relative()
            .flex_none()
            .child(self.notifications_picture(row, url, &content, panel.picture))
            .when(!read, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(px(-6.))
                        .right(px(-6.))
                        .size(px(dot))
                        .rounded_full()
                        .bg(theme::error())
                        .border(px(3.))
                        .border_color(theme::background()),
                )
            });
        let dots = {
            let key = row.key.clone();
            div()
                .id(SharedString::from(format!("{id}-dots")))
                .flex_none()
                .child(icon("dots-three-vertical", sizes.icon, hex(0xa6a6a6)))
                .when(nav::pointer_events(), |d| {
                    d.cursor_pointer().on_click(cx.listener(
                        move |root, event: &gpui::ClickEvent, _, cx| {
                            cx.stop_propagation();
                            let at = event.position();
                            root.notifications_open_menu(
                                key.clone(),
                                (f32::from(at.x), f32::from(at.y)),
                                cx,
                            );
                        },
                    ))
                })
        };
        let label = content.title.clone();
        let el = row_box(&id, sizes, Some(open.clone()))
            .child(picture)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(3.))
                    .child(
                        title_text(content.title, sizes)
                            .text_color(title_color)
                            .when(read, |d| d.font_weight(FontWeight::MEDIUM)),
                    )
                    .when(!content.description.is_empty(), |d| {
                        d.child(small_text(content.description, sizes).text_color(text_color))
                    }),
            )
            .child(
                small_text(date, sizes)
                    .flex_none()
                    .whitespace_nowrap()
                    .text_color(if read { hex(READ_TEXT) } else { hex(0xa6a6a6) }),
            )
            .child(dots);
        let mut actions = nav::ItemActions {
            primary: hydra_bp_nav::item_actions::FocusItemPrimaryAction::Handler(open.clone()),
            ..Default::default()
        };
        actions.press.y = Some(menu);
        FocusItem::new(id)
            .label(label)
            .actions(actions)
            .on_click(open)
            .navigation_overrides(targets)
            .wrap(el)
            .into_any_element()
    }

    /// The title, the unread count and the actions on the whole list.
    fn notifications_header(
        &self,
        row: &str,
        panel: &Panel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let sizes = &panel.sizes;
        let state = &self.sidebar.notifications;
        let unread = state.unread_count();
        let enabled = self.notifications_header_ids();
        let button = |id: &'static str, label: SharedString, click: Handler| {
            let at = enabled.iter().position(|other| *other == id);
            let beside =
                |at: Option<usize>| at.and_then(|at| enabled.get(at)).map(|id| id.to_string());
            let left = beside(at.and_then(|at| at.checked_sub(1)));
            TvButton::new(id, label)
                .disabled(at.is_none())
                .overrides(overrides([
                    (FocusDirection::Up, None),
                    (FocusDirection::Down, Some(row.to_string())),
                    (FocusDirection::Left, left.or(Some(row.to_string()))),
                    (FocusDirection::Right, beside(at.map(|at| at + 1))),
                ]))
                .on_click(click)
        };
        let requests = state.api.rows.iter().any(stays_until_answered);
        let buttons = [
            button(
                MARK_ALL_ID,
                tr("notifications_page.mark_all_as_read"),
                press(cx, |root, _, cx| root.notifications_mark_all_read(cx)),
            ),
            button(
                CLEAR_ALL_ID,
                tr("notifications_page.clear_all"),
                press(cx, move |root, _, cx| {
                    root.notifications_show(Dialog::Clear { requests }, cx)
                }),
            ),
        ];
        let no_rows = Rows::new(Vec::<Vec<String>>::new());
        let buttons = buttons.map(|button| button.render(sizes, &no_rows, window));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(sizes.gap))
            .py(px(sizes.gap))
            .pr(px(sizes.gap))
            .pl(px(sizes.pad))
            .child(
                div()
                    .text_size(px(sizes.title))
                    .line_height(px((sizes.title * TITLE_LINE).round()))
                    .font_weight(FontWeight::BOLD)
                    .text_color(white(1.))
                    .child(exact("Notifications")),
            )
            .when(unread > 0, |d| {
                d.child(
                    small_text(unread.to_string(), sizes)
                        .flex_none()
                        .px(px(12.))
                        .py(px(3.))
                        .rounded_full()
                        .bg(theme::error())
                        .text_color(white(1.))
                        .font_weight(FontWeight::BOLD),
                )
            })
            .child(
                div()
                    .flex()
                    .ml_auto()
                    .gap(px(sizes.gap / 2.))
                    .children(buttons),
            )
            .into_any_element()
    }

    /// The header's buttons that do something now, left to right.
    fn notifications_header_ids(&self) -> Vec<&'static str> {
        let state = &self.sidebar.notifications;
        [
            state.can_mark_all().then_some(MARK_ALL_ID),
            state.can_clear().then_some(CLEAR_ALL_ID),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    fn notifications_empty(
        &self,
        close: Handler,
        targets: FocusOverrides,
        panel: &Panel,
        window: &mut Window,
    ) -> AnyElement {
        let sizes = &panel.sizes;
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(sizes.gap))
            .child(icon(
                "bell",
                (sizes.icon * EMPTY_ICON).round(),
                hex(0xa6a6a6),
            ))
            .child(
                div()
                    .text_size(px(sizes.title))
                    .line_height(px((sizes.title * TITLE_LINE).round()))
                    .font_weight(FontWeight::BOLD)
                    .text_color(white(1.))
                    .child(tr("notifications_page.empty_title")),
            )
            .child(
                div()
                    .text_size(px(sizes.body))
                    .line_height(px((sizes.body * EMPTY_LINE).round()))
                    .text_center()
                    .text_color(hex(0xa6a6a6))
                    .child(tr("notifications_page.empty_description")),
            )
            .child(
                TvButton::new(CLOSE_ID, exact("Close notifications"))
                    .overrides(targets)
                    .on_click(close)
                    .render(sizes, &Rows::new(Vec::<Vec<String>>::new()), window),
            )
            .into_any_element()
    }

    /// The open dropdown, its menu and its dialog: portals.
    pub(in crate::big_picture) fn render_notifications_dropdown(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if !self.sidebar.notifications.open {
            let state = &mut self.sidebar.notifications;
            state.initial_focus = None;
            state.menu = None;
            state.dialog = None;
            state.dialog_motion.hide_now();
            return Vec::new();
        }
        let panel = Panel::of(window);
        let sizes = panel.sizes;
        let rows = self.sidebar.notifications.rows();
        let urls = self.notifications_pictures(&rows, window, cx);
        let stops = self.sidebar.notifications.stops(&rows);
        let row = super::landing(self.sidebar.notifications.row.as_ref(), &stops).0;
        let initial_focus = self
            .sidebar
            .notifications
            .initial_focus
            .get_or_insert_with(|| row.clone())
            .clone();
        let first_button = self
            .notifications_header_ids()
            .first()
            .map(|id| id.to_string());
        let targets = |id: &str| {
            let at = stops.iter().position(|stop| stop == id).unwrap_or(0);
            let above = at.checked_sub(1).map(|at| stops[at].clone());
            overrides([
                (FocusDirection::Up, above.or(first_button.clone())),
                (FocusDirection::Down, stops.get(at + 1).cloned()),
                (FocusDirection::Left, None),
                (FocusDirection::Right, first_button.clone()),
            ])
        };
        let close = press(cx, |root, _, cx| root.notifications_close(cx));

        let anchor = nav::item_bounds(ids::BIG_PICTURE_SIDEBAR_NOTIFICATIONS_ID);
        let left = anchor.map_or(LEFT_WITHOUT_BELL, |b| f32::from(b.right()) + OFFSET);
        let viewport = window.viewport_size();
        let width = panel.width.min(f32::from(viewport.width) - left - OFFSET);
        let height = f32::from(viewport.height) - 2. * MARGIN;

        let covered = self.sidebar.notifications.menu.is_some()
            || self.sidebar.notifications.dialog.is_some();
        let element = nav::elements::without_region(|| {
            let dropdown = nav::elements::Layer::new(LAYER_ID)
                .generated()
                .root_region(REGION_ID)
                .initial_focus(initial_focus)
                .scope(|| {
                    Group::vertical(REGION_ID).scope(|| {
                        let header = self.notifications_header(&row, &panel, window, cx);
                        let body = nav::elements::in_scroll(SCROLL_ID, || {
                            self.notifications_list(
                                &rows, &urls, &stops, &targets, &close, &panel, window, cx,
                            )
                        });
                        let scroll = self.sidebar.notifications.scroll.clone();
                        let on_row = nav::current_focus_id()
                            .is_some_and(|id| id.starts_with(super::ITEM_PREFIX));
                        let mut hint = vec![Hint::new(
                            Pad::Confirm,
                            if row == CLOSE_ID { "Close" } else { "Select" },
                        )];
                        if on_row {
                            hint.push(Hint::new(Pad::More, "Options"));
                        }
                        hint.push(Hint::new(Pad::Back, "Close"));
                        let status = self
                            .sidebar
                            .notifications
                            .status
                            .as_ref()
                            .map(|(text, _)| text.clone());
                        let footer =
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_between()
                                .gap(px(sizes.gap))
                                .min_h(px(sizes.button))
                                .px(px(sizes.pad))
                                .py(px((sizes.gap * ROW_PADDING).round()))
                                .border_t_1()
                                .border_color(white(0.1))
                                .child(div().flex_1().min_w_0().children(status.map(|status| {
                                    small_text(status, &sizes).text_color(white(1.))
                                })))
                                .child(hints(hint, &sizes));
                        div()
                            .id("sidebar-notifications-dropdown")
                            .absolute()
                            .left(px(left))
                            .top(px(MARGIN))
                            .w(px(width))
                            .h(px(height))
                            .flex()
                            .flex_col()
                            .overflow_hidden()
                            .rounded(px(PANEL_RADIUS))
                            .bg(theme::background())
                            .border_1()
                            .border_color(hex(0x222222))
                            .shadow(vec![
                                gpui::BoxShadow::new(px(0.), px(SHADOW_Y), theme::black(0.55))
                                    .blur_radius(px(SHADOW_BLUR)),
                            ])
                            // a press inside reaches nothing under it
                            .map(crate::overlay::block_presses)
                            .when(!covered, |d| {
                                let close = close.clone();
                                d.on_mouse_down_out(move |_, window, cx| (close.0)(window, cx))
                            })
                            .child(nav::elements::region_probe(REGION_ID))
                            .child(header)
                            .child(div().flex_none().h(px(1.)).mx(px(MARGIN)).bg(white(0.1)))
                            .child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .min_h_0()
                                    .child(nav::elements::scroll_probe(SCROLL_ID, &scroll))
                                    .child(
                                        div()
                                            .id("sidebar-notifications-dropdown-scroll")
                                            .size_full()
                                            .overflow_y_scroll()
                                            .track_scroll(&scroll)
                                            .child(body),
                                    ),
                            )
                            .child(footer)
                            .into_any_element()
                    })
                });

            // B closes the list (while nothing is over it)
            let mut actions = ScreenActions::default();
            if !covered {
                actions.press.b = Some(ScreenActionDefinition::Handler(close.clone()));
            }
            nav::screen_actions("sidebar-notifications-back", actions);
            dropdown
        });
        let menu = self.render_notifications_menu(&rows, window, cx);
        let dialog = self.render_notifications_dialog(window, cx);
        [Some(element), menu, dialog]
            .into_iter()
            .flatten()
            .collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn notifications_list(
        &self,
        rows: &[Row],
        urls: &HashMap<String, String>,
        stops: &[String],
        targets: &dyn Fn(&str) -> FocusOverrides,
        close: &Handler,
        panel: &Panel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let sizes = &panel.sizes;
        let state = &self.sidebar.notifications;
        if stops[0] == CLOSE_ID {
            return self.notifications_empty(close.clone(), targets(CLOSE_ID), panel, window);
        }
        let mut list: Vec<AnyElement> = Vec::new();
        if stops[0] == LOADING_ID {
            list.push(self.notifications_notice(
                LOADING_ID,
                "arrow-clockwise",
                tr("notifications_page.loading"),
                None,
                targets(LOADING_ID),
                None,
                panel,
            ));
        }
        if state.load == Load::Failed {
            list.push(self.notifications_notice(
                RETRY_ID,
                "warning-circle",
                tr("notifications_page.failed_to_load"),
                Some(tr("notifications_page.failed_to_load_description")),
                targets(RETRY_ID),
                Some(press(cx, |root, _, cx| {
                    root.sidebar.notifications.load = Load::Loading;
                    root.notifications_refresh(cx);
                })),
                panel,
            ));
        }
        for row in rows {
            let targets = targets(&row.focus_id());
            list.push(self.notifications_row(row, urls.get(&row.key), targets, panel, cx));
        }
        if state.older == Older::Failed {
            list.push(self.notifications_notice(
                RETRY_OLDER_ID,
                "warning-circle",
                tr("notifications_page.load_more_failed"),
                None,
                targets(RETRY_OLDER_ID),
                Some(press(cx, |root, _, cx| root.notifications_load_older(cx))),
                panel,
            ));
        }
        div()
            .flex()
            .flex_col()
            .p(px(sizes.gap / 2.))
            .children(list)
            .when(state.older == Older::Loading && !rows.is_empty(), |d| {
                d.child(
                    small_text(tr("notifications_page.loading"), sizes)
                        .p(px(sizes.gap))
                        .text_center()
                        .text_color(hex(0xa6a6a6)),
                )
            })
            .into_any_element()
    }
}
