//! Start and search are one panel: typing turns the first into the second.
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::start::StartLayout;
use smooth_core::{rect, Rect};

const PAD: f32 = 18.0;
const COLS: usize = 6;
/// Height of one row of tiles. Width comes from the body, which is 640 minus the two side pads.
const TILE: f32 = 92.0;
/// The heading over the pinned tiles: title, "New folder", or the folder name box.
const HEADER: f32 = 40.0;
const BODY: f32 = 640.0 - PAD * 2.0;
pub const ROWS: usize = 7;
const ROW: f32 = 50.0;
/// The card next to the results: its picture, names and button, and a line for everything else that can be done.
const CARD: f32 = 198.0;
const LINE: f32 = 34.0;

/// The pinned apps from before folders existed, or else the taskbar's pins.
fn legacy_pinned(st: &State) -> Vec<String> {
    match &st.cfg.bar.start_pins {
        Some(p) => p.clone(),
        None => st.pins().to_vec(),
    }
}

/// The saved layout, or a plain row of pins when this is still an old profile.
pub fn layout(st: &State) -> StartLayout {
    match &st.cfg.bar.start_layout {
        Some(l) => l.normalized(),
        None => StartLayout::from_pins(&legacy_pinned(st)),
    }
}

/// Every pinned app in the order Start shows them: folders contribute their apps in place.
pub fn pinned(st: &State) -> Vec<String> {
    layout(st).flat_apps()
}

/// The cell of tile `i` in the body's content coordinates. One cell is one row tall,
/// so the cells leave no gaps for the pointer to fall through.
pub fn grid_rect(i: usize) -> Rect {
    let w = BODY / COLS as f32;
    rect((i % COLS) as f32 * w, HEADER + (i / COLS) as f32 * TILE, w, TILE)
}

/// The centre of the floating tile. Drop targets follow what the eye sees, not where the button
/// happens to have been pressed inside the original tile.
pub fn ghost_center(drag: &StartDrag) -> (f32, f32) {
    let w = BODY / COLS as f32 - 8.0;
    let h = TILE - 6.0;
    (drag.pointer.0 - drag.grip.0 + w / 2.0, drag.pointer.1 - drag.grip.1 + h / 2.0)
}

/// The middle of a tile is the "combine" area; the rims around it are for sorting.
fn combines_with(r: Rect, p: (f32, f32)) -> bool {
    let q = r.inset(4.0, 3.0);
    q.inset(q.w * 0.18, q.h * 0.16).contains(p.0, p.1)
}

/// Where a lifted tile would land for its centre at `p` (content coordinates). Returns the
/// destination slot, the folder it is over, or the top-level app it would combine with.
/// An app over a folder asks to go into it; an app over the middle of another pinned app asks
/// to make a folder of the two. The rims of a tile and folder tiles still ask for that slot.
pub fn drop_zone(st: &State, drag: &StartDrag, p: (f32, f32)) -> (usize, Option<String>, Option<usize>) {
    let layout = layout(st);
    let count = match st.start.folder.as_deref().and_then(|id| layout.folder(id)) {
        Some(folder) => folder.apps.len(),
        None => layout.items.len(),
    };
    if p.1 < HEADER {
        return (drag.from, None, None);
    }
    for j in 0..count {
        let r = grid_rect(j);
        if !r.contains(p.0, p.1) {
            continue;
        }
        if st.start.folder.is_none() {
            if let StartItem::App(_) = &drag.item {
                if let Some(fid) = layout.items.get(j).and_then(|s| s.strip_prefix("folder:")) {
                    return (drag.from, Some(fid.to_string()), None);
                }
                if let StartItem::App(dragged) = &drag.item {
                    if let Some(app) = layout.items.get(j).and_then(|s| s.strip_prefix("app:")) {
                        if app != dragged && combines_with(r, p) {
                            return (drag.from, None, Some(j));
                        }
                    }
                }
            }
        }
        return (j, None, None);
    }
    (drag.from, None, None)
}

/// The apps listed below the pins.
fn listed(st: &State) -> &[smooth_platform::apps::App] {
    if st.cfg.search.all_apps {
        &st.apps
    } else {
        &[]
    }
}
fn searching(st: &State) -> bool {
    !st.draft(Field::Search).trim().is_empty()
}

