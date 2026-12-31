//! A notification on a card of its own, in a corner of the screen.
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_compose::{Align, TextStyle};
use smooth_core::color::Color;
use smooth_core::i18n::{pair, tr};
use smooth_core::{rect, Rect};

const W: f32 = 360.0;
/// Where the words begin, and how wide they may be.
const X: f32 = 66.0;
const WORDS: f32 = W - X - 18.0;
const TOP: f32 = 54.0;
/// Four lines.
const MOST: f32 = 68.0;

/// What it says, and where a click on it leads.
pub fn whole(t: &Toast) -> (String, Act) {
    let act = match &t.to {
        To::Sender | To::Flash | To::Timer(_) | To::Event(_) => Act::NoteOpen(t.note.id),
        To::Thread(id) => Act::Agent(id.clone()),
        To::KettuRequest { session: Some(s), .. } => Act::Url(smooth_core::kettu::session_link(s, None)),
        To::KettuRequest { request, .. } => Act::Url(smooth_core::kettu::request_link(request, None)),
        To::File(p) if smooth_core::downloads::starts_something(p) => Act::Reveal(p.clone()),
        To::File(p) => Act::Url(p.clone()),
        To::Update => Act::Open(What::Update),
    };
    (pair(t.note.whole_sender(), format!("{}. {}", t.note.title, t.note.body)), act)
}
/// A right click on it leads to a menu about whoever sent it, if that is not us.
pub fn about(st: &State, n: &smooth_platform::notify::Note, flash: bool) -> Option<Act> {
    (!n.aumid.is_empty()).then(|| Act::Open(What::Menu(Menu::Sender(st.sender(n), flash))))
}
/// What else can be done about it: the words on each button, what they mean, its action, and how wide it is.
pub fn extra(sh: &Shared, t: &Toast) -> Vec<(String, &'static str, Act, f32)> {
    let measure = |label: &str| sh.measure(label, 13.0, 600, None).0.ceil() + 24.0;
    match &t.to {
        To::Sender if !t.note.actions.is_empty() => {
            let label = tr("Notifications").to_owned();
            let w = measure(&label);
            vec![(label, tr("Notifications"), Act::NoteOptions(t.note.id), w)]
        }
        To::Timer(_) => {
            let label = format!("+5 {}", tr("min"));
            let w = measure(&label);
            vec![(label, tr("Five more minutes"), Act::Snooze, w)]
        }
        To::Event(Some(link)) => {
            let label = tr("Join").to_string();
            let w = measure(&label);
            vec![(label, tr("Join"), Act::Join(link.clone()), w)]
        }
        To::KettuRequest { request, .. } => {
            let allow = tr("Allow once").to_string();
            let deny = tr("Deny").to_string();
            let (wa, wd) = (measure(&allow), measure(&deny));
            vec![(allow, tr("Allow once"), Act::KettuAnswer(request.clone(), true), wa), (deny, tr("Deny"), Act::KettuAnswer(request.clone(), false), wd)]
        }
        _ => vec![],
    }
}
/// Who it is from, or the file or the colour it is about.
pub fn face(ui: &mut Ui, t: &Toast, r: Rect) {
    let n = &t.note;
    if let To::File(p) = &t.to {
        return ui.picture(&IconRef::File(p.clone()), r.center(32.0, 32.0));
    }
    match Color::parse(&n.body) {
        _ if !n.aumid.is_empty() || n.face.is_some() => ui.sender(n, r.center(34.0, 34.0)),
        Some(picked) => ui.p.fill(r.center(30.0, 30.0), 9.0, picked),
        None if n.app == smooth_core::APP => super::welcome::mark(ui, r.center(26.0, 26.0)),
        None => ui.p.icon(g::BELL, r, 20.0, ui.c.dim),
    }
}

pub fn size(st: &State, sh: &Shared) -> (f32, f32) {
    let body = st.toast.as_ref().map_or("", |t| &t.note.body);
    let h = if body.is_empty() { 0.0 } else { sh.measure(body, 12.5, 400, Some(WORDS)).1.min(MOST).ceil() + 1.0 };
    let btns = st.toast.as_ref().map_or(0.0, |t| {
        if extra(sh, t).len() > 1 {
            42.0
        } else if !t.note.actions.is_empty() {
            34.0
        } else {
            0.0
        }
    });
    (W, TOP + h + 14.0 + btns)
}
pub fn draw(ui: &mut Ui) {
    let (st, c, a) = (ui.st, ui.c, ui.p.area());
    let Some(t) = &st.toast else { return };
    let n = &t.note;
    let (label, act) = whole(t);
    let s = ui.spot(a, &label, super::radius(st, &What::Note, (a.w, a.h)), act);
    s.take = super::bar::offered(st);
    s.alt = about(st, n, t.to == To::Flash).unwrap_or(Act::None);
    face(ui, t, rect(16.0, 16.0, 36.0, 36.0));
    ui.text(&n.app, rect(X, 13.0, WORDS - 58.0, 17.0), 11.5, 400, c.faint);
    ui.headline(if n.title.is_empty() { &n.app } else { &n.title }, n.source.as_deref(), rect(X, 31.0, WORDS, 20.0), 13.5);
    let btns = extra(ui.p.shared(), t);
    let reserve = if btns.len() > 1 {
        42.0
    } else if !n.actions.is_empty() {
        34.0
    } else {
        0.0
    };
    ui.p.text(&n.body, rect(X, TOP, WORDS, (a.h - TOP - 14.0 - reserve).max(0.0)), TextStyle { size: 12.5, weight: 400, align: Align::Left, color: c.dim, wrap: true });
    let mut right = a.w - 14.0;
    for (idx, (label, name, act, w)) in btns.into_iter().enumerate().rev() {
        let kind = if matches!(t.to, To::KettuRequest { .. }) && idx == 0 { Kind::Primary } else { Kind::Normal };
        ui.button(rect(right - w, a.h - 42.0, w, 28.0), None, &label, kind, act).label = name.into();
        right -= w + 8.0;
    }
    ui.icon_button(rect(a.w - 38.0, 8.0, 28.0, 28.0), g::CLOSE, tr("Dismiss"), Act::NoteDismiss(n.id));
    if let To::File(p) = &t.to {
        ui.icon_button(rect(a.w - 68.0, 8.0, 28.0, 28.0), g::FOLDER, tr("Show in folder"), Act::Reveal(p.clone()));
    }
}
