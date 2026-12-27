//! A yes or no that any page of Big Picture can ask (`ask`), over whatever is
//! open.

use std::cell::RefCell;
use std::time::Instant;

use gpui::{App, SharedString, Window};

use crate::app::tr;
use crate::big_picture::components::modal::{ModalMotion, layer_portal};
use crate::big_picture::modals::confirmation::{self, ConfirmationModal};
use crate::big_picture::nav::Handler;
use crate::services::mac_steam::Question;

type Confirmed = Box<dyn FnOnce(&mut App)>;

#[derive(Default)]
struct Asked {
    title: SharedString,
    description: SharedString,
    confirm: SharedString,
    danger: bool,
    confirmed: Option<Confirmed>,
    other: Option<(SharedString, Confirmed)>,
    motion: ModalMotion,
}

thread_local! {
    static ASKED: RefCell<Asked> = RefCell::new(Asked::default());
}

pub fn ask(question: Question, confirmed: impl FnOnce(&mut App) + 'static, cx: &mut App) {
    ASKED.with(|asked| {
        let mut asked = asked.borrow_mut();
        asked.title = question.title;
        asked.description = question.description;
        asked.confirm = question.confirm;
        asked.danger = question.danger;
        asked.other = question.other;
        asked.confirmed = Some(Box::new(confirmed));
        asked.motion.set_visible(true, Instant::now());
    });
    redraw(cx);
}

/// Closes the question for its other action.
fn other(cx: &mut App) {
    // the label stays while the question fades out
    let action = ASKED.with(|asked| {
        let mut asked = asked.borrow_mut();
        let nothing: Confirmed = Box::new(|_| {});
        let (_, action) = asked.other.as_mut()?;
        Some(std::mem::replace(action, nothing))
    });
    if close(cx).is_some()
        && let Some(action) = action
    {
        action(cx);
    }
}

/// Closes the question; what it would have done, unless that was done.
fn close(cx: &mut App) -> Option<Confirmed> {
    let confirmed = ASKED.with(|asked| {
        let mut asked = asked.borrow_mut();
        asked.motion.set_visible(false, Instant::now());
        asked.confirmed.take()
    });
    redraw(cx);
    confirmed
}

fn redraw(cx: &mut App) {
    if let Some(root) = crate::big_picture::root() {
        root.update(cx, |_, cx| cx.notify());
    }
}

/// Draws the question on the modal layer while there is one.
pub fn render(window: &mut Window) {
    let now = Instant::now();
    let shown = ASKED.with(|asked| {
        let mut asked = asked.borrow_mut();
        asked.motion.mounted(now).then(|| {
            let texts = (
                asked.title.clone(),
                asked.description.clone(),
                asked.confirm.clone(),
                asked.other.as_ref().map(|(label, _)| label.clone()),
            );
            (texts, asked.danger, std::mem::take(&mut asked.motion))
        })
    });
    let Some(((title, description, confirm_label, other_label), danger, motion)) = shown else {
        return;
    };
    let modal = ConfirmationModal {
        layer_id: "question-confirmation".into(),
        title,
        description,
        confirm_label,
        cancel_label: tr("mac_wine.cancel"),
        on_close: Handler::new(|_, cx| drop(close(cx))),
        on_confirm: Handler::new(|_, cx| {
            if let Some(confirmed) = close(cx) {
                confirmed(cx);
            }
        }),
        loading: false,
        danger,
        close_on_backdrop: true,
        style: confirmation::style(window),
        power_buttons: false,
    }
    .render_with_other(
        &motion,
        other_label.map(|label| (label, Handler::new(|_, cx| other(cx)))),
        window,
    );
    ASKED.with(|asked| asked.borrow_mut().motion = motion);
    if let Some(modal) = modal {
        layer_portal(modal);
    }
}