/// The tiles in the grid on screen: an open folder's apps, or the top-level pins and folders.
fn shown_count(st: &State) -> usize {
    let l = layout(st);
    match st.start.folder.as_deref().and_then(|id| l.folder(id)) {
        Some(folder) => folder.apps.len(),
        None => l.items.len(),
    }
}

/// The height of everything that scrolls under the search box.
fn content_height(st: &State) -> f32 {
    let rows = shown_count(st).div_ceil(COLS).max(1) as f32;
    let mut list = HEADER + rows * TILE;
    let open = st.start.folder.as_deref().is_some_and(|id| layout(st).folder(id).is_some());
    if !open {
        if recent(st) > 0 {
            list += 34.0 + recent(st).div_ceil(2) as f32 * 48.0;
        }
        if !listed(st).is_empty() {
            list += 34.0 + listed(st).len().div_ceil(COLS) as f32 * TILE;
        }
    }
    list
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    if searching(st) {
        let list = (st.results.len().min(ROWS) as f32 * ROW).max(CARD + 3.0 * LINE);
        // Enough for any of them, so that it stays as it is while going through the list.
        let list = st.results.iter().take(ROWS).map(|h| CARD + h.more.len() as f32 * LINE).fold(list, f32::max);
        return (800.0f32.min(ctx.w - 24.0), PAD + 48.0 + 12.0 + list + 12.0 + 20.0 + PAD);
    }
    // Pins (or one folder), recent files and the beginning of all apps: three rows at most on open.
    let open = st.start.folder.as_deref().and_then(|id| layout(st).folder(id).map(|f| f.apps.len()));
    let (tiles, extra) = match open {
        Some(n) => (n, 0.0),
        None => {
            let recent = if st.cfg.search.recent { st.recent.len().min(6).div_ceil(2) as f32 } else { 0.0 };
            let apps = if listed(st).is_empty() { 0.0 } else { 34.0 + 2.4 * TILE };
            (shown_count(st), if recent > 0.0 { 34.0 + recent * 48.0 } else { 0.0 } + apps)
        }
    };
    let rows = tiles.div_ceil(COLS).clamp(1, 3) as f32;
    let list = HEADER + rows * TILE + extra;
    (640.0, (PAD + 48.0 + 12.0 + list + 10.0 + 40.0 + PAD).min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let top = a.cut_top(48.0);
    ui.field(top, Field::Search, tr("Search apps, files and the web"), Some(g::SEARCH), 15.0);
    a.cut_top(12.0);
    if searching(st) {
        return results(ui, a);
    }
    let mut foot = a.cut_bottom(40.0);
    a.cut_bottom(10.0);
    ui.out.body = Some((a, content_height(st)));

    let me = foot.cut_left(260.0);
    let pic = rect(me.x, me.cy() - 15.0, 30.0, 30.0);
    ui.p.fill(pic, 15.0, c.accent);
    let name = if st.user.is_empty() { &st.cfg.general.name } else { &st.user };
    let initial: String = name.chars().next().unwrap_or('S').to_uppercase().collect();
    ui.center(&initial, pic, 13.5, 600, c.on_accent);
    ui.text(name, rect(pic.right() + 10.0, me.y, me.w - 40.0, me.h), 13.0, 600, c.text);
    ui.spot(me.inset(-4.0, 1.0), tr("Account settings"), 16.0, Act::Url("ms-settings:yourinfo".into()));
    for (gl, l, act) in [
        // Behind a menu, so that no single click turns the computer off.
        (g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power))),
        (g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
        (g::SETTINGS, tr("Windows settings"), Act::Url("ms-settings:".into())),
    ] {
        let b = foot.cut_right(40.0);
        ui.icon_button(b.center(36.0, 36.0), gl, l, act).tip = Some(l.into());
    }
}
fn recent(st: &State) -> usize {
    if st.cfg.search.recent {
        st.recent.len().min(6)
    } else {
        0
    }
}

fn app_icon(st: &State, id: &str) -> IconRef {
    let key = st.cfg.bar.icons.get(id).map_or(id, |s| s.as_str());
    IconRef::App(key.into())
}

