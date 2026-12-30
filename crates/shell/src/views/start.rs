//! Start and search are one panel: typing turns the first into the second.
use crate::state::*;
use crate::ui::*;
use smooth_core::color::{rgb, Color};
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
/// The opened folder is a floating sheet over the dimmed pinned grid. These are the sheet's
/// measurements in the body's content coordinates: header, rows of apps, bottom breathing room.
const FOLDER_W: f32 = 584.0;
const FOLDER_R: f32 = 30.0;
const FOLDER_HEAD: f32 = 116.0;
const FOLDER_FOOT: f32 = 18.0;
/// The height around which the folder is centred. The usual Start body is this tall; smaller
/// panels grow to fit the folder rather than shrinking the folder to fit them.
const FOCUS_H: f32 = 468.0;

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

fn folder_rows(count: usize) -> f32 {
    // One through three rows still sit centred in the usual Start footprint. Larger folders
    // keep every row: the panel grows a little and the body scrolls if the screen is short.
    count.div_ceil(COLS).max(1) as f32
}

/// The floating sheet for a folder with `count` apps, in content coordinates.
pub fn folder_card(count: usize) -> Rect {
    let h = FOLDER_HEAD + folder_rows(count) * TILE + FOLDER_FOOT;
    let y = ((FOCUS_H - h) / 2.0).max(10.0);
    rect((BODY - FOLDER_W) / 2.0, y, FOLDER_W, h)
}

/// Cell `i` inside an already positioned folder sheet. Cells tile the grid without gaps.
pub(crate) fn folder_cell(card: Rect, i: usize) -> Rect {
    let w = card.w / COLS as f32;
    rect(card.x + (i % COLS) as f32 * w, card.y + FOLDER_HEAD + (i / COLS) as f32 * TILE, w, TILE)
}

fn tile_width(open: bool) -> f32 {
    if open { FOLDER_W / COLS as f32 - 8.0 } else { BODY / COLS as f32 - 8.0 }
}