fn tile(ui: &mut Ui, r: Rect, id: &str, drag: Option<String>, lifted: bool) {
    let name = ui.st.app_name(id);
    let q = r.inset(4.0, 3.0);
    // The tile is under the pointer; leave its old cell empty instead of painting a grey hole.
    if lifted {
        return;
    }
    // Keep the resting tile transparent: just the icon and caption sit on the panel.
    // Pointer feedback and drag/drop outlines are drawn by the shell instead of a permanent box.
    let s = ui.spot(q, &name, 16.0, Act::Launch(id.into()));
    s.alt = Act::Open(What::Menu(Menu::StartApp(id.into())));
    s.drag = drag;
    let key = ui.st.cfg.bar.icons.get(id).map_or(id, |s| s.as_str());
    ui.picture(&IconRef::App(key.into()), rect(q.cx() - 20.0, q.y + 11.0, 40.0, 40.0));
    ui.center(&name, rect(q.x + 4.0, q.bottom() - 27.0, q.w - 8.0, 20.0), 12.0, 400, ui.c.text);
}

fn folder_tile(ui: &mut Ui, r: Rect, folder: &smooth_core::start::StartFolder, drag: Option<String>, lifted: bool) {
    let c = ui.c;
    let q = r.inset(4.0, 3.0);
    if lifted {
        return;
    }
    // The icon cluster itself marks a folder. Its tinted card only appears while it is
    // being targeted or carried (see the drag overlays and ghost below).
    let s = ui.spot(q, &folder.name, 16.0, Act::StartFolder(Some(folder.id.clone())));
    s.drag = drag;
    // A folder is shown by what is inside: one or two large pictures, or up to four small ones.
    let apps: Vec<&String> = folder.apps.iter().take(4).collect();
    match apps.len() {
        0 => {
            ui.p.icon(g::FOLDER, rect(q.cx() - 18.0, q.y + 8.0, 36.0, 34.0), 30.0, c.accent.alpha(0.9));
        }
        1 => {
            let id = apps[0];
            ui.picture(&app_icon(ui.st, id), rect(q.cx() - 17.0, q.y + 7.0, 34.0, 34.0));
        }
        n => {
            let rows = n.div_ceil(2);
            let oy = q.y + 5.0 + (42.0 - rows as f32 * 23.0) / 2.0;
            for (k, id) in apps.iter().enumerate() {
                let col = k % 2;
                let row = k / 2;
                let cx = q.cx() + if col == 0 { -23.0 } else { 1.0 };
                ui.picture(&app_icon(ui.st, id), rect(cx, oy + row as f32 * 23.0, 22.0, 22.0));
            }
        }
    }
    ui.center(&folder.name, rect(q.x + 4.0, q.bottom() - 26.0, q.w - 8.0, 19.0), 12.0, 600, c.text);
}

/// The box and buttons that name a new folder or rename one. Same geometry for both views.
fn name_header(ui: &mut Ui, h: Rect) {
    let mut tail = h;
    let cancel = tail.cut_right(84.0).inset(0.0, 4.0);
    tail.cut_right(6.0);
    ui.button(cancel, None, tr("Cancel"), Kind::Quiet, Act::StartFolderCancel);
    let save = tail.cut_right(82.0).inset(0.0, 4.0);
    tail.cut_right(10.0);
    ui.button(save, Some(g::CHECK), tr("Save"), Kind::Primary, Act::StartFolderSave);
    let f = rect(h.x + 4.0, h.y + 4.0, tail.right() - h.x - 4.0, h.h - 8.0);
    ui.field(f, Field::FolderName, tr("Folder name"), Some(g::FOLDER), 13.5);
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let a = ui.p.area();
    let (ox, oy) = (a.x, a.y);
    let open = st.start.folder.clone().filter(|id| layout(st).folder(id).is_some());
    let l = layout(st);
    let editing = st.start.editing.clone();
    let drag = st.start.drag.clone();
    let header = rect(ox, oy, a.w, HEADER);

    // Heading: main pins or one open folder, then either its buttons or the name box.
    if editing.is_some() {
        name_header(ui, header);
    } else if let Some(id) = open.as_deref() {
        let folder = l.folder(id).unwrap();
        let back = rect(header.x, header.y + 4.0, 32.0, 32.0);
        ui.icon_button(back, g::LEFT, tr("Pinned"), Act::StartFolder(None));
        let mut tail = header;
        let acts = tail.cut_right(196.0);
        let ungroup = rect(acts.right() - 96.0, acts.y + 4.0, 96.0, 32.0);
        ui.button(ungroup, None, tr("Ungroup"), Kind::Quiet, Act::StartUngroup(id.to_string()));
        let rename = rect(ungroup.x - 86.0, acts.y + 4.0, 82.0, 32.0);
        ui.button(rename, None, tr("Rename"), Kind::Quiet, Act::StartFolderEdit(id.to_string()));
        ui.text(&folder.name, rect(header.x + 42.0, header.y, rename.x - header.x - 52.0, header.h), 14.5, 600, c.text);
    } else {
        ui.text(tr("Pinned"), rect(header.x + 6.0, header.y, header.w - 12.0, header.h), 13.0, 600, c.dim);
    }

    // The grid itself. Cells are explicit so the pointer hits the same ones while dragging.
    let count = match open.as_deref().and_then(|id| l.folder(id)) {
        Some(folder) => folder.apps.len(),
        None => l.items.len(),
    };
    for i in 0..count {
        let gr = grid_rect(i);
        let r = rect(ox + gr.x, oy + gr.y, gr.w, gr.h);
        let lifted = drag.as_ref().is_some_and(|d| d.from == i);
        if let Some(id) = open.as_deref() {
            let Some(folder) = l.folder(id) else { continue };
            let Some(app) = folder.apps.get(i) else { continue };
            tile(ui, r, app, Some(format!("start:folder:{i}")), lifted);
        } else if let Some(item) = l.items.get(i) {
            if let Some(id) = item.strip_prefix("app:") {
                tile(ui, r, id, Some(format!("start:top:{i}")), lifted);
            } else if let Some(fid) = item.strip_prefix("folder:") {
                if let Some(folder) = l.folder(fid) {
                    folder_tile(ui, r, folder, Some(format!("start:top:{i}")), lifted);
                }
            }
        }
    }

    if open.is_none() {
        let rows = count.div_ceil(COLS).max(1) as f32;
        let mut rest = rect(ox, oy + HEADER + rows * TILE, a.w, (a.h - HEADER - rows * TILE).max(0.0));
        if count == 0 {
            ui.text(tr("Right-click an app to pin it here"), rect(ox, oy + HEADER + 20.0, a.w, 22.0).inset(6.0, 0.0), 13.0, 400, c.faint);
        }
        if recent(st) > 0 {
            ui.text(tr("Recent"), rest.cut_top(34.0).inset(6.0, 0.0), 13.0, 600, c.dim);
            for row in st.recent[..recent(st)].chunks(2) {
                for ((name, path), mut r) in row.iter().zip(rest.cut_top(48.0).columns(2, 6.0)) {
                    r = r.inset(2.0, 2.0);
                    ui.spot(r, name, 12.0, Act::Url(path.clone())).alt = Act::Open(What::Menu(Menu::File(path.clone())));
                    r.cut_left(8.0);
                    ui.picture(&IconRef::File(path.clone()), r.cut_left(28.0).center(26.0, 26.0));
                    r.cut_left(10.0);
                    ui.text(name, r, 12.5, 400, c.text);
                }
            }
        }
        // The list takes a moment after the start.
        if !listed(st).is_empty() {
            ui.text(tr("All apps"), rest.cut_top(34.0).inset(6.0, 0.0), 13.0, 600, c.dim);
        }
        for row in listed(st).chunks(COLS) {
            for (app, r) in row.iter().zip(rest.cut_top(TILE).columns(COLS, 0.0)) {
                tile(ui, r, &app.id, None, false);
            }
        }
    } else if count == 0 {
        ui.empty(
            rect(ox, oy + HEADER + 22.0, a.w, 96.0),
            g::FOLDER,
            tr("This folder is empty"),
            tr("Drag apps here to add them"),
        );
    }

    // Lit drop target and a tile hanging under the pointer. Neither changes the saved layout.
    if let Some(d) = &drag {
        if let Some(fid) = d.over.as_deref() {
            if let Some(i) = l.items.iter().position(|s| s.strip_prefix("folder:") == Some(fid)) {
                let gr = grid_rect(i);
                let q = rect(ox + gr.x, oy + gr.y, gr.w, gr.h).inset(3.0, 2.0);
                ui.p.fill(q, 15.0, c.accent.alpha(0.16));
                ui.p.stroke(q, 15.0, 2.0, c.accent.alpha(0.95));
            }
        } else if let Some(target) = d.merge {
            // The app underneath is the one the new folder will be named and built around.
            let gr = grid_rect(target);
            let cell = rect(ox + gr.x, oy + gr.y, gr.w, gr.h);
            let q = cell.inset(3.0, 2.0);
            ui.p.fill(q, 15.0, c.accent.alpha(if c.dark { 0.22 } else { 0.16 }));
            ui.p.stroke(q, 15.0, 2.2, c.accent.alpha(0.98));
        } else if d.to != d.from {
            let gr = grid_rect(d.to);
            let q = rect(ox + gr.x, oy + gr.y, gr.w, gr.h).inset(4.0, 3.0);
            ui.p.fill(q, 14.0, c.accent.alpha(0.14));
            ui.p.stroke(q, 14.0, 1.6, c.accent.alpha(0.82));
        }
        ghost(ui, d);
        // Keep the "combine here" badge above the floating tile: it sits where the pointer
        // often covers the target's upper-right corner.
        if let Some(target) = d.merge {
            let gr = grid_rect(target);
            let q = rect(ox + gr.x, oy + gr.y, gr.w, gr.h).inset(3.0, 2.0);
            let badge = rect(q.right() - 30.0, q.y + 5.0, 25.0, 25.0);
            ui.p.fill(badge, 8.0, c.accent);
            ui.p.icon(g::FOLDER, badge, 16.0, c.on_accent);
        }
    }
}