/// The centre of the floating tile. Drop targets follow what the eye sees, not where the button
/// happens to have been pressed inside the original tile.
pub fn ghost_center(drag: &StartDrag, open: bool) -> (f32, f32) {
    let w = tile_width(open);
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
    if st.start.folder.is_some() {
        let card = folder_card(count);
        for j in 0..count {
            if folder_cell(card, j).contains(p.0, p.1) {
                return (j, None, None);
            }
        }
        return (drag.from, None, None);
    }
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
    let open = st.start.folder.as_deref().is_some_and(|id| layout(st).folder(id).is_some());
    if open {
        return folder_card(shown_count(st)).bottom() + 24.0;
    }
    let rows = shown_count(st).div_ceil(COLS).max(1) as f32;
    let mut list = HEADER + rows * TILE;
    if recent(st) > 0 {
        list += 34.0 + recent(st).div_ceil(2) as f32 * 48.0;
    }
    if !listed(st).is_empty() {
        list += 34.0 + listed(st).len().div_ceil(COLS) as f32 * TILE;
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
    // Pins, recent files and the beginning of all apps: three rows at most on open.
    let open_count = st.start.folder.as_deref().and_then(|id| layout(st).folder(id).map(|f| f.apps.len()));
    // The ordinary surface is always measured from the top-level grid. When a folder is
    // open, its own sheet below decides whether the panel has to grow; the number of apps
    // inside that folder must not inflate the recent/all-apps estimate of the parent.
    let tiles = layout(st).items.len();
    let recent = if st.cfg.search.recent { st.recent.len().min(6).div_ceil(2) as f32 } else { 0.0 };
    let apps = if listed(st).is_empty() { 0.0 } else { 34.0 + 2.4 * TILE };
    let extra = if recent > 0.0 { 34.0 + recent * 48.0 } else { 0.0 } + apps;
    let rows = tiles.div_ceil(COLS).clamp(1, 3) as f32;
    let list = HEADER + rows * TILE + extra;
    let usual = PAD + 48.0 + 12.0 + list + 10.0 + 40.0 + PAD;
    // An opened folder keeps at least the height of the ordinary Start surface, so opening it
    // never makes the panel snap shut. Its sheet floats in the same glass rather than replacing it.
    let with_sheet = open_count.map(|n| PAD + 48.0 + 12.0 + folder_card(n).bottom() + 24.0 + 10.0 + 40.0 + PAD);
    (640.0, with_sheet.map_or(usual, |h| usual.max(h)).min(ctx.h - 24.0))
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

fn tile(ui: &mut Ui, r: Rect, id: &str, drag: Option<String>, lifted: bool, live: bool, glass: bool) {
    let name = ui.st.app_name(id);
    let q = r.inset(4.0, 3.0);
    // The tile is under the pointer; leave its old cell empty instead of painting a grey hole.
    if lifted {
        return;
    }
    // On the folder sheet each app rests on its own small pane of glass. The main grid keeps
    // its transparent icons, so a folder feels like a place you stepped into.
    if glass {
        ui.p.fill(q, 16.0, ui.c.card);
        ui.p.stroke(q, 16.0, 1.0, if ui.c.dark { smooth_core::color::Color::WHITE.alpha(0.085) } else { smooth_core::color::Color::WHITE.alpha(0.72) });
    }
    // Keep the resting tile transparent: just the icon and caption sit on the panel.
    // Pointer feedback and drag/drop outlines are drawn by the shell instead of a permanent box.
    if live {
        let s = ui.spot(q, &name, 16.0, Act::Launch(id.into()));
        s.alt = Act::Open(What::Menu(Menu::StartApp(id.into())));
        s.drag = drag;
    }
    let key = ui.st.cfg.bar.icons.get(id).map_or(id, |s| s.as_str());
    ui.picture(&IconRef::App(key.into()), rect(q.cx() - 20.0, q.y + 11.0, 40.0, 40.0));
    ui.center(&name, rect(q.x + 4.0, q.bottom() - 27.0, q.w - 8.0, 20.0), 12.0, 400, ui.c.text);
}

fn folder_tile(ui: &mut Ui, r: Rect, folder: &smooth_core::start::StartFolder, drag: Option<String>, lifted: bool, live: bool) {
    let c = ui.c;
    let q = r.inset(4.0, 3.0);
    if lifted {
        return;
    }
    // The icon cluster itself marks a folder. Its tinted card only appears while it is
    // being targeted or carried (see the drag overlays and ghost below).
    if live {
        let s = ui.spot(q, &folder.name, 16.0, Act::StartFolder(Some(folder.id.clone())));
        s.drag = drag;
    }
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

/// One floating glass sheet: a tinted theme gradient, a light falling from above and a soft
/// shadow underneath. Layers are kept subtle so the pinned grid still reads behind the scrim.
fn folder_sheet(ui: &mut Ui, card: Rect) {
    let c = ui.c;
    let (h, _, _) = c.accent.hsl();
    let (top, bottom) = if c.dark {
        (Color::from_hsl(h, 0.40, 0.25).alpha(0.975), Color::from_hsl(h, 0.46, 0.105).alpha(0.98))
    } else {
        (Color::from_hsl(h, 0.58, 0.975).alpha(0.985), Color::from_hsl(h, 0.45, 0.885).alpha(0.99))
    };
    let shade = if c.dark { 1.0 } else { 0.42 };
    for (spread, drop, alpha) in [(20.0, 18.0, 0.022), (16.0, 15.0, 0.027), (12.0, 12.0, 0.033), (8.0, 9.0, 0.043), (4.0, 6.0, 0.058), (1.0, 3.0, 0.075)] {
        let s = rect(card.x - spread, card.y + drop - spread, card.w + spread * 2.0, card.h + spread * 2.0);
        ui.p.fill(s, FOLDER_R + spread, rgb(0x000000).alpha(alpha * shade));
    }
    ui.p.fill_gradient(card, FOLDER_R, &[(0.0, top), (1.0, bottom)], false);
    ui.p.fill_gradient(
        card,
        FOLDER_R,
        &[(0.0, Color::WHITE.alpha(if c.dark { 0.085 } else { 0.24 })), (0.40, Color::WHITE.alpha(0.0))],
        false,
    );
    ui.p.stroke(card, FOLDER_R, 1.2, Color::WHITE.alpha(if c.dark { 0.19 } else { 0.80 }));
}

/// An opened folder floats above its dimmed parent grid instead of replacing it. Keeping the
/// ordinary panel's footprint and fading the old grid turns the jump into a change of focus.
fn folder_body(ui: &mut Ui, a: Rect, l: &StartLayout, id: &str, drag: &Option<StartDrag>) {
    let Some(folder) = l.folder(id) else { return };
    let c = ui.c;
    let (ox, oy) = (a.x, a.y);

    // The pinned grid is scenery while the sheet is open: paint it, but register no hit targets.
    for (i, item) in l.items.iter().enumerate() {
        let gr = grid_rect(i);
        let r = rect(ox + gr.x, oy + gr.y, gr.w, gr.h);
        if let Some(app) = item.strip_prefix("app:") {
            tile(ui, r, app, None, false, false, false);
        } else if let Some(fid) = item.strip_prefix("folder:") {
            if let Some(f) = l.folder(fid) {
                folder_tile(ui, r, f, None, false, false);
            }
        }
    }
    // The scrim covers the whole scrolling viewport, not just the content, and is more
    // translucent at the top where the parent grid sits. It keeps the context visible as
    // silhouettes without letting it compete with the foreground.
    let view = ui.out.body.map(|(r, _)| r).unwrap_or(a);
    ui.p.fill_gradient(
        view,
        20.0,
        &[
            (0.0, c.solid.alpha(if c.dark { 0.80 } else { 0.78 })),
            (0.46, c.solid.alpha(if c.dark { 0.905 } else { 0.89 })),
            (1.0, c.solid.alpha(if c.dark { 0.94 } else { 0.92 })),
        ],
        false,
    );

    let count = folder.apps.len();
    let rel = folder_card(count);
    let card = rect(ox + rel.x, oy + rel.y, rel.w, rel.h);
    folder_sheet(ui, card);

    let badge = rect(card.x + 24.0, card.y + 20.0, 56.0, 56.0);
    ui.p.fill(rect(badge.x, badge.y + 3.0, badge.w, badge.h), 18.0, rgb(0x000000).alpha(if c.dark { 0.22 } else { 0.11 }));
    let b_top = c.accent.mix(Color::WHITE, if c.dark { 0.16 } else { 0.08 });
    let b_bottom = c.accent.mix(Color::BLACK, if c.dark { 0.12 } else { 0.05 });
    ui.p.fill_gradient(badge, 18.0, &[(0.0, b_top), (1.0, b_bottom)], false);
    ui.p.icon(g::FOLDER, rect(badge.cx() - 17.0, badge.cy() - 16.0, 34.0, 32.0), 30.0, c.on_accent);

    let editing = ui.st.start.editing.is_some();
    let title_x = card.x + 96.0;
    let action_y = card.y + 33.0;
    if editing {
        name_header(ui, rect(title_x, card.y + 14.0, card.right() - 22.0 - title_x, 40.0));
    } else {
        let mut ax = card.right() - 22.0;
        let close = rect(ax - 32.0, action_y, 32.0, 30.0);
        ui.p.fill(close, 15.0, c.track);
        ui.icon_button(close, g::CLOSE, tr("Close"), Act::StartFolder(None)).tip = Some(tr("Close").into());
        ax = close.x - 8.0;
        let uw = (ui.p.measure(tr("Ungroup"), 13.0, 600) + 22.0).max(70.0);
        let ungroup = rect(ax - uw, action_y, uw, 30.0);
        ui.button(ungroup, None, tr("Ungroup"), Kind::Normal, Act::StartUngroup(id.to_string()));
        ax = ungroup.x - 6.0;
        let rw = (ui.p.measure(tr("Rename"), 13.0, 600) + 36.0).max(72.0);
        let rename = rect(ax - rw, action_y, rw, 30.0);
        ui.button(rename, Some(g::EDIT), tr("Rename"), Kind::Normal, Act::StartFolderEdit(id.to_string()));
        ui.text(&folder.name, rect(title_x, card.y + 20.0, rename.x - title_x - 10.0, 27.0), 21.0, 600, c.text);
        let count_text = format!("{count}  ·  {}", tr("Apps"));
        ui.text(&count_text, rect(title_x, card.y + 50.0, rename.x - title_x - 10.0, 18.0), 12.0, 500, c.dim);
    }
    let rule = if c.dark { Color::WHITE.alpha(0.11) } else { Color::BLACK.alpha(0.085) };
    ui.p.fill(rect(card.x + 24.0, card.y + FOLDER_HEAD - 18.0, card.w - 48.0, 1.0), 0.0, rule);

    if count == 0 {
        let zone = rect(card.x + 24.0, card.y + FOLDER_HEAD - 2.0, card.w - 48.0, TILE - 4.0);
        ui.p.fill(zone, 20.0, if c.dark { Color::WHITE.alpha(0.035) } else { Color::WHITE.alpha(0.30) });
        ui.p.stroke(zone, 20.0, 1.0, if c.dark { Color::WHITE.alpha(0.10) } else { Color::WHITE.alpha(0.62) });
        ui.empty(rect(zone.x, zone.y + 4.0, zone.w, TILE - 12.0), g::FOLDER, tr("This folder is empty"), tr("Drag apps here to add them"));
    }
    for (i, app) in folder.apps.iter().enumerate() {
        let cr = folder_cell(rel, i);
        let r = rect(ox + cr.x, oy + cr.y, cr.w, cr.h);
        let lifted = drag.as_ref().is_some_and(|d| d.from == i);
        tile(ui, r, app, Some(format!("start:folder:{i}")), lifted, true, true);
    }

    if let Some(d) = drag {
        if d.to != d.from && d.to < count {
            let cr = folder_cell(rel, d.to);
            let r = rect(ox + cr.x, oy + cr.y, cr.w, cr.h);
            let q = r.inset(4.0, 3.0);
            ui.p.fill(q, 16.0, c.accent.alpha(if c.dark { 0.24 } else { 0.16 }));
            ui.p.stroke(q, 16.0, 1.8, c.accent.alpha(0.95));
        }
        ghost(ui, d);
    }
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

    if let Some(id) = open.as_deref() {
        folder_body(ui, a, &l, id, &drag);
        return;
    }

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
            tile(ui, r, app, Some(format!("start:folder:{i}")), lifted, true, false);
        } else if let Some(item) = l.items.get(i) {
            if let Some(id) = item.strip_prefix("app:") {
                tile(ui, r, id, Some(format!("start:top:{i}")), lifted, true, false);
            } else if let Some(fid) = item.strip_prefix("folder:") {
                if let Some(folder) = l.folder(fid) {
                    folder_tile(ui, r, folder, Some(format!("start:top:{i}")), lifted, true);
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
                tile(ui, r, &app.id, None, false, true, false);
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
    let open = ui.st.start.folder.as_deref().is_some_and(|id| layout(ui.st).folder(id).is_some());
    let w = tile_width(open);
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
        let (mut st, _a, b, c) = demo_with_folder();
        st.start.folder = None;
        let fid = st.cfg.bar.start_layout.as_ref().unwrap().folders[0].id.clone();
        let folder = StartItem::Folder(fid.clone());
        let drag_folder = StartDrag { item: folder, from: 0, to: 0, over: None, merge: None, pointer: (0.0, 0.0), grip: (0.0, 0.0), origin: (0.0, 0.0), label: "Work".into() };
        let at = grid_rect(1);
        assert_eq!(drop_zone(&st, &drag_folder, (at.cx(), at.cy())), (1, None, None));

        st.cfg.bar.start_layout.as_mut().unwrap().move_app_to_folder(&c, &fid);
        st.start.folder = Some(fid.clone());
        let drag_app = StartDrag { item: StartItem::App(b), from: 0, to: 0, over: None, merge: None, pointer: (0.0, 0.0), grip: (0.0, 0.0), origin: (0.0, 0.0), label: String::new() };
        assert_eq!(drop_zone(&st, &drag_app, (at.cx(), at.cy())), (0, None, None));
        // The open folder is its own floating grid: dropping on its second tile reorders there.
        let count = layout(&st).folder(&fid).unwrap().apps.len();
        assert_eq!(count, 2);
        let card = folder_card(count);
        let target = folder_cell(card, 1);
        assert_eq!(drop_zone(&st, &drag_app, (target.cx(), target.cy())), (1, None, None));
        // The old top-level cell is outside the floating card and does not collide with it.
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
        let centre = ghost_center(&drag, false);
        assert!((centre.0 - source.cx()).abs() < 0.01 && (centre.1 - source.cy()).abs() < 0.01);
        let target = grid_rect(0);
        // Put the ghost centre on the target while the pointer itself is well to its lower right.
        let (w, h) = (source.w - 8.0, TILE - 6.0);
        drag.pointer = (target.cx() + drag.grip.0 - w / 2.0, target.cy() + drag.grip.1 - h / 2.0);
        let centre = ghost_center(&drag, false);
        assert!((centre.0 - target.cx()).abs() < 0.01 && (centre.1 - target.cy()).abs() < 0.01);
        // The pointer is on the rim, but the floating tile shown to the user is centred on target.
        assert!(!combines_with(target, drag.pointer));
        assert!(combines_with(target, centre));
        assert_eq!(drop_zone(&st, &drag, centre), (from, None, Some(0)));
        let _ = a;
    }

    #[test]
    fn opened_folder_uses_the_narrower_floating_tile_for_drag_geometry() {
        let (mut st, _a, b, c) = demo_with_folder();
        let fid = st.cfg.bar.start_layout.as_ref().unwrap().folders[0].id.clone();
        st.cfg.bar.start_layout.as_mut().unwrap().move_app_to_folder(&c, &fid);
        st.start.folder = Some(fid);
        let card = folder_card(2);
        let source = folder_cell(card, 1);
        let mut drag = StartDrag {
            item: StartItem::App(c), from: 1, to: 1, over: None, merge: None,
            pointer: (0.0, 0.0), grip: (source.w - 12.0, TILE - 6.0), origin: (0.0, 0.0),
            label: String::new(),
        };
        drag.pointer = (source.x + 4.0 + drag.grip.0, source.y + 3.0 + drag.grip.1);
        let home = ghost_center(&drag, true);
        assert!((home.0 - source.cx()).abs() < 0.01 && (home.1 - source.cy()).abs() < 0.01);
        let target = folder_cell(card, 0);
        let (w, h) = (source.w - 8.0, TILE - 6.0);
        drag.pointer = (target.cx() + drag.grip.0 - w / 2.0, target.cy() + drag.grip.1 - h / 2.0);
        let centre = ghost_center(&drag, true);
        assert!((centre.0 - target.cx()).abs() < 0.01 && (centre.1 - target.cy()).abs() < 0.01);
        // Using the wider top-level tile would misplace the drop target by several pixels.
        let wrong = ghost_center(&drag, false);
        assert!((wrong.0 - target.cx()).abs() > 1.0);
        assert_eq!(drop_zone(&st, &drag, centre), (0, None, None));
        let _ = b;
    }
}