fn ghost(ui: &mut Ui, d: &StartDrag) {
    let c = ui.c;
    let w = BODY / COLS as f32 - 8.0;
    let h = TILE - 6.0;
    let q = rect(d.pointer.0 - d.grip.0, d.pointer.1 - d.grip.1, w, h);
    ui.p.fill(rect(q.x + 2.0, q.y + 6.0, q.w, q.h), 16.0, smooth_core::color::rgb(0x000000).alpha(if c.dark { 0.30 } else { 0.12 }));
    ui.p.fill(q, 15.0, c.solid.alpha(0.97));
    ui.p.stroke(q, 15.0, 1.6, c.accent.alpha(0.88));
    match &d.item {
        StartItem::App(id) => {
            let key = ui.st.cfg.bar.icons.get(id).map_or(id.as_str(), |s| s.as_str());
            ui.picture(&IconRef::App(key.into()), rect(q.cx() - 20.0, q.y + 11.0, 40.0, 40.0));
            ui.center(&d.label, rect(q.x + 4.0, q.bottom() - 27.0, q.w - 8.0, 20.0), 12.0, 400, c.text);
        }
        StartItem::Folder(_) => {
            ui.p.icon(g::FOLDER, rect(q.cx() - 18.0, q.y + 9.0, 36.0, 34.0), 30.0, c.accent);
            ui.center(&d.label, rect(q.x + 4.0, q.bottom() - 27.0, q.w - 8.0, 20.0), 12.0, 600, c.text);
        }
    }
}

fn results(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut foot = a.cut_bottom(20.0);
    for (key, what) in [("Enter", tr("Open")), ("Ctrl + Enter", tr("As administrator")), ("↑ ↓", tr("Choose")), ("Esc", tr("Close"))] {
        let w = ui.p.measure(key, 11.0, 600) + 12.0;
        let k = foot.cut_left(w);
        ui.p.fill(k, 6.0, c.track);
        ui.center(key, k, 11.0, 600, c.dim);
        foot.cut_left(7.0);
        let w = ui.p.measure(what, 11.5, 400) + 18.0;
        ui.text(what, foot.cut_left(w), 11.5, 400, c.faint);
    }
    a.cut_bottom(12.0);
    let mut side = a.cut_right(a.w * 0.4);
    a.cut_right(14.0);
    if st.results.is_empty() {
        ui.empty(a, g::SEARCH, tr("Nothing found"), st.draft(Field::Search));
        return;
    }
    for (i, h) in st.results.iter().take(ROWS).enumerate() {
        let r = a.cut_top(ROW);
        let q = r.inset(0.0, 1.5);
        if i == st.selected {
            ui.out.ring = Some((q, 13.0));
        }
        let s = ui.spot(q, &format!("{}. {}", h.title, h.kind), 13.0, Act::Result(i));
        s.role = Role::Radio(i == st.selected);
        s.alt = match (&h.act, &h.icon) {
            (Act::Launch(id), _) => Act::Open(What::Menu(Menu::StartApp(id.clone()))),
            (_, IconRef::File(p)) => Act::Open(What::Menu(Menu::File(p.clone()))),
            _ => Act::None,
        };
        let mut r = q.inset(10.0, 0.0);
        ui.picture(&h.icon, r.cut_left(30.0).center(28.0, 28.0));
        r.cut_left(12.0);
        let w = ui.p.measure(h.kind, 11.5, 400) + 4.0;
        ui.right(h.kind, r.cut_right(w), 11.5, 400, c.faint);
        r.cut_right(8.0);
        if h.sub.is_empty() {
            ui.text(&h.title, r, 13.5, 600, c.text);
        } else {
            ui.text(&h.title, rect(r.x, r.y + 5.0, r.w, 20.0), 13.5, 600, c.text);
            ui.text(&h.sub, rect(r.x, r.y + 24.0, r.w, 17.0), 11.5, 400, c.dim);
        }
    }
    let Some(h) = st.results.get(st.selected) else { return };
    ui.card(side);
    side = side.inset(14.0, 16.0);
    let file = matches!(h.icon, IconRef::File(_));
    let pic = side.cut_top(if file { 76.0 } else { 62.0 });
    match &h.icon {
        IconRef::File(p) => ui.picture(&IconRef::File(format!("preview:{p}")), pic.center(110.0, 72.0)),
        i => ui.picture(i, pic.center(58.0, 58.0)),
    }
    side.cut_top(10.0);
    ui.center(&h.title, side.cut_top(24.0), 16.0, 600, c.text);
    ui.center(if h.sub.is_empty() { h.kind } else { &h.sub }, side.cut_top(20.0), 12.0, 400, c.dim);
    side.cut_top(12.0);
    ui.button(side.cut_top(36.0), None, tr("Open"), Kind::Primary, Act::Result(st.selected));
    for (gl, l, act) in &h.more {
        if side.h < LINE {
            break;
        }
        side.cut_top(2.0);
        let mut r = side.cut_top(32.0);
        let bad = *gl == g::DELETE;
        ui.spot(r, l, 10.0, act.clone());
        r.cut_left(10.0);
        ui.p.icon(*gl, r.cut_left(18.0), 14.0, if bad { c.bad } else { c.dim });
        r.cut_left(10.0);
        ui.text(l, r, 13.0, 400, if bad { c.bad } else { c.text });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::start::StartLayout;

    fn demo_with_folder() -> (State, String, String, String) {
        let mut st = crate::render::demo(true, None, None);
        let a = st.apps[0].id.clone();
        let b = st.apps[1].id.clone();
        let c = st.apps[2].id.clone();
        let mut l = StartLayout::from_pins(&[a.clone(), b.clone(), c.clone()]);
        let fid = l.add_folder("Work");
        assert!(l.move_app_to_folder(&b, &fid));
        st.cfg.bar.start_layout = Some(l);
        (st, a, b, c)
    }

    #[test]
    fn dropping_an_app_on_a_folder_targets_that_folder_and_other_tiles_target_their_slot() {
        let (mut st, a, b, c) = demo_with_folder();
        st.start.folder = None;
        let items = &st.cfg.bar.start_layout.as_ref().unwrap().items;
        assert_eq!(items, &[format!("app:{a}"), format!("app:{c}"), "folder:f1".into()]);
        let c_pos = items.iter().position(|i| *i == format!("app:{c}")).unwrap();
        let folder_pos = items.iter().position(|i| i.starts_with("folder:")).unwrap();
        let drag_c = StartDrag { item: StartItem::App(c.clone()), from: c_pos, to: c_pos, over: None, merge: None, pointer: (0.0, 0.0), grip: (0.0, 0.0), origin: (0.0, 0.0), label: c.clone() };
        let at = grid_rect(folder_pos);
        assert_eq!(drop_zone(&st, &drag_c, (at.cx(), at.cy())), (c_pos, Some("f1".into()), None));
        let at = grid_rect(0);
        // The middle of another pinned app combines the two; its outer rim still sorts.
        assert_eq!(drop_zone(&st, &drag_c, (at.cx(), at.cy())), (c_pos, None, Some(0)));
        assert_eq!(drop_zone(&st, &drag_c, (at.x + 6.0, at.cy())), (0, None, None));
        assert_eq!(drop_zone(&st, &drag_c, (at.cx(), at.bottom() - 5.0)), (0, None, None));
        // Hovering the dragged tile itself is not a merge.
        let own = grid_rect(c_pos);
        assert_eq!(drop_zone(&st, &drag_c, (own.cx(), own.cy())), (c_pos, None, None));
        // Outside the grid lets go where it started.
        assert_eq!(drop_zone(&st, &drag_c, (10.0, 2.0)), (c_pos, None, None));
        assert_eq!(drop_zone(&st, &drag_c, (590.0, 500.0)), (c_pos, None, None));
        let _ = (&a, &b);
    }

    #[test]
    fn dropping_on_a_folder_never_nests_a_folder_and_open_folders_only_reorder() {
        let (mut st, _a, b, _c) = demo_with_folder();
        st.start.folder = None;
        let fid = st.cfg.bar.start_layout.as_ref().unwrap().folders[0].id.clone();
        let folder = StartItem::Folder(fid.clone());
        let drag_folder = StartDrag { item: folder, from: 0, to: 0, over: None, merge: None, pointer: (0.0, 0.0), grip: (0.0, 0.0), origin: (0.0, 0.0), label: "Work".into() };
        let at = grid_rect(1);
        assert_eq!(drop_zone(&st, &drag_folder, (at.cx(), at.cy())), (1, None, None));

        st.start.folder = Some(fid);
        let at = grid_rect(1); // the folder cell in the top grid is not part of an open folder's grid
        let drag_app = StartDrag { item: StartItem::App(b), from: 0, to: 0, over: None, merge: None, pointer: (0.0, 0.0), grip: (0.0, 0.0), origin: (0.0, 0.0), label: String::new() };
        assert_eq!(drop_zone(&st, &drag_app, (at.cx(), at.cy())), (0, None, None));
    }

    #[test]
    fn dropping_follows_the_middle_of_the_floating_tile_not_the_original_grip() {
        let (mut st, a, _b, c) = demo_with_folder();
        st.start.folder = None;
        let from = crate::views::start::layout(&st).items.iter().position(|i| i == &format!("app:{c}")).unwrap();
        // A press near the bottom-right corner leaves the pointer off-centre from the ghost.
        let mut drag = StartDrag {
            item: StartItem::App(c), from, to: from, over: None, merge: None,
            pointer: (0.0, 0.0), grip: (80.0, 74.0), origin: (0.0, 0.0), label: String::new(),
        };
        let source = grid_rect(from);
        drag.pointer = (source.x + 4.0 + drag.grip.0, source.y + 3.0 + drag.grip.1);
        let centre = ghost_center(&drag);
        assert!((centre.0 - source.cx()).abs() < 0.01 && (centre.1 - source.cy()).abs() < 0.01);
        let target = grid_rect(0);
        // Put the ghost centre on the target while the pointer itself is well to its lower right.
        let (w, h) = (source.w - 8.0, TILE - 6.0);
        drag.pointer = (target.cx() + drag.grip.0 - w / 2.0, target.cy() + drag.grip.1 - h / 2.0);
        let centre = ghost_center(&drag);
        assert!((centre.0 - target.cx()).abs() < 0.01 && (centre.1 - target.cy()).abs() < 0.01);
        // The pointer is on the rim, but the floating tile shown to the user is centred on target.
        assert!(!combines_with(target, drag.pointer));
        assert!(combines_with(target, centre));
        assert_eq!(drop_zone(&st, &drag, centre), (from, None, Some(0)));
        let _ = a;
    }
}
