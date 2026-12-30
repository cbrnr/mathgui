//! The worksheet: pages with math, text and picture regions on it, typeset, edited
//! graphically or as text, and their results, computed on a worker thread ([`Calculator`]).
//!
//! A region is shown typeset through the layout crate: a formula with its result after it
//! (its number before the unit a formula asks for, `v = 50 km/h`), a text region formatted
//! from its Markdown. A formula in graphical mode is edited as it is
//! shown, with the structural editor ([`Editor`]): a caret in its tree of fractions,
//! scripts and roots. A formula in text mode and a text region show their text while they
//! have the keyboard, to edit. ⌘E switches the formula edited between the modes; new ones
//! start in the mode the settings give. In the frame of a formula edited is only what was
//! typed, so no computed number looks like a typed one: its result is beside the frame (see
//! [`live`]), an error below it.
//!
//! A click on the page's empty space puts the insertion point there, a blinking caret as tall as a
//! line of text, where what is typed begins; typing starts a math region at it, and `"` a text
//! region. A click in a region puts the caret there. Return ends a region and puts the insertion
//! point below it, past any region in the way; at the insertion point, Return, Backspace and Delete
//! insert and remove space (see [`space`]). Shift+Return breaks a text region's line, and in a
//! formula is Return too. Esc ends any region and selects it (see [`selection`]). A region left
//! empty is removed. Dragging a region by its edge moves it, from one place on the grid to the
//! next, and the others selected with it. A formula's or text's place is where its baseline begins,
//! typeset or edited; a picture's is its left top corner. Every change can be undone.
//!
//! A plot is edited in a panel below it (see [`plots`]).
//!
//! A picture comes from Insert → Picture…, a file dropped on the page or a picture pasted; it goes
//! at the insertion point (a file dropped where it is dropped), at most as wide as the page. A
//! click anywhere on it selects it, a drag moves it, and dragging its corner scales it, keeping its
//! proportions.

mod aids;
mod align;
mod clipboard;
pub mod export;
mod headers;
mod live;
mod pages;
mod plots;
mod selection;
mod space;

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::text_edit::TextEditState;
use eframe::egui::text_selection::visuals::paint_text_cursor;
use eframe::egui::{
    self, Color32, CursorIcon, Event, FontId, Id, Key, Pos2, Rect, Sense, Stroke, StrokeKind,
    TextEdit, Ui, Vec2, pos2, vec2,
};
use mathgui_core::editor::Editor;
use mathgui_core::history::History;
use mathgui_core::look::{DecimalMark, Look, Notation, Powers, ResultFormat, Rounding};
use mathgui_core::mcdx::Measured;
use mathgui_core::pages::MARGIN_Y;
use mathgui_core::parse::{parse, parse_graph};
use mathgui_core::parts::{self, Levels};
use mathgui_core::plot::{COLORS, Field, Traced};
use mathgui_core::print::tidy;
use mathgui_core::reference::Physical;
use mathgui_core::rows::{Caret, Node, Row};
use mathgui_core::typeset::ImaginaryUnit;
use mathgui_core::worksheet::{Content, Highlight, Outcome, Picture, Region, Worksheet};
use mathgui_core::{commands, markdown, marks, typeset};
use mathgui_layout::{
    Fonts, Formula, Graphic, Ink, Item, Text, layout, layout_as, layout_plot, layout_text,
    layout_unit, layout_with_insets,
};

use crate::calc::Calculator;
use crate::dead_keys;
use crate::document;
use crate::menu::ContextMenu;
use crate::settings::FormulaMode;
use crate::ui::fonts::face_family;
use crate::ui::palette::{Insert, Target};
use crate::ui::picture::{self, Pictures};
use crate::ui::theme;

use selection::{Dragging, Marquee, arrow_steps};

/// The smallest size of a plot, in points.
const LEAST_PLOT: Vec2 = vec2(96.0, 80.0);

/// The size of formulas and text at 100 %, in points.
pub const FONT_SIZE: f32 = 15.0;

/// The grid regions snap to, in points.
pub const GRID: f32 = 8.0;

/// A line of the page: the space a key press inserts or removes.
const LINE: f32 = 3.0 * GRID;

/// The least distance between the grid's lines on the screen, in points.
const GRID_SPACING: f32 = 6.0;

/// The zoom factors View → Zoom In and Zoom Out step through.
pub const ZOOMS: [f32; 11] = [0.5, 0.67, 0.75, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 3.0];

/// The room around the pages, in points.
const MARGIN: f32 = 32.0;

/// How long a calculation goes on before the results it will replace are dimmed, in seconds.
const DIM_AFTER: f64 = 0.15;

/// The edge around a region's text where a drag moves the region, in points at 100 %.
const EDGE: f32 = 4.0;

/// The radius of the corners of the outline there, in points at 100 %.
const ROUNDED: f32 = 3.0;

/// The least width of a region's text, so that an empty one can be clicked, at 100 %.
const MIN_WIDTH: f32 = 12.0;

/// The side of the square at a picture's corner that scales it, on screen.
const CORNER: f32 = 9.0;

/// How far below its page's top what follows a page break begins, a line of text's baseline
/// too: the line then reaches up to the margin.
const START: f32 = 72.0;

/// What an empty worksheet says beside its insertion point, in Markdown.
const HINT: &str = "*Type a formula or \" for text.*";

/// What undo goes back to: the worksheet and its regions' ids, which keep the keyboard in a
/// region whose index changes.
#[derive(Clone, Debug, PartialEq)]
struct State {
    worksheet: Worksheet,
    /// One per region, never used twice.
    ids: Vec<u64>,
    /// Where the insertion point was, for a change of the page's space, which moves it too:
    /// undo and redo put it back.
    point: Option<Pos2>,
}

/// What a region shows after its text.
#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    /// Nothing: a definition, a text region, or no result yet.
    Nothing,
    /// The value of a formula `expr =`, as results show it.
    Value(String),
    /// Why the formula fails.
    Error(String),
}

/// Where the caret this module draws is; a text field draws its own.
#[derive(Clone, Debug, PartialEq)]
enum CaretPlace {
    /// The insertion point, on the page.
    Page(Pos2),
    /// In the formula (its id) edited graphically.
    Formula(u64, Caret),
}

/// Where a region was last drawn: its text, and with it how far it reaches.
struct Drawn {
    id: u64,
    /// Its text, on the screen.
    rect: Rect,
    /// Its text, on the page in points at 100 %.
    on_page: Rect,
    /// How far it reaches there: where it was drawn, and for one edited where it reaches
    /// typeset too, for regions below to make room for either.
    extent: Rect,
}

/// A region laid out to be shown, kept from frame to frame, with what it was laid out from.
struct Laid {
    /// What it holds, how its result is written, and the worksheet's look.
    content: Content,
    format: ResultFormat,
    look: Look,
    /// What it shows after its text, and what is at fault in that; what a plot shows.
    shown: Shown,
    place: Option<Range<usize>>,
    traced: Option<Arc<Traced>>,
    /// The results that is from (their number), and its index then: only with others is it
    /// looked up again, and laid out again only if it differs.
    found: Cell<(Option<u64>, usize)>,
    typeset: Typeset,
    /// Where a formula that fails is marked (see [`Formula::below`]).
    fault: Option<(f32, f32, f32)>,
}

pub struct Sheet {
    state: State,
    history: History<State>,
    calculator: Calculator,
    /// Since when the results shown are waiting to be replaced, in egui's time, and whether
    /// that is long enough to dim them.
    waiting: Option<f64>,
    outdated: bool,
    /// The next region's id.
    next_id: u64,
    zoom: f32,
    /// Whether the page shows the grid.
    grid: bool,
    /// Where typing starts a region (the left end of its baseline), on the page in points at
    /// 100 %.
    point: Option<Pos2>,
    /// Where it was put as an empty worksheet's first line.
    begun: Option<Pos2>,
    /// Whether to scroll to the insertion point, moved with the keyboard.
    reveal_point: bool,
    /// Where the caret was last drawn, and since when it is there: it blinks from then on.
    caret: Option<(CaretPlace, f64)>,
    /// The region whose text has the keyboard (its id), and the group its typing is undone
    /// in.
    editing: Option<(u64, u64)>,
    /// In a plot, which of its texts that is; none in any other region.
    field: Option<Field>,
    /// The plot edited, as it was last drawn without an error in that text.
    sound: Option<plots::Sound>,
    /// Whether to scroll to the panel the plot is edited in, as a text of it began to be.
    reveal_panel: bool,
    /// A text of a plot clicked this frame (the plot's id), and in a formula in graphical mode
    /// the caret's place there.
    field_clicked: Option<(u64, Field, Option<Caret>)>,
    /// The header or footer whose text has the keyboard.
    header: Option<headers::Edited>,
    /// Whether to scroll to it, as its editing began.
    reveal_header: bool,
    /// What headers and footers name the worksheet.
    title: String,
    /// The last undo group given out.
    group: u64,
    /// The region Return ended this frame, for the insertion point to go below it.
    returned: Option<u64>,
    /// Whether a window over the worksheet has the keyboard.
    away: bool,
    /// The regions being dragged.
    dragging: Option<Dragging>,
    /// The selections widened through in the formula edited as text.
    levels: Levels<(Id, Range<usize>)>,
    /// The first page's left top corner where it was last drawn.
    pages_at: Pos2,
    /// How many pages were last shown.
    pages: usize,
    /// Where each region was last drawn.
    drawn: Vec<Drawn>,
    /// The regions laid out, by id: scrolling lays out none again.
    laid: HashMap<u64, Rc<Laid>>,
    /// What formulas and text are measured with.
    fonts: Fonts,
    /// The structural editor of the region edited in graphical mode.
    editor: Option<Editor>,
    /// How new formulas are edited.
    mode: FormulaMode,
    /// The formulas switched to the other mode, by id.
    modes: HashMap<u64, FormulaMode>,
    /// The trees graphical mode made, by region id and the text they were written as: a
    /// formula whose text doesn't parse comes back as the tree it was.
    trees: HashMap<(u64, String), Row>,
    /// A region clicked this frame (its id), and for a formula in graphical mode the caret's
    /// place there.
    clicked: Option<(u64, Option<Caret>)>,
    /// Regions whose graphical editing ended this frame, and the undo group of their typing.
    ended: Vec<(u64, u64)>,
    /// Where the worksheet is on screen: a press outside it (on the toolbar, the palette,
    /// the menus) leaves the keyboard with the text field that has it.
    area: Rect,
    /// What is wrong with the formula edited and the one pointed at (their ids), and the
    /// responses the messages belong to, to be shown once all regions are drawn.
    messages: Vec<(u64, egui::Response, String)>,
    /// The formulas whose messages were shown in the last frame.
    explained: Vec<u64>,
    /// The names whose definitions are shown.
    names: aids::Names,
    /// The result beside the formula edited.
    live: Option<live::Live>,
    /// Whether a menu was open when the worksheet was last shown.
    popup: bool,
    /// How far the worksheet was scrolled when last shown.
    scrolled: Vec2,
    /// Whether the worksheet is to be shown from its top, as one just put in place.
    to_top: bool,
    /// Whether the middle mouse button, pressed on the worksheet, is panning it.
    panning: bool,
    /// The pictures' textures.
    pictures: Pictures,
    /// The regions selected (their ids), the last one selected last.
    selected: Vec<u64>,
    /// The rectangle being spanned to select regions.
    marquee: Option<Marquee>,
    /// Where a right click asks for a menu, on the screen, and for which.
    menu: Option<(Pos2, ContextMenu)>,
    /// The region to scroll to, one selected with the keyboard.
    reveal: Option<u64>,
    /// The picture being scaled by its corner (its id), the state before, and its size
    /// then.
    scaling: Option<(u64, State, Vec2)>,
    /// Why a picture dropped or pasted wasn't put on the page, until the window shows it.
    notice: Option<String>,
}

impl Sheet {
    /// An empty worksheet, evaluated by a worker that wakes `ctx`.
    pub fn new(ctx: &egui::Context) -> Sheet {
        let mut sheet = Sheet {
            state: State {
                worksheet: Worksheet::default(),
                ids: Vec::new(),
                point: None,
            },
            history: History::new(),
            calculator: Calculator::new(ctx),
            waiting: None,
            outdated: false,
            next_id: 0,
            zoom: 1.0,
            grid: false,
            point: None,
            begun: None,
            reveal_point: false,
            caret: None,
            editing: None,
            field: None,
            sound: None,
            reveal_panel: false,
            field_clicked: None,
            header: None,
            reveal_header: false,
            title: String::new(),
            group: 0,
            returned: None,
            away: false,
            dragging: None,
            levels: Levels::default(),
            pages_at: Pos2::ZERO,
            pages: 1,
            drawn: Vec::new(),
            laid: HashMap::new(),
            fonts: Fonts::embedded(),
            editor: None,
            mode: FormulaMode::default(),
            modes: HashMap::new(),
            trees: HashMap::new(),
            clicked: None,
            ended: Vec::new(),
            area: Rect::NOTHING,
            messages: Vec::new(),
            explained: Vec::new(),
            names: aids::Names::default(),
            live: None,
            popup: false,
            scrolled: Vec2::ZERO,
            to_top: false,
            panning: false,
            pictures: Pictures::default(),
            selected: Vec::new(),
            marquee: None,
            menu: None,
            reveal: None,
            scaling: None,
            notice: None,
        };
        sheet.set_worksheet(Worksheet::default());
        sheet
    }

    /// What formulas and text are measured with.
    pub fn fonts(&self) -> &Fonts {
        &self.fonts
    }

    pub fn worksheet(&self) -> &Worksheet {
        &self.state.worksheet
    }

    /// Puts `worksheet` in place of the one shown (a file opened, a new one), with nothing to
    /// undo, from its top.
    pub fn set_worksheet(&mut self, worksheet: Worksheet) {
        let ids = (0..worksheet.regions.len())
            .map(|_| self.new_id())
            .collect();
        self.state = State {
            worksheet,
            ids,
            point: None,
        };
        self.history.clear();
        self.point = None;
        self.editing = None;
        self.field = None;
        self.sound = None;
        self.header = None;
        self.editor = None;
        self.modes.clear();
        self.trees.clear();
        self.laid.clear();
        self.dragging = None;
        self.scaling = None;
        self.clear_selection();
        self.to_top = true;
        self.changed();
    }

    /// Why a picture dropped or pasted wasn't put on the page, once.
    pub fn take_notice(&mut self) -> Option<String> {
        self.notice.take()
    }

    /// Puts the picture in a file's `data` on the page, selected: at `at` (on the page in
    /// points at 100 %), or at the insertion point, or below the regions. Why not, if it
    /// can't be read.
    pub fn insert_picture(
        &mut self,
        ctx: &egui::Context,
        data: Vec<u8>,
        at: Option<Pos2>,
    ) -> Result<(), String> {
        let picture = picture::read(data)?;
        self.place_picture(ctx, picture, at);
        Ok(())
    }

    /// Puts `picture` on the page as [`Sheet::insert_picture`] does, scaled down to fit the
    /// room between the margins from where it goes.
    fn place_picture(&mut self, ctx: &egui::Context, mut picture: Picture, at: Option<Pos2>) {
        let at = at
            .or_else(|| self.point.map(|point| self.picture_place(point)))
            .unwrap_or_else(|| self.free_place());
        let room = self.room_right(at.x).max(8.0 * GRID);
        if picture.width > room {
            picture.height *= room / picture.width;
            picture.width = room;
        }
        self.deselect(ctx);
        let id = self.new_id();
        self.change(None, |state| {
            state
                .worksheet
                .regions
                .push(Region::new(at.x, at.y, Content::Picture(picture)));
            state.ids.push(id);
        });
        self.selected = vec![id];
    }

    /// The insertion point's caret at `point`, on the page in points at 100 %: a line of
    /// text's height, `point` the left end of its baseline.
    pub fn caret_rect(&self, point: Pos2) -> Rect {
        let line = Typeset::text(&self.fonts, "x", self.look().notation());
        let top = point.y - line.baseline();
        Rect::from_min_size(pos2(point.x, top), vec2(0.0, line.size().y))
    }

    /// Where a picture put at the insertion point `point` goes: its top edge at the caret's
    /// top, on the grid, and so at the margin on a page's first line.
    fn picture_place(&self, point: Pos2) -> Pos2 {
        let top = (self.caret_rect(point).top() / GRID).floor() * GRID;
        snap(pos2(point.x, top.max(0.0)))
    }

    /// The insertion point a click at `at` (on the page in points at 100 %) puts: the one
    /// whose caret's middle is nearest to it, or one near that in line with the margins and
    /// regions (see [`align`]) unless it goes `by_grid`.
    fn point_at(&self, at: Pos2, by_grid: bool) -> Pos2 {
        let baseline = at.y - self.caret_rect(Pos2::ZERO).center().y;
        // On the page clicked, also just above its end.
        let worksheet = &self.state.worksheet;
        let end = worksheet.page_top(worksheet.page_of(at.y) + 1) - GRID;
        let want = pos2(at.x, baseline);
        let point = if by_grid {
            snap(want)
        } else {
            self.point_in_line(want)
        };
        self.step_point(pos2(point.x, point.y.min(end)), Vec2::ZERO)
    }

    /// Puts the insertion point of an empty worksheet on its first line, unless it was put
    /// somewhere or something else is going on: typing starts there without a click.
    fn begin_empty(&mut self) {
        let busy = self.editing.is_some() || self.header.is_some() || self.marquee.is_some();
        if (self.point.is_none() || self.at_beginning())
            && !busy
            && self.state.worksheet.regions.is_empty()
        {
            self.point = Some(pos2(self.margins().width(), START));
            self.begun = self.point;
        }
    }

    /// Whether the insertion point is where [`Sheet::begin_empty`] put it, not the user.
    fn at_beginning(&self) -> bool {
        self.begun.is_some() && self.point == self.begun
    }

    /// Draws how to begin after the insertion point, whose baseline's left end is at `at` on
    /// the screen: on no other worksheet than an empty one, and never in a PDF.
    fn draw_hint(&self, painter: &egui::Painter, at: Pos2, colors: &Colors) {
        let hint = Typeset::text(&self.fonts, HINT, self.look().notation());
        let mut inks = self.inks(&Shown::Nothing, colors);
        inks.ink = colors.unit;
        let left_top = at + vec2(0.4 * FONT_SIZE, -hint.baseline()) * self.zoom;
        hint.paint(painter, left_top, self.zoom, &inks);
    }

    /// Draws the caret in `rect` on the screen, blinking as a text field's; shown at once
    /// where it moved to.
    fn draw_caret(&mut self, ui: &Ui, rect: Rect, place: CaretPlace) {
        let now = ui.input(|i| i.time);
        let since = match &self.caret {
            Some((last, since)) if *last == place => *since,
            _ => now,
        };
        self.caret = Some((place, since));
        // Where the system shows what it offers while text is composed.
        ui.output_mut(|o| {
            if let Some(ime) = &mut o.ime {
                ime.cursor_rect = rect;
            }
        });
        paint_text_cursor(ui, ui.painter(), rect, now - since);
    }

    /// A place for a picture or plot below every region, at the left margin; at the top one on
    /// an empty page.
    fn free_place(&self) -> Pos2 {
        let bottom = self
            .drawn
            .iter()
            .map(|drawn| drawn.extent.bottom() + EDGE + GRID)
            .fold(MARGIN_Y, f32::max);
        snap(pos2(self.margins().width(), bottom))
    }

    /// How new formulas are edited.
    pub fn set_mode(&mut self, mode: FormulaMode) {
        self.mode = mode;
    }

    /// Whether the page shows the grid regions snap to.
    pub fn set_grid(&mut self, grid: bool) {
        self.grid = grid;
    }

    /// How the worksheet looks: its results, the imaginary unit's letter, its units.
    fn look(&self) -> Look {
        self.state.worksheet.look
    }

    /// How the formula `id` is edited.
    fn mode_of(&self, id: u64) -> FormulaMode {
        self.modes.get(&id).copied().unwrap_or(self.mode)
    }

    /// The structural editor of the formula edited in graphical mode.
    pub fn editor(&self) -> Option<&Editor> {
        self.editor.as_ref()
    }

    /// Whether the formula edited is in text mode; `None` while no formula is edited.
    pub fn text_mode(&self) -> Option<bool> {
        let index = self.editing()?;
        let math = match self.state.worksheet.regions[index].content {
            Content::Math(_) => true,
            _ => matches!(self.field, Some(Field::Curve(_))),
        };
        math.then_some(self.editor.is_none())
    }

    /// Whether region `id` is a plot, whose formulas have a syntax of their own.
    fn is_plot(&self, id: u64) -> bool {
        self.index(id).is_some_and(|index| {
            let content = &self.state.worksheet.regions[index].content;
            matches!(content, Content::Plot(_))
        })
    }

    /// Whether region `id` is the plot edited.
    fn is_plot_edited(&self, id: u64) -> bool {
        self.field.is_some() && self.editing.is_some_and(|(i, _)| i == id)
    }

    /// The text of region `index` that is edited: a formula's or text region's whole, in a
    /// plot the field's.
    fn edited_text(&self, index: usize) -> &str {
        let region = &self.state.worksheet.regions[index];
        match (&region.content, self.field) {
            (Content::Plot(plot), Some(field)) => plot.text(field),
            _ => text(region),
        }
    }

    /// The id of the text field that text of region `id` is edited in.
    fn text_id(&self, id: u64) -> Id {
        match self.field {
            Some(field) => plots::field_id(id, field),
            None => editor_id(id),
        }
    }

    /// Puts `text` in place of the text of region `index` that is edited, as part of the
    /// typing of `group`.
    fn put_text(&mut self, group: Option<u64>, index: usize, text: String) {
        let field = self.field;
        self.change(group, |state| {
            match &mut state.worksheet.regions[index].content {
                Content::Math(old) | Content::Text(old) => *old = text,
                Content::Plot(plot) => {
                    if let Some(field) = field {
                        plot.set_text(field, &text);
                    }
                }
                Content::Picture(_) => {}
            }
        });
    }

    /// The tree formula `id`, or a formula of plot `id`, is shown and edited as: its statement
    /// typeset if its text parses; otherwise the tree graphical mode made for the text, or its
    /// characters.
    fn rows_for(&self, id: u64, text: &str) -> Row {
        let (parses, typeset): (_, fn(&str, ImaginaryUnit) -> Row) = if self.is_plot(id) {
            (parse_graph(text).is_ok(), typeset::graph_formula)
        } else {
            (parse(text).is_ok(), typeset::formula)
        };
        let made = self.trees.get(&(id, text.to_owned())).filter(|_| !parses);
        made.cloned()
            .unwrap_or_else(|| typeset(text, self.look().imaginary))
    }

    /// Switches the formula edited between graphical mode and text mode, the caret at its
    /// end.
    pub fn toggle_mode(&mut self, ctx: &egui::Context) {
        let Some((id, _)) = self.editing else {
            return;
        };
        let Some(index) = self.index(id) else {
            return;
        };
        if self.text_mode().is_none() {
            return;
        }
        let text_id = self.text_id(id);
        if self.editor.take().is_some() {
            self.modes.insert(id, FormulaMode::Text);
            ctx.memory_mut(|m| m.request_focus(text_id));
            caret_to(ctx, text_id, self.edited_text(index).chars().count());
        } else {
            self.modes.insert(id, FormulaMode::Graphical);
            ctx.memory_mut(|m| m.surrender_focus(text_id));
            self.editor = Some(self.editor_for(id, index));
        }
    }

    /// The structural editor for the text of region `index` (`id`) that is edited.
    fn editor_for(&self, id: u64, index: usize) -> Editor {
        let rows = self.rows_for(id, self.edited_text(index));
        if self.field.is_some() {
            Editor::for_plot(rows)
        } else {
            Editor::new(rows)
        }
    }

    /// Starts editing formula `id` in graphical mode, the caret at `caret` or at the end.
    fn start_graphical(&mut self, id: u64, caret: Option<Caret>) {
        let Some(index) = self.index(id) else {
            return;
        };
        let mut editor = self.editor_for(id, index);
        if let Some(caret) = caret {
            editor.set_caret(caret);
        }
        if self.editing.is_none_or(|(i, _)| i != id) {
            self.group += 1;
            self.editing = Some((id, self.group));
        }
        self.editor = Some(editor);
        self.point = None;
    }

    /// Ends the graphical editing of a formula, and any editing of a plot: the region's id and
    /// the undo group of its typing. A text field ends by itself.
    fn end_graphical(&mut self) -> Option<(u64, u64)> {
        let plot = self.end_field();
        let graphical = self.editor.take().is_some();
        if !graphical && !plot {
            return None;
        }
        self.editing.take()
    }

    /// Writes the graphical editor's tree into its region, as part of its typing.
    fn store_editor(&mut self) {
        let (Some((id, group)), Some(editor)) = (self.editing, &self.editor) else {
            return;
        };
        let Some(index) = self.index(id) else {
            return;
        };
        let root = editor.root().clone();
        let text = formula_text(&root, editor.is_plots());
        self.trees.insert((id, text.clone()), root);
        // The same text may stand for another tree now.
        self.laid.remove(&id);
        self.put_text(Some(group), index, text);
    }

    /// What has the keyboard, for the palette.
    pub fn palette_target(&self) -> Target {
        if self.editor.is_some() {
            return Target::Graphical;
        }
        if self.header.is_some() {
            return Target::Text;
        }
        if let Some(field) = self.field {
            return if plots::is_formula(field) {
                Target::FormulaText
            } else {
                Target::Text
            };
        }
        match self
            .editing()
            .map(|i| &self.state.worksheet.regions[i].content)
        {
            Some(Content::Math(_)) => Target::FormulaText,
            Some(Content::Text(_)) => Target::Text,
            None if self.point.is_some() => Target::Point,
            Some(Content::Picture(_) | Content::Plot(_)) | None => Target::None,
        }
    }

    /// Puts in what a palette button does: its keys typed into the formula edited
    /// graphically, its text into the one edited as text or a text region (not a
    /// structure), in place of the selection; at the insertion point, a formula started
    /// with it.
    pub fn palette(&mut self, ctx: &egui::Context, insert: Insert<'_>) {
        if let Some(editor) = &mut self.editor {
            editor.type_text(insert.keys);
            self.store_editor();
        } else if let Some((id, group)) = self.editing {
            self.insert_text(ctx, id, group, insert);
        } else if let Some(edited) = self.header {
            if !insert.structure {
                self.insert_into_header(ctx, edited.slot, edited.group, insert.text, insert.back);
            }
        } else if let Some(point) = self.point {
            match self.mode {
                FormulaMode::Graphical => self.start_at(ctx, point, insert.keys, false),
                FormulaMode::Text => {
                    let text = insert.text.trim_start();
                    self.start_at(ctx, point, text, false);
                    if let Some((id, _)) = self.editing {
                        caret_to(ctx, editor_id(id), text.chars().count() - insert.back);
                    }
                }
            }
        }
    }

    /// Whether [`Sheet::define`] has a place for a definition: the insertion point, or above a
    /// formula edited, but not a plot's.
    pub fn can_define(&self) -> bool {
        let formula =
            |i: usize| matches!(self.state.worksheet.regions[i].content, Content::Math(_));
        self.point.is_some() || self.editing().is_some_and(formula)
    }

    /// Defines `constant` on the page: at the insertion point, which goes on below, or, for a
    /// formula edited, on a line of its own above it, unless it is defined so before, and puts
    /// its name into the formula.
    pub fn define(&mut self, ctx: &egui::Context, constant: &Physical) {
        let definition = constant.definition();
        let region = |x: f32, y: f32| Region::new(x, y, Content::Math(definition.clone()));
        if !self.can_define() {
            return;
        }
        let new = self.new_id();
        if let Some(point) = self.point {
            self.clear_selection();
            self.change(None, |state| {
                state.worksheet.regions.push(region(point.x, point.y));
                state.ids.push(new);
            });
            self.point = None;
            // Below it, once it is drawn.
            self.returned = Some(new);
            return;
        }
        let Some((id, group)) = self.editing else {
            return;
        };
        let Some(index) = self.index(id) else {
            return;
        };
        let edited = &self.state.worksheet.regions[index];
        let (x, y) = (edited.x, edited.y);
        let defined = self.state.worksheet.regions.iter().any(|r| {
            (r.y, r.x) < (y, x) && matches!(&r.content, Content::Math(text) if *text == definition)
        });
        if !defined {
            self.change(Some(group), |state| {
                state.worksheet.move_below(y, LINE, None);
                state.worksheet.regions.push(region(x, y));
                state.ids.push(new);
            });
        }
        let name = constant.name;
        if let Some(editor) = &mut self.editor {
            // As a whole: typed, its subscript would keep the caret.
            editor.insert_row(typeset::formula(name, ImaginaryUnit::default()));
            self.store_editor();
        } else {
            let insert = Insert {
                keys: name,
                text: name,
                back: 0,
                structure: false,
            };
            self.insert_text(ctx, id, group, insert);
        }
    }

    /// Tells whether a window over the worksheet has the keyboard: what is edited stays so
    /// meanwhile, for the window to insert into it.
    pub fn set_away(&mut self, away: bool) {
        self.away = away;
    }

    /// Inserts `insert`'s text into the text field of region `id` at its caret, in place of
    /// its selection, as part of the typing of `group`; the caret after it, `back`
    /// characters before its end. `=` goes at the formula's end.
    fn insert_text(&mut self, ctx: &egui::Context, id: u64, group: u64, insert: Insert<'_>) {
        let Some(index) = self.index(id) else {
            return;
        };
        let region = &self.state.worksheet.regions[index];
        let statement = matches!(region.content, Content::Math(_));
        let math = statement || self.field.is_some_and(plots::is_formula);
        if !math && insert.structure {
            return;
        }
        let text_id = self.text_id(id);
        let old = self.edited_text(index);
        let chars = old.chars().count();
        // Evaluating is the whole formula's: `=` goes at its end, as in graphical mode.
        let evaluate = statement && insert.keys == "=";
        if evaluate && old.trim_end().ends_with('=') {
            return;
        }
        let selected = if evaluate {
            chars..chars
        } else {
            selected_chars(ctx, text_id, old)
        };
        let caret = selected.start + insert.text.chars().count() - insert.back;
        let new = replaced(old, selected, insert.text);
        self.put_text(Some(group), index, new);
        ctx.memory_mut(|m| m.request_focus(text_id));
        caret_to(ctx, text_id, caret);
    }

    fn new_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    /// The insertion point, on the page in points at 100 %.
    pub fn point(&self) -> Option<Pos2> {
        self.point
    }

    /// The index of the region whose text has the keyboard.
    pub fn editing(&self) -> Option<usize> {
        self.editing.and_then(|(id, _)| self.index(id))
    }

    /// Whether the insertion point is shown, a region is edited or regions are selected,
    /// for Esc to end it.
    pub fn active(&self) -> bool {
        self.point.is_some()
            || self.editing.is_some()
            || self.header.is_some()
            || !self.selected.is_empty()
            || self.marquee.is_some()
    }

    /// Takes away the insertion point, the keyboard from a region, header or footer, and the
    /// selection.
    pub fn deselect(&mut self, ctx: &egui::Context) {
        self.point = None;
        self.clear_selection();
        self.end_header(ctx);
        if let Some((id, _)) = self.editing {
            ctx.memory_mut(|m| m.surrender_focus(self.text_id(id)));
        }
        if let Some((id, group)) = self.end_graphical() {
            self.remove_if_empty(id, group);
            // Room above it is made as it is drawn next.
            self.ended.push((id, group));
        }
    }

    fn index(&self, id: u64) -> Option<usize> {
        self.state.ids.iter().position(|&i| i == id)
    }

    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    /// The next zoom factor in `ZOOMS` above (`up`) or below the current one.
    pub fn step_zoom(&mut self, up: bool) {
        let next = if up {
            ZOOMS.iter().find(|&&z| z > self.zoom + 1e-3)
        } else {
            ZOOMS.iter().rev().find(|&&z| z < self.zoom - 1e-3)
        };
        if let Some(&zoom) = next {
            self.set_zoom(zoom);
        }
    }

    pub fn set_zoom(&mut self, zoom: f32) {
        self.zoom = zoom.clamp(ZOOMS[0], ZOOMS[ZOOMS.len() - 1]);
    }

    /// Where region `id` was last drawn.
    fn drawn(&self, id: u64) -> Option<&Drawn> {
        self.drawn.iter().find(|drawn| drawn.id == id)
    }

    /// Region `index` as drawn at `rect` on the screen, reaching as far as `extent` there.
    fn drawn_at(&self, index: usize, rect: Rect, extent: Rect) -> Drawn {
        let y = self.state.worksheet.regions[index].y;
        Drawn {
            id: self.state.ids[index],
            rect,
            on_page: self.on_page(y, rect),
            extent: self.on_page(y, extent),
        }
    }

    /// The backgrounds of the formulas highlighted, where they were just drawn, with the
    /// result beside one edited.
    fn highlights(&self, colors: &Colors) -> egui::Shape {
        let regions = self.state.ids.iter().zip(&self.state.worksheet.regions);
        let shapes = regions.filter_map(|(&id, region)| {
            let color = colors.highlight(region.highlight?);
            let rect = self.drawn(id)?.rect;
            let live = self.live.as_ref().filter(|live| live.id == id);
            let rect = live.map_or(rect, |live| rect.union(live.rect));
            let outer = rect.expand(EDGE * self.zoom);
            let rounded = ROUNDED * self.zoom;
            Some(egui::Shape::rect_filled(outer, rounded, color))
        });
        egui::Shape::Vec(shapes.collect())
    }

    /// Where region `index`'s text was last drawn on screen.
    pub fn region_rect(&self, index: usize) -> Option<Rect> {
        let id = *self.state.ids.get(index)?;
        self.drawn(id).map(|drawn| drawn.rect)
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    pub fn undo(&mut self, ctx: &egui::Context) {
        if let Some(before) = self.history.undo(self.state.clone()) {
            self.restore(ctx, before);
        }
    }

    pub fn redo(&mut self, ctx: &egui::Context) {
        if let Some(after) = self.history.redo(self.state.clone()) {
            self.restore(ctx, after);
        }
    }

    /// Goes back or forth to `state`. The region being edited keeps the keyboard if it is
    /// still there, the caret at the end of its text.
    fn restore(&mut self, ctx: &egui::Context, state: State) {
        self.state = state;
        if self.point.is_some() && self.state.point.is_some() {
            self.point = self.state.point;
            self.reveal_point = true;
        }
        self.dragging = None;
        self.scaling = None;
        self.marquee = None;
        self.selected.retain(|id| self.state.ids.contains(id));
        if let Some(edited) = self.header {
            let chars = self.header_text(edited.slot).chars().count();
            caret_to(ctx, headers::slot_id(edited.slot), chars);
        }
        if let Some((id, _)) = self.editing {
            let index = self.index(id);
            let (old, old_id) = (self.field, self.text_id(id));
            if let Some(index) = index {
                self.keep_field(index);
            }
            // From a legend text that is gone, to a formula's line.
            let to_formula = matches!(old, Some(Field::Label(_)))
                && self.field != old
                && self.mode_of(id) == FormulaMode::Graphical;
            match index {
                Some(index) if self.editor.is_some() || to_formula => {
                    ctx.memory_mut(|m| m.surrender_focus(old_id));
                    self.editor = Some(self.editor_for(id, index));
                }
                Some(index) => {
                    let chars = self.edited_text(index).chars().count();
                    caret_to(ctx, self.text_id(id), chars);
                }
                None => {
                    ctx.memory_mut(|m| m.surrender_focus(self.text_id(id)));
                    self.editing = None;
                    self.field = None;
                    self.sound = None;
                    self.editor = None;
                }
            }
        }
        self.changed();
    }

    /// Makes a change with `change`, which undo takes back, joining the last change of the
    /// same `group`.
    fn change(&mut self, group: Option<u64>, change: impl FnOnce(&mut State)) {
        self.state.point = None;
        let before = self.state.clone();
        change(&mut self.state);
        if self.state != before {
            self.history.record(before, group);
            self.changed();
        }
    }

    /// Sends the worksheet to be evaluated again.
    fn changed(&mut self) {
        self.calculator.request(self.state.worksheet.clone());
    }

    /// Whether the results shown are those of the worksheet as it is.
    pub fn calculated(&self) -> bool {
        self.calculator.done()
    }

    /// The size of each region as it is shown with the results last computed (see
    /// [`Sheet::calculated`]), to place the regions of an import.
    pub fn measure(&self) -> Vec<Measured> {
        let regions = self.state.worksheet.regions.iter().enumerate();
        regions
            .map(|(index, region)| {
                if let Some((width, height)) = region.content.size() {
                    return Measured {
                        width,
                        height,
                        baseline: 0.0,
                    };
                }
                let shown = self.shown(index);
                // An error's message is below its formula.
                let below = match shown {
                    Shown::Error(_) => 1.5 * FONT_SIZE,
                    _ => 0.0,
                };
                let typeset = self.typeset(index, &shown);
                Measured {
                    width: typeset.size().x,
                    height: typeset.size().y + below,
                    baseline: typeset.baseline(),
                }
            })
            .collect()
    }

    /// What region `index` shows after its text, from the newest results: none for a
    /// region whose text changed since.
    pub fn shown(&self, index: usize) -> Shown {
        let Some(outcome) = self.outcome(index) else {
            return Shown::Nothing;
        };
        match (&outcome.result, outcome.shown(self.format_of(index))) {
            (Err(message), _) => Shown::Error(message.clone()),
            (_, Some(value)) => Shown::Value(value),
            (_, None) => Shown::Nothing,
        }
    }

    /// The bytes at fault in the text of formula `index`, if it fails as it is.
    fn fault(&self, index: usize) -> Option<Range<usize>> {
        let outcome = self.outcome(index)?;
        outcome.result.as_ref().err()?;
        let whole = || 0..text(&self.state.worksheet.regions[index]).len();
        Some(outcome.place.clone().unwrap_or_else(whole))
    }

    /// Where to mark what is at fault in formula `index`, if it fails: `rows` is it as it is
    /// drawn, laid out as `typeset`.
    fn fault_in(&self, index: usize, rows: &Row, typeset: &Typeset) -> Option<(f32, f32, f32)> {
        let place = self.fault(index)?;
        let Typeset::Math { formula, .. } = typeset else {
            return None;
        };
        let text = text(&self.state.worksheet.regions[index]);
        formula.below(&marks::mark(rows, text, &place)?)
    }

    /// How the result of region `index` is written.
    fn format_of(&self, index: usize) -> ResultFormat {
        let worksheet = &self.state.worksheet;
        worksheet.result_format(&worksheet.regions[index])
    }

    /// The formulas chosen to round the results of: the one edited, or those selected.
    fn formulas_chosen(&self) -> impl Iterator<Item = usize> {
        let chosen = match self.editing() {
            Some(index) => vec![index],
            None => self.selected(),
        };
        let regions = &self.state.worksheet.regions;
        chosen
            .into_iter()
            .filter(|&index| matches!(regions[index].content, Content::Math(_)))
    }

    /// Those of them that show a result.
    fn results_chosen(&self) -> impl Iterator<Item = usize> {
        self.formulas_chosen().filter(|&index| {
            self.outcome(index)
                .is_some_and(|outcome| matches!(outcome.result, Ok(Some(_))))
        })
    }

    /// Whether a result chosen can have a decimal place more, or fewer.
    pub fn can_step_decimals(&self, more: bool) -> bool {
        let last = Rounding::Decimals(if more { Rounding::MOST } else { 0 });
        self.results_chosen()
            .any(|index| self.format_of(index).rounding != last)
    }

    /// Shows the results chosen with a decimal place more, or fewer, than the one of them that
    /// has the most: all with the same number.
    pub fn step_decimals(&mut self, more: bool) {
        let chosen: Vec<usize> = self.results_chosen().collect();
        let places = chosen.iter().filter_map(|&index| {
            let Shown::Value(value) = self.shown(index) else {
                return None;
            };
            Some(self.format_of(index).decimals(&value))
        });
        let Some(places) = places.max() else {
            return;
        };
        let places = if more {
            (places + 1).min(Rounding::MOST)
        } else {
            places.saturating_sub(1)
        };
        self.round(&chosen, Some(Rounding::Decimals(places)));
    }

    /// Whether a formula chosen has a rounding of its own.
    pub fn can_reset_decimals(&self) -> bool {
        let regions = &self.state.worksheet.regions;
        self.formulas_chosen()
            .any(|index| regions[index].rounding.is_some())
    }

    /// Rounds the results chosen as the worksheet's are again.
    pub fn reset_decimals(&mut self) {
        let chosen: Vec<usize> = self.formulas_chosen().collect();
        self.round(&chosen, None);
    }

    /// The powers of ten that the formulas chosen have of their own, `None` for the
    /// worksheet's, each once; empty where none shows a result nor has its own.
    pub fn powers_chosen(&self) -> Vec<Option<Powers>> {
        let regions = &self.state.worksheet.regions;
        let mut powers: Vec<_> = self
            .formulas_chosen()
            .map(|index| regions[index].powers)
            .collect();
        if powers.iter().all(Option::is_none) && self.results_chosen().next().is_none() {
            return Vec::new();
        }
        powers.sort();
        powers.dedup();
        powers
    }

    /// Writes the results chosen with powers of ten as `powers` says, or as the worksheet's
    /// are.
    pub fn set_powers(&mut self, powers: Option<Powers>) {
        let chosen: Vec<usize> = match powers {
            Some(_) => self.results_chosen().collect(),
            None => self.formulas_chosen().collect(),
        };
        self.change(None, |state| {
            for index in chosen {
                state.worksheet.regions[index].powers = powers;
            }
        });
    }

    /// The colors the formulas chosen are highlighted in, `None` for no highlight, each once;
    /// empty where none is chosen.
    pub fn highlights_chosen(&self) -> Vec<Option<Highlight>> {
        let regions = &self.state.worksheet.regions;
        let chosen = self.formulas_chosen();
        let mut colors: Vec<_> = chosen.map(|index| regions[index].highlight).collect();
        colors.sort();
        colors.dedup();
        colors
    }

    /// Highlights the formulas chosen in `color`, or not anymore.
    pub fn highlight(&mut self, color: Option<Highlight>) {
        let chosen: Vec<usize> = self.formulas_chosen().collect();
        self.change(None, |state| {
            for index in chosen {
                state.worksheet.regions[index].highlight = color;
            }
        });
    }

    fn round(&mut self, regions: &[usize], rounding: Option<Rounding>) {
        self.change(None, |state| {
            for &index in regions {
                state.worksheet.regions[index].rounding = rounding;
            }
        });
    }

    fn outcome(&self, index: usize) -> Option<&Outcome> {
        let results = self.calculator.latest()?;
        let content = &self.state.worksheet.regions.get(index)?.content;
        if results.worksheet.regions.get(index).map(|r| &r.content) != Some(content) {
            return None;
        }
        results.results.outcomes.iter().find(|o| o.region == index)
    }

    /// Draws the page and the regions in what is left of `ui`, scrolling where they don't
    /// fit, and lets the mouse and keys edit them. Without `keys`, which another window has,
    /// this frame's keys are left alone.
    pub fn show(&mut self, ui: &mut Ui, keys: bool) {
        self.calculator.poll();
        self.follow_calculation(ui.ctx());
        self.area = ui.max_rect();
        if keys && (self.editing.is_some() || self.header.is_some()) {
            self.paste_into_region(ui.ctx());
        }
        if keys {
            self.plot_keys(ui.ctx());
        }
        let own_keys = keys && !ui.ctx().text_edit_focused();
        if own_keys || (keys && self.text_mode() == Some(true)) {
            dead_keys::type_circumflex(ui.ctx(), own_keys);
        }
        if own_keys {
            if self.editor.is_some() {
                self.editor_keys(ui.ctx());
            } else {
                self.clipboard_keys(ui.ctx());
                self.pasted_pictures(ui.ctx());
                if !self.selection_keys(ui.ctx()) {
                    self.point_keys(ui.ctx());
                }
            }
            if self.editor.is_some() || self.point.is_some() || self.marquee.is_some() {
                dead_keys::accept(ui.ctx(), self.area);
            }
        }
        self.pages = self.count_pages();
        let zoomed = if keys { self.wheel_zoom(ui) } else { None };
        let mut scroll_to = zoomed.or_else(|| self.pan(ui));
        if std::mem::take(&mut self.to_top) {
            scroll_to = Some(Vec2::ZERO);
        }
        let zoom = self.zoom;
        // A page that goes on past the window's edge is cut off there: egui's fade would look
        // like a shadow on the paper.
        ui.spacing_mut().scroll.fade.strength = 0.0;
        let mut scroll = egui::ScrollArea::both().auto_shrink([false, false]);
        if let Some(offset) = scroll_to {
            scroll = scroll.scroll_offset(offset);
        }
        let shown = scroll.show(ui, |ui| {
            let size = self.pages_size(self.pages) * zoom;
            let width = ui.available_width().max(size.x + 2.0 * MARGIN);
            let (rect, response) =
                ui.allocate_exact_size(vec2(width, size.y + 2.0 * MARGIN), Sense::click_and_drag());
            self.pages_at = pos2(rect.center().x - size.x / 2.0, rect.top() + MARGIN);
            let colors = Colors::new(ui.ctx());
            // The same caret in text fields, formulas and on the page.
            ui.visuals_mut().text_cursor.stroke = Stroke::new(1.5, colors.ink);
            // Pictures dragged over the window go on the page; worksheets are opened.
            let dropping = ui.ctx().input(|i| {
                let files = &i.raw.hovered_files;
                let path = |file: &egui::HoveredFile| file.path.clone().unwrap_or_default();
                !files.is_empty() && !files.iter().any(|f| document::is_worksheet(&path(f)))
            });
            self.show_pages(ui, &colors, dropping);
            // Before the page's clicks: egui takes the keyboard from a field shown in the frame
            // of the click that begins its editing.
            let pointer = response.hover_pos();
            let pointer = pointer.filter(|_| response.hovered() && !response.dragged());
            self.show_headers(ui, pointer, &colors);
            let shift = ui.ctx().input(|i| i.modifiers.shift);
            self.drag_marquee(&response, shift);
            let double = response
                .double_clicked()
                .then(|| response.interact_pointer_pos())
                .flatten();
            // With Shift, a click that misses a region leaves the selection as it is.
            if double.is_some_and(|at| self.double_click_header(ui.ctx(), at)) {
                // The header or footer there is edited.
            } else if response.clicked()
                && !(shift && !self.selected.is_empty())
                && let Some(at) = response.interact_pointer_pos()
            {
                self.begun = None;
                self.point = self
                    .on_paper(at)
                    .then(|| self.point_at(self.place_at(at), align::by_grid(ui.ctx())));
                self.clear_selection();
                let ended = self.end_graphical();
                self.ended.extend(ended);
            }
            // A right click puts it there too, and asks for its menu.
            if response.secondary_clicked()
                && let Some(at) = response.interact_pointer_pos()
                && self.on_paper(at)
            {
                self.deselect(ui.ctx());
                self.point = Some(self.point_at(self.place_at(at), align::by_grid(ui.ctx())));
                self.menu = Some((at, ContextMenu::Page));
            }
            let last = self.last_drawn();
            self.drawn.clear();
            self.forget_live();
            let mut left = Vec::new();
            // Below all regions, but known only once they are drawn.
            let highlights = ui.painter().add(egui::Shape::Noop);
            for index in 0..self.state.worksheet.regions.len() {
                if let Some(group) = self.region(ui, index, &colors) {
                    left.push((self.state.ids[index], group));
                }
                let id = self.state.ids[index];
                if self.reveal == Some(id)
                    && let Some(drawn) = self.drawn(id)
                {
                    ui.scroll_to_rect(drawn.rect.expand(MARGIN), None);
                    self.reveal = None;
                }
            }
            ui.painter().set(highlights, self.highlights(&colors));
            self.mark_off_page(ui, &colors);
            self.draw_dragged(ui.painter(), &colors);
            // Over the regions, wherever they are.
            let covered = !keys || egui::Popup::is_any_open(ui.ctx());
            self.explained.clear();
            for (id, response, message) in std::mem::take(&mut self.messages) {
                if !covered && ui.is_rect_visible(response.rect) {
                    show_error(id, &response, &message);
                    self.explained.push(id);
                }
            }
            self.draw_definitions(ui, &colors, covered);
            self.plot_panel(ui, keys, &colors);
            // The pages, and their count in headers and footers, go by where the regions were.
            let counted = self.last_drawn() == last || self.state.worksheet.headers.is_empty();
            if !counted || self.count_pages() != self.pages {
                ui.ctx().request_repaint();
            }
            // Once every region has its place this frame, to find room below.
            if let Some(index) = self.returned.take().and_then(|id| self.index(id)) {
                self.point = Some(self.room_below(index));
                self.reveal_point = true;
            }
            if let Some((id, caret)) = self.clicked.take() {
                self.edit(ui.ctx(), id, caret);
            }
            if let Some((id, field, caret)) = self.field_clicked.take() {
                self.edit_field(ui.ctx(), id, field, caret);
            }
            let ended = std::mem::take(&mut self.ended);
            for (id, group) in left.into_iter().chain(ended) {
                self.remove_if_empty(id, group);
                self.room_above(id, group);
            }
            self.begin_empty();
            if let Some(point) = self.point {
                // From the baseline, on whose page it is.
                let caret = self.caret_rect(Pos2::ZERO);
                let at = self.on_screen(point);
                let rect = Rect::from_min_max(
                    at + caret.min.to_vec2() * zoom,
                    at + caret.max.to_vec2() * zoom,
                );
                self.draw_caret(ui, rect, CaretPlace::Page(point));
                if self.state.worksheet.regions.is_empty() {
                    self.draw_hint(ui.painter(), at, &colors);
                }
                if self.reveal_point {
                    ui.scroll_to_rect(rect.expand(MARGIN), None);
                }
            }
            self.reveal_point = false;
            self.draw_marquee(ui.painter(), &colors);
            self.pictures.forget_unused();
            // Those of regions removed.
            if self.laid.len() > self.state.ids.len() {
                let ids: HashSet<u64> = self.state.ids.iter().copied().collect();
                self.laid.retain(|id, _| ids.contains(id));
            }
            let dropped = ui
                .ctx()
                .input(|i| (i.pointer.latest_pos(), i.raw.dropped_files.clone()));
            if !dropped.1.is_empty() {
                let at = dropped.0.filter(|&at| self.on_paper(at));
                let at = at.map(|at| snap(self.place_at(at)));
                self.drop_files(ui.ctx(), at, dropped.1);
            }
        });
        self.scrolled = shown.state.clamped_offset();
        self.popup = egui::Popup::is_any_open(ui.ctx());
        // What was changed in this frame is being calculated.
        self.follow_calculation(ui.ctx());
    }

    /// Notes since when a calculation goes on, whatever changes meanwhile, and wakes the window
    /// when it has taken long enough to dim the results shown: most take a frame or two, and
    /// the results would flicker with every key.
    fn follow_calculation(&mut self, ctx: &egui::Context) {
        if self.calculated() {
            self.waiting = None;
            self.outdated = false;
            return;
        }
        let now = ctx.input(|i| i.time);
        let left = DIM_AFTER - (now - *self.waiting.get_or_insert(now));
        self.outdated = left <= 0.0;
        if !self.outdated {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        }
    }

    /// Pans the worksheet with a drag of the middle mouse button that began on it, as CAD
    /// programs do: where it must scroll to for that, if the pointer moved. A drag of the
    /// left button on the page's empty space selects regions.
    fn pan(&mut self, ui: &Ui) -> Option<Vec2> {
        let middle = egui::PointerButton::Middle;
        let (pressed, down, delta, at) = ui.ctx().input(|i| {
            let p = &i.pointer;
            (
                p.button_pressed(middle),
                p.button_down(middle),
                p.delta(),
                p.interact_pos(),
            )
        });
        if pressed && at.is_some_and(|at| self.area.contains(at)) {
            self.panning = true;
        }
        if !down {
            self.panning = false;
        }
        if !self.panning {
            return None;
        }
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        (delta != Vec2::ZERO).then(|| (self.scrolled - delta).max(Vec2::ZERO))
    }

    /// Zooms with ⌘ (Ctrl) and the mouse wheel, or a pinch on a trackpad, over the
    /// worksheet in `ui`: the place on the page under the pointer stays under it. Where the
    /// worksheet must scroll to for that, if the zoom changed.
    fn wheel_zoom(&mut self, ui: &Ui) -> Option<Vec2> {
        let area = ui.max_rect();
        let (delta, pointer) = ui.ctx().input(|i| (i.zoom_delta(), i.pointer.hover_pos()));
        let pointer = pointer.filter(|p| area.contains(*p))?;
        if delta == 1.0 {
            return None;
        }
        let before = self.zoom;
        let under = (pointer - self.pages_at) / before;
        self.set_zoom(before * delta);
        if self.zoom == before {
            return None;
        }
        // The pages as `show` lays them out: centered across the content, below a margin.
        let page = self.page_size().width() * self.zoom;
        let width = area.width().max(page + 2.0 * MARGIN);
        let left = area.left() + (width - page) / 2.0;
        let top = area.top() + MARGIN;
        Some((pos2(left, top) + under * self.zoom - pointer).max(Vec2::ZERO))
    }

    /// Puts the picture files dropped at `at` on the page, each below the one before. The
    /// files that can't be read are named in a notice.
    fn drop_files(
        &mut self,
        ctx: &egui::Context,
        at: Option<Pos2>,
        files: Vec<egui::DroppedFileHandle>,
    ) {
        let mut at = at;
        let mut failed = Vec::new();
        for file in files {
            let name = file.path().file_name().map_or_else(
                || file.path().display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            );
            match file
                .bytes()
                .and_then(|data| self.insert_picture(ctx, data, at))
            {
                Ok(()) => {
                    at = self.selected().first().and_then(|&index| {
                        let region = &self.state.worksheet.regions[index];
                        let Content::Picture(picture) = &region.content else {
                            return None;
                        };
                        Some(snap(pos2(region.x, region.y + picture.height + GRID)))
                    });
                }
                Err(reason) => failed.push(format!("{name}: {reason}")),
            }
        }
        if !failed.is_empty() {
            self.notice = Some(format!("Cannot insert {}", failed.join("; ")));
        }
    }

    /// Pictures pasted go on the page, at the insertion point or below the regions.
    fn pasted_pictures(&mut self, ctx: &egui::Context) {
        let mut images = Vec::new();
        ctx.input_mut(|i| {
            i.events.retain(|event| match event {
                Event::PasteImage(image) => {
                    images.push(image.clone());
                    false
                }
                _ => true,
            });
        });
        for image in images {
            match picture::pasted(&image, ctx.pixels_per_point()) {
                Ok(picture) => self.place_picture(ctx, picture, None),
                Err(reason) => self.notice = Some(format!("Cannot paste the picture: {reason}")),
            }
        }
    }

    /// Starts editing region `id`, clicked: in graphical mode at `caret`, otherwise its text,
    /// the caret at its end. A formula edited graphically before ends.
    fn edit(&mut self, ctx: &egui::Context, id: u64, caret: Option<Caret>) {
        if self.is_plot(id) {
            return self.edit_field(ctx, id, Field::Curve(0), None);
        }
        self.clear_selection();
        if self.editing.is_some_and(|(i, _)| i != id) {
            let ended = self.end_graphical();
            self.ended.extend(ended);
        }
        let Some(index) = self.index(id) else {
            return;
        };
        let region = &self.state.worksheet.regions[index];
        let math = matches!(region.content, Content::Math(_));
        if math && self.mode_of(id) == FormulaMode::Graphical {
            self.start_graphical(id, caret);
        } else {
            let chars = text(region).chars().count();
            ctx.memory_mut(|m| m.request_focus(editor_id(id)));
            caret_to(ctx, editor_id(id), chars);
            self.point = None;
        }
    }

    /// Region `index`: typeset, edited graphically, or as its text while it has the
    /// keyboard. Returns the undo group of its typing when its text lost the keyboard.
    fn region(&mut self, ui: &mut Ui, index: usize, colors: &Colors) -> Option<u64> {
        let id = self.state.ids[index];
        let editing = self.editing.is_some_and(|(i, _)| i == id);
        let content = &self.state.worksheet.regions[index].content;
        if let Content::Picture(_) = content {
            self.picture_region(ui, index, colors);
            None
        } else if let Content::Plot(_) = content {
            self.plot_region(ui, index, colors);
            None
        } else if editing && self.editor.is_some() {
            self.graphical_region(ui, index, colors);
            None
        } else if editing || ui.ctx().memory(|m| m.has_focus(editor_id(id))) {
            self.edited_region(ui, index, colors)
        } else {
            self.typeset_region(ui, index, colors);
            None
        }
    }

    /// The colors a formula showing `shown` is drawn in: its results dimmed while a calculation
    /// that will replace them takes long, all of it red with an error. So are a plot's and those in
    /// a PDF; on the page, only the part at fault is marked ([`paint_fault`]).
    fn inks(&self, shown: &Shown, colors: &Colors) -> Inks {
        let error = matches!(shown, Shown::Error(_));
        let ink = if error { colors.error } else { colors.ink };
        let unit = if self.look().muted_units && !error {
            colors.unit
        } else {
            ink
        };
        let dim = |c: Color32| {
            if self.outdated {
                c.gamma_multiply(0.5)
            } else {
                c
            }
        };
        Inks {
            ink,
            unit,
            result: dim(ink),
            result_unit: dim(unit),
            link: colors.link,
            command: if error { ink } else { colors.unit },
            error: colors.error,
            plot: colors.plot,
        }
    }

    /// How a formula being edited is drawn: as it is typed, numbers with a point.
    fn typed_notation(&self) -> Notation {
        Notation {
            decimal: DecimalMark::Point,
            ..self.look().notation()
        }
    }

    /// Region `index` laid out to be shown with what it shows after it.
    fn typeset(&self, index: usize, shown: &Shown) -> Typeset {
        let id = self.state.ids[index];
        match &self.state.worksheet.regions[index].content {
            Content::Math(text) => Typeset::math(
                &self.fonts,
                &self.rows_for(id, text),
                shown,
                self.look().notation(),
            ),
            Content::Text(text) => Typeset::text(&self.fonts, text, self.look().notation()),
            Content::Picture(_) => Typeset::text(&self.fonts, "", self.look().notation()),
            Content::Plot(plot) => {
                let size = vec2(plot.width, plot.height);
                let graphic = self.traced(index).map_or_else(Graphic::default, |traced| {
                    layout_plot(&self.fonts, plot, traced, self.look().notation())
                });
                Typeset::Plot(Box::new(graphic), size)
            }
        }
    }

    /// Region `index` laid out with what it shows after it, as in the last frame unless
    /// something it was laid out from changed.
    fn laid(&mut self, index: usize) -> Rc<Laid> {
        let id = self.state.ids[index];
        let content = &self.state.worksheet.regions[index].content;
        let found = (self.calculator.latest().map(|r| r.generation), index);
        let kept = self.laid.get(&id).filter(|laid| {
            laid.content == *content
                && laid.format == self.format_of(index)
                && laid.look == self.look()
        });
        if let Some(laid) = kept
            && laid.found.get() == found
        {
            return laid.clone();
        }
        let shown = self.shown(index);
        let place = self.fault(index);
        let traced = self.traced(index).cloned();
        if let Some(laid) = kept
            && laid.shown == shown
            && laid.place == place
            && laid.traced.as_ref().map(Arc::as_ptr) == traced.as_ref().map(Arc::as_ptr)
        {
            laid.found.set(found);
            return laid.clone();
        }
        let typeset = self.typeset(index, &shown);
        let fault = match content {
            Content::Math(text) => self.fault_in(index, &self.rows_for(id, text), &typeset),
            _ => None,
        };
        let laid = Rc::new(Laid {
            content: content.clone(),
            place,
            traced,
            found: Cell::new(found),
            format: self.format_of(index),
            look: self.look(),
            typeset,
            fault,
            shown,
        });
        self.laid.insert(id, laid.clone());
        laid
    }

    /// Region `index` typeset (see [`Typeset`]), and the edge around it to drag it by. A
    /// click on it edits its text, the caret at the end; a click on a link opens it. A click
    /// on the edge, or with Shift anywhere, selects it.
    fn typeset_region(&mut self, ui: &mut Ui, index: usize, colors: &Colors) {
        let zoom = self.zoom;
        let ctx = ui.ctx().clone();
        let id = self.state.ids[index];
        let kept = self.laid(index);
        let (shown, laid) = (&kept.shown, &kept.typeset);
        let region = &self.state.worksheet.regions[index];
        let at = self.on_screen(pos2(region.x, region.y)) - vec2(0.0, laid.baseline() * zoom);
        let size = laid.size();
        let rect = Rect::from_min_size(
            at,
            vec2(size.x.max(MIN_WIDTH), size.y.max(FONT_SIZE)) * zoom,
        );
        self.drawn.push(self.drawn_at(index, rect, rect));
        let graphical = self.mode_of(id) == FormulaMode::Graphical;
        let outer = rect.expand(EDGE * zoom);
        let handle = ui.interact(
            outer,
            Id::unique(("mathgui region", id)),
            Sense::click_and_drag(),
        );
        // A drag on a formula edited graphically selects in it: the same widget as the body
        // of the formula edited (`graphical_region`), which goes on with the drag.
        let math = matches!(region.content, Content::Math(_));
        let sense = if math && graphical {
            Sense::click_and_drag()
        } else {
            Sense::click()
        };
        let body = ui.interact(rect, Id::unique(("mathgui body", id)), sense);
        body.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text(region)));
        // Where the pointer is on the region, in points at 100 % from its left top.
        let pointer = |response: &egui::Response| {
            response
                .interact_pointer_pos()
                .or(response.hover_pos())
                .map(|p| (p - at) / zoom)
        };
        let link = match laid {
            Typeset::Text(text) => {
                pointer(&body).and_then(|p| text.link_at(p.x, p.y).map(|l| l.url.clone()))
            }
            Typeset::Math { .. } | Typeset::Plot(..) => None,
        };
        if body.hovered() {
            ctx.set_cursor_icon(if link.is_some() {
                CursorIcon::PointingHand
            } else {
                CursorIcon::Text
            });
        } else if handle.hovered() || handle.dragged() {
            ctx.set_cursor_icon(CursorIcon::Move);
        }
        if self.is_selected(id) {
            Sheet::draw_selected(ui.painter(), outer, zoom, colors);
        } else if handle.hovered() || body.hovered() {
            draw_outline(ui.painter(), outer, zoom, colors.hover);
        }
        // Glyphs may reach a little past the region.
        if ui.is_rect_visible(outer.expand(FONT_SIZE * zoom)) {
            let inks = self.inks(&Shown::Nothing, colors);
            laid.paint(ui.painter(), at, zoom, &inks);
            if let Some((from, to, bottom)) = kept.fault {
                let from = at + vec2(from, laid.baseline() + bottom) * zoom;
                paint_fault(ui.painter(), from, to * zoom + at.x, zoom, colors.error);
            }
        }
        if let Shown::Error(message) = shown {
            self.explain(id, body.union(handle.clone()), outer, message);
        }
        if let (Typeset::Math { formula, .. }, true) = (laid, body.hovered()) {
            let rows = self.rows_for(id, text(&self.state.worksheet.regions[index]));
            let origin = at + vec2(0.0, laid.baseline() * zoom);
            self.show_names(index, &rows, formula, origin, &body, None);
        }
        self.right_click(id, &[&handle, &body]);
        let shift = ctx.input(|i| i.modifiers.shift);
        match link {
            _ if shift && (body.clicked() || handle.clicked()) => self.toggle(id),
            _ if handle.clicked() => self.select(id),
            Some(url) if body.clicked() => ctx.open_url(egui::OpenUrl::new_tab(url)),
            _ if body.clicked() || body.drag_started() => {
                // In a formula edited graphically, the caret goes where the click is, or
                // where the drag began.
                let pressed = if body.drag_started() {
                    ctx.input(|i| i.pointer.press_origin())
                        .map(|p| (p - at) / zoom)
                } else {
                    pointer(&body)
                };
                let caret = match laid {
                    Typeset::Math { formula, result }
                        if graphical && (body.clicked() || body.drag_started()) =>
                    {
                        let ascent = Typeset::ascent(formula, result.as_deref());
                        pressed.and_then(|p| formula.caret_at(p.x, p.y - ascent))
                    }
                    _ => None,
                };
                self.clicked = Some((id, caret));
            }
            _ => {}
        }
        if handle.drag_started() && !self.is_selected(id) {
            self.select_clicked(id, shift);
        }
        self.drag(&handle, id);
    }

    /// Has what is wrong with formula `id`, around `outer`, shown while `response` is pointed
    /// at. Once it is shown, it stays as the button is pressed, where egui hides a tooltip: the
    /// click begins editing, which shows it too.
    fn explain(&mut self, id: u64, response: egui::Response, outer: Rect, message: &str) {
        let stays =
            self.explained.contains(&id) && response.contains_pointer() && !response.dragged();
        if stays || egui::Tooltip::should_show_tooltip(&response, false) {
            self.messages
                .push((id, response.with_new_rect(outer), message.to_owned()));
        }
    }

    /// Whether the pointer is pressed or released outside the worksheet, or on a menu, also
    /// one over the worksheet that the click just closed.
    fn pressed_outside(&self, ctx: &egui::Context) -> bool {
        let pressed = ctx.input(|i| {
            (i.pointer.any_down() || i.pointer.any_released())
                .then(|| i.pointer.latest_pos())
                .flatten()
        });
        let popup = self.popup || egui::Popup::is_any_open(ctx);
        !self.away && pressed.is_some_and(|p| popup || !self.area.contains(p))
    }

    /// Region `index` as its text, editable, an error below it, and the edge around it to
    /// drag it by. Returns the undo group of its typing when its text lost the keyboard.
    fn edited_region(&mut self, ui: &mut Ui, index: usize, colors: &Colors) -> Option<u64> {
        let zoom = self.zoom;
        let ctx = ui.ctx().clone();
        let id = self.state.ids[index];
        let region = &self.state.worksheet.regions[index];
        let math = matches!(region.content, Content::Math(_));
        let mut edited = text(region).to_owned();
        let font = if math {
            FontId::monospace(FONT_SIZE * zoom)
        } else {
            FontId::proportional(FONT_SIZE * zoom)
        };
        let at = self.on_screen(pos2(region.x, region.y)) - vec2(0.0, baseline(ui, &font));
        // What is wrong with a command still being typed is only that.
        let typing = math && ctx.memory(|m| m.has_focus(editor_id(id))) && {
            let caret = selected_chars(&ctx, editor_id(id), &edited).end;
            commands::is_typing(&edited.chars().take(caret).collect::<String>())
        };
        let shown = match self.shown(index) {
            Shown::Error(_) if typing => Shown::Nothing,
            shown => shown,
        };
        let fault = self.fault(index).filter(|_| math && !typing);
        let fault = fault.and_then(|place| marks::solid(&edited, &place));
        let fault = fault.map(|bytes| {
            let chars = |byte: usize| CCursor::new(edited[..byte].chars().count());
            (chars(bytes.start), chars(bytes.end))
        });
        let ink = colors.ink;
        let galley = ui
            .painter()
            .layout_no_wrap(edited.clone(), font.clone(), ink);
        let row = ui.fonts_mut(|f| f.row_height(&font));
        let size = vec2(
            galley.size().x.max(MIN_WIDTH * zoom) + 2.0 * zoom,
            galley.size().y.max(row),
        );
        let rect = Rect::from_min_size(at, size);
        let typeset = self.typeset(index, &shown);
        let typeset_at =
            self.on_screen(pos2(region.x, region.y)) - vec2(0.0, typeset.baseline() * zoom);
        let typeset_rect = Rect::from_min_size(typeset_at, typeset.size() * zoom);
        self.drawn
            .push(self.drawn_at(index, rect, rect.union(typeset_rect)));
        // All inside the edge is what was typed; the result is beside it.
        let outer = Rect::from_min_size(at, size).expand(EDGE * zoom);

        let handle = ui.interact(
            outer,
            Id::unique(("mathgui region", id)),
            Sense::click_and_drag(),
        );
        let live = (math && self.editing.is_some_and(|(i, _)| i == id))
            .then(|| self.show_live(ui, index, outer, colors))
            .flatten();
        let handle = live.map_or(handle.clone(), |live| handle.union(live));
        // Never wrapped: a region is as wide as its longest line. Its width here is that of
        // the text before this frame's typing, at which egui would wrap the line for a frame.
        // A formula's units in their own color, as typeset.
        let inks = math.then(|| self.inks(&Shown::Nothing, colors));
        let mut unwrapped = |ui: &Ui, text: &dyn egui::TextBuffer, _wrap_width: f32| {
            let text = text.as_str();
            match &inks {
                Some(inks) => ui.fonts_mut(|f| f.layout_job(colored(text, &font, inks))),
                None => ui.fonts_mut(|f| f.layout_no_wrap(text.to_owned(), font.clone(), ink)),
            }
        };
        if math && ctx.memory(|m| m.has_focus(editor_id(id))) {
            text_mode_levels(&ctx, editor_id(id), &edited, &mut self.levels);
        }
        // Shift+Return breaks a text region's line; Return ends it (below), as a formula.
        let editor = if math {
            TextEdit::singleline(&mut edited)
        } else {
            TextEdit::multiline(&mut edited).desired_rows(1).return_key(
                egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, Key::Enter),
            )
        };
        let editor = editor
            .id(editor_id(id))
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .font(font.clone())
            .text_color(ink)
            .layouter(&mut unwrapped)
            .desired_width(size.x)
            .clip_text(false);
        // At the region's left top, however wide: as the text grows in the frame of a
        // keystroke, a centered field (as `Ui::put` places one) would move left for a frame.
        let place = egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(egui::Align::Min));
        let output = ui.scope_builder(place, |ui| editor.show(ui)).inner;
        let response = &output.response.response;
        // Once it is typed on, the place is no longer that of the text.
        if let Some((from, to)) = fault.filter(|_| !response.changed()) {
            let [from, to] = [from, to].map(|c| output.galley.pos_from_cursor(c));
            let at = output.galley_pos.to_vec2();
            // Not as far down as the line reaches, but below its descenders.
            let down = vec2(0.0, -1.0) * zoom;
            let start = from.left_bottom() + at + down;
            paint_fault(ui.painter(), start, to.left() + at.x, zoom, colors.error);
        }
        if math && !response.changed() {
            let focused = response.has_focus();
            if focused {
                aids::mark_brackets(ui, &output, &edited, colors);
            }
            self.show_names_in_text(index, &edited, &output, focused);
        }
        // In a formula, a double-click selects the operand under the pointer and a
        // triple-click all of it, in place of egui's word and line.
        if math {
            select_clicked_operand(&ctx, &output, &edited);
        }
        // egui takes the keyboard from the field at a press elsewhere; at one outside the
        // worksheet (the toolbar, the palette, a menu), it stays, for the button or menu
        // item to act on the field.
        let kept = self.pressed_outside(&ctx) && self.editing.is_some_and(|(i, _)| i == id);
        if kept && !response.has_focus() {
            ctx.memory_mut(|m| m.request_focus(editor_id(id)));
        }
        let focused = response.has_focus() || kept;
        // In a formula, which has no lines to break, Shift+Return is Return.
        let returned = ctx.input(|i| i.key_pressed(Key::Enter) && (math || !i.modifiers.shift));
        if focused && returned && !math {
            ctx.memory_mut(|m| m.surrender_focus(editor_id(id)));
            self.returned = Some(id);
        }

        if handle.hovered() || handle.dragged() {
            ctx.set_cursor_icon(CursorIcon::Move);
        }
        let away = self.away && self.editing.is_some_and(|(i, _)| i == id);
        let outline = if focused || away {
            Some(colors.active)
        } else if handle.hovered() || response.hovered() {
            Some(colors.hover)
        } else {
            None
        };
        if let Some(color) = outline {
            draw_outline(ui.painter(), outer, zoom, color);
        }
        match &shown {
            Shown::Error(message) => {
                let response = response.union(handle.clone());
                if focused {
                    self.messages
                        .push((id, response.with_new_rect(outer), message.clone()));
                } else {
                    self.explain(id, response, outer, message);
                }
            }
            Shown::Value(_) | Shown::Nothing => {}
        }

        if math && response.changed() {
            tidy_text(&ctx, editor_id(id), &mut edited, tidy);
        }
        if response.changed() {
            let group = self.editing.filter(|(i, _)| *i == id).map(|(_, g)| g);
            let content = if math {
                Content::Math(edited.replace(['\n', '\r'], " "))
            } else {
                Content::Text(edited)
            };
            self.change(group, |state| {
                state.worksheet.regions[index].content = content;
            });
        }
        if focused && self.editing.is_none_or(|(i, _)| i != id) {
            let ended = self.end_graphical();
            self.ended.extend(ended);
            self.group += 1;
            self.editing = Some((id, self.group));
            self.point = None;
        }
        // A click on the edge ends the editing and selects the region.
        if handle.clicked() {
            ctx.memory_mut(|m| m.surrender_focus(editor_id(id)));
            self.select(id);
        }
        self.drag(&handle, id);
        // Its editing ends when the text field loses the keyboard, and when the keyboard
        // went elsewhere between frames, which the field doesn't report.
        let gone = !focused && !away && self.editing.is_some_and(|(i, _)| i == id);
        // egui still reports the focus lost a frame after it came back.
        let lost = response.lost_focus() && !kept && !away && !response.has_focus();
        if !lost && !gone {
            return None;
        }
        let group = match self.editing {
            Some((i, group)) if i == id => {
                self.editing = None;
                group
            }
            _ => 0,
        };
        if math {
            let text = text(&self.state.worksheet.regions[index]);
            let tidied = tidy(text).unwrap_or_else(|| text.trim().to_owned());
            if tidied != *text {
                self.change(Some(group), |state| {
                    state.worksheet.regions[index].content = Content::Math(tidied);
                });
            }
        }
        if math && returned {
            self.returned = Some(id);
        }
        Some(group)
    }

    /// Picture `index`, its outline when it is selected or under the mouse, and its corner,
    /// whose drag scales it. A click selects it; a drag moves it.
    fn picture_region(&mut self, ui: &mut Ui, index: usize, colors: &Colors) {
        let zoom = self.zoom;
        let ctx = ui.ctx().clone();
        let id = self.state.ids[index];
        let region = &self.state.worksheet.regions[index];
        let Content::Picture(picture) = &region.content else {
            return;
        };
        let at = self.on_screen(pos2(region.x, region.y));
        let rect = Rect::from_min_size(at, vec2(picture.width, picture.height) * zoom);
        self.drawn.push(self.drawn_at(index, rect, rect));
        // On white, as printed, in the dark look too: a picture with a clear background
        // (a plot's black axes) is made for white paper.
        ui.painter().rect_filled(rect, 0.0, Color32::WHITE);
        let painted = self.pictures.paint(&ctx, ui.painter(), id, picture, rect);
        let format = picture.format.name().to_uppercase();
        let label = match &painted {
            Ok(()) => format!("{format} picture"),
            Err(reason) => format!("{format} picture: {reason}"),
        };
        if let Err(reason) = &painted {
            let painter = ui.painter().with_clip_rect(rect);
            painter.rect_filled(rect, 0.0, colors.error.gamma_multiply(0.08));
            painter.text(
                rect.left_top() + vec2(4.0, 4.0) * zoom,
                egui::Align2::LEFT_TOP,
                reason,
                FontId::proportional(12.0 * zoom),
                colors.error,
            );
        }
        let (handle, corner) = self.box_edges(ui, id, rect, &label, painted.is_err(), colors);
        self.drag(&handle, id);
        self.scale(&corner, id, index);
    }

    /// The edge of region `id`, a box at `rect` on the screen called `label`: its outline when
    /// it is selected, under the mouse or `failed`, and its corner. A click selects it.
    fn box_edges(
        &mut self,
        ui: &Ui,
        id: u64,
        rect: Rect,
        label: &str,
        failed: bool,
        colors: &Colors,
    ) -> (egui::Response, egui::Response) {
        let ctx = ui.ctx();
        let handle = ui.interact(
            rect.expand(EDGE * self.zoom),
            Id::unique(("mathgui region", id)),
            Sense::click_and_drag(),
        );
        let corner = ui.interact(
            Rect::from_center_size(rect.right_bottom(), Vec2::splat(CORNER + 4.0)),
            Id::unique(("mathgui corner", id)),
            Sense::drag(),
        );
        handle.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, label));
        let selected = self.is_selected(id);
        let hovered = handle.hovered() || corner.hovered();
        if corner.hovered() || corner.dragged() {
            ctx.set_cursor_icon(CursorIcon::ResizeNwSe);
        } else if hovered || handle.dragged() {
            ctx.set_cursor_icon(CursorIcon::Move);
        }
        let outline = match (selected, failed) {
            (true, _) => Some(colors.active),
            (false, true) => Some(colors.error),
            (false, false) if hovered => Some(colors.hover),
            (false, false) => None,
        };
        if let Some(color) = outline {
            ui.painter()
                .rect_stroke(rect, 0.0, Stroke::new(1.0, color), StrokeKind::Outside);
        }
        if selected || hovered || corner.dragged() {
            ui.painter().rect_filled(
                Rect::from_center_size(rect.right_bottom(), Vec2::splat(CORNER)),
                1.0,
                colors.active,
            );
        }
        self.right_click(id, &[&handle, &corner]);
        let shift = ctx.input(|i| i.modifiers.shift);
        let edited = self.editing.is_some_and(|(i, _)| i == id);
        if handle.clicked() && !edited || handle.drag_started() && !selected {
            self.select_clicked(id, shift);
        } else if corner.drag_started() {
            self.select(id);
        }
        (handle, corner)
    }

    /// Scales picture or plot `index` (`id`) with a drag of its `corner`. A picture keeps its
    /// proportions: the larger of the two scales the pointer asks for wins. Undo takes the
    /// whole drag back.
    fn scale(&mut self, corner: &egui::Response, id: u64, index: usize) {
        let Some((width, height)) = self.state.worksheet.regions[index].content.size() else {
            return;
        };
        if corner.drag_started() {
            self.scaling = Some((id, self.state.clone(), vec2(width, height)));
        }
        let Some((_, _, start)) = self.scaling.as_ref().filter(|(i, ..)| *i == id) else {
            return;
        };
        let start = *start;
        if corner.dragged()
            && let Some(pointer) = corner.interact_pointer_pos()
        {
            let region = &self.state.worksheet.regions[index];
            let at = self.on_screen(pos2(region.x, region.y));
            let wanted = ((pointer - at) / self.zoom).max(Vec2::splat(GRID));
            // Up to the right margin if that is near.
            let (x, by_grid) = (region.x, align::by_grid(&corner.ctx));
            let in_line = |width: f32| match by_grid {
                true => width,
                false => self.width_in_line(x, width),
            };
            let picture = start * (wanted.x / start.x).max(wanted.y / start.y);
            let picture = align::widened(picture, in_line(picture.x));
            let plot = snap(pos2(in_line(wanted.x), wanted.y)).to_vec2();
            match &mut self.state.worksheet.regions[index].content {
                Content::Picture(shown) => {
                    (shown.width, shown.height) = (picture.x.round(), picture.y.round());
                }
                Content::Plot(shown) => {
                    let size = plot.max(LEAST_PLOT);
                    (shown.width, shown.height) = (size.x, size.y);
                }
                Content::Math(_) | Content::Text(_) => {}
            }
        }
        if corner.drag_stopped()
            && let Some((_, before, _)) = self.scaling.take()
            && self.state != before
        {
            self.history.record(before, None);
            // A plot's curves go by its size.
            self.changed();
        }
    }

    /// Formula `index` edited in graphical mode: typeset with its caret and selection, an error
    /// below it, and the edge around it to drag or select it by. A click in it moves the caret
    /// there; with Shift, it selects up to there. A drag in it selects from where it began to the
    /// pointer. A double-click selects the operand under the pointer, a triple-click the whole
    /// formula.
    fn graphical_region(&mut self, ui: &mut Ui, index: usize, colors: &Colors) {
        let zoom = self.zoom;
        let ctx = ui.ctx().clone();
        let id = self.state.ids[index];
        let region = &self.state.worksheet.regions[index];
        let shown = self.shown(index);
        let Some(editor) = &self.editor else {
            return;
        };
        // All inside the edge is what was typed; the result is beside it, an error below.
        let laid = Typeset::math(
            &self.fonts,
            editor.root(),
            &Shown::Nothing,
            self.typed_notation(),
        );
        let at = self.on_screen(pos2(region.x, region.y)) - vec2(0.0, laid.baseline() * zoom);
        let size = laid.size();
        let rect = Rect::from_min_size(
            at,
            vec2(size.x.max(MIN_WIDTH), size.y.max(FONT_SIZE)) * zoom,
        );
        let outer = rect.expand(EDGE * zoom);
        let handle = ui.interact(
            outer,
            Id::unique(("mathgui region", id)),
            Sense::click_and_drag(),
        );
        let body = ui.interact(
            rect,
            Id::unique(("mathgui body", id)),
            Sense::click_and_drag(),
        );
        let label = text(region).to_owned();
        body.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &label));
        if body.hovered() || body.dragged() {
            ctx.set_cursor_icon(CursorIcon::Text);
        }
        draw_outline(ui.painter(), outer, zoom, colors.active);
        let typing = editor.is_typing_command();
        let fault = self.fault_in(index, editor.root(), &laid);
        let fault = fault.filter(|_| !typing);
        let inks = self.inks(&Shown::Nothing, colors);
        let (rows, caret) = (editor.root().clone(), editor.caret().clone());
        self.formula_edited(ui, id, &body, at, &laid, &inks, colors.active);
        if let Some((from, to, bottom)) = fault {
            let from = at + vec2(from, laid.baseline() + bottom) * zoom;
            paint_fault(ui.painter(), from, to * zoom + at.x, zoom, colors.error);
        }
        if let Typeset::Math { formula, .. } = &laid {
            let origin = at + vec2(0.0, laid.baseline() * zoom);
            self.show_names(index, &rows, formula, origin, &body, Some(&caret));
        }
        let live = self.show_live(ui, index, outer, colors);
        let handle = live.map_or(handle.clone(), |live| handle.union(live));
        if handle.hovered() || handle.dragged() {
            ctx.set_cursor_icon(CursorIcon::Move);
        }
        if let Shown::Error(message) = &shown
            && !typing
        {
            let response = body.union(handle.clone()).with_new_rect(outer);
            self.messages.push((id, response, message.clone()));
        }
        self.drawn.push(self.drawn_at(index, rect, rect));
        if handle.clicked() {
            self.select(id);
        }
        self.drag(&handle, id);
    }

    /// The formula edited in graphical mode, `laid` out at `at` on the screen in `inks`, with
    /// its caret and its selection in the color `active`, and what the mouse does on `body`.
    #[expect(clippy::too_many_arguments, reason = "where and how it is drawn")]
    fn formula_edited(
        &mut self,
        ui: &Ui,
        id: u64,
        body: &egui::Response,
        at: Pos2,
        laid: &Typeset,
        inks: &Inks,
        active: Color32,
    ) {
        let Some(editor) = &self.editor else {
            return;
        };
        let ctx = ui.ctx();
        let zoom = self.zoom;
        let Typeset::Math { formula, result } = laid else {
            return;
        };
        let baseline = at + vec2(0.0, Typeset::ascent(formula, result.as_deref()) * zoom);
        let point = |x: f32, y: f32| baseline + vec2(x, y) * zoom;
        if let Some(selection) = editor.selection() {
            let stop = |offset: usize| {
                formula.stop(&Caret {
                    path: selection.path.clone(),
                    offset,
                })
            };
            if let (Some(start), Some(end), Some(row)) = (
                stop(selection.start),
                stop(selection.end),
                formula.row_box(&selection.path),
            ) {
                ui.painter().rect_filled(
                    Rect::from_min_max(point(start.x, row.top), point(end.x, row.bottom)),
                    0.0,
                    active.gamma_multiply(0.3),
                );
            }
        }
        laid.paint(ui.painter(), at, zoom, inks);
        if let Some(stop) = formula.stop(editor.caret()) {
            let rect = Rect::from_min_max(point(stop.x, stop.top), point(stop.x, stop.bottom));
            let place = CaretPlace::Formula(id, editor.caret().clone());
            self.draw_caret(ui, rect, place);
        }
        let caret_at = |p: Pos2| {
            let p = (p - baseline) / zoom;
            formula.caret_at(p.x, p.y)
        };
        let clicked = body
            .clicked()
            .then(|| body.interact_pointer_pos())
            .flatten()
            .and_then(caret_at);
        // The operand double-clicked: by the caret nearest the pointer, on the side of it
        // the pointer is.
        let double = body
            .double_clicked()
            .then(|| body.interact_pointer_pos())
            .flatten()
            .and_then(|p| {
                let caret = caret_at(p)?;
                let stop = formula.stop(&caret)?;
                Some((caret, (p - baseline).x / zoom > stop.x))
            });
        let triple = body.triple_clicked();
        // A drag that began on the formula typeset began editing it, the caret where it
        // began; one that begins here puts the caret there first.
        let began = body
            .drag_started()
            .then(|| ctx.input(|i| i.pointer.press_origin()))
            .flatten()
            .and_then(caret_at);
        let dragged = body
            .dragged()
            .then(|| body.interact_pointer_pos())
            .flatten()
            .and_then(caret_at);
        let shift = ctx.input(|i| i.modifiers.shift);
        if let Some(editor) = &mut self.editor {
            if let Some(caret) = clicked {
                if shift {
                    editor.select_to(caret);
                } else {
                    editor.set_caret(caret);
                }
            }
            if triple {
                editor.select_all();
            } else if let Some((caret, after)) = double {
                editor.select_operand(caret, after);
            }
            if let Some(caret) = began.filter(|_| !shift) {
                editor.set_caret(caret);
            }
            if let Some(caret) = dragged {
                editor.select_to(caret);
            }
        }
    }

    /// The keys of the formula edited in graphical mode: typing, the arrows, Home and End,
    /// Backspace and Delete, ⌘A, copying, cutting and pasting, and Return, which ends it.
    fn editor_keys(&mut self, ctx: &egui::Context) {
        let Some((id, group)) = self.editing else {
            return;
        };
        let imaginary = self.look().imaginary;
        let Some(editor) = &mut self.editor else {
            return;
        };
        // For the up and down arrows, which go by where the rows are.
        let formula = layout(&self.fonts.math, editor.root(), FONT_SIZE);
        let root = editor.root().clone();
        let mut changed = false;
        let mut returned = false;
        let mut copied = None;
        ctx.input_mut(|i| {
            i.events.retain(|event| {
                match event {
                    Event::Text(text) => {
                        editor.type_text(text);
                        changed = true;
                    }
                    Event::Paste(text) => {
                        editor.insert_row(if editor.is_plots() {
                            typeset::graph_formula(text, imaginary)
                        } else {
                            typeset::formula(text, imaginary)
                        });
                        changed = true;
                    }
                    Event::Copy | Event::Cut => {
                        if let Some(selected) = editor.selected() {
                            copied = Some(formula_text(&selected, editor.is_plots()));
                            if matches!(event, Event::Cut) {
                                editor.delete_selection();
                                changed = true;
                            }
                        }
                    }
                    Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => {
                        let extend = modifiers.shift;
                        match key {
                            Key::ArrowLeft => editor.left(extend),
                            Key::ArrowRight => editor.right(extend),
                            Key::ArrowUp if extend => editor.widen(),
                            Key::ArrowDown if extend => editor.narrow(),
                            Key::ArrowUp | Key::ArrowDown => {
                                let up = *key == Key::ArrowUp;
                                if let Some(caret) = formula.vertical(&root, editor.caret(), up) {
                                    editor.set_caret(caret);
                                }
                            }
                            Key::Home => editor.home(),
                            Key::End => editor.end(),
                            Key::Backspace => {
                                editor.backspace();
                                changed = true;
                            }
                            Key::Delete => {
                                editor.delete();
                                changed = true;
                            }
                            Key::Enter if !modifiers.command => returned = true,
                            Key::A if modifiers.command => editor.select_all(),
                            _ => return true,
                        }
                    }
                    _ => return true,
                }
                false
            });
        });
        if let Some(text) = copied {
            ctx.copy_text(text);
        }
        if changed {
            self.store_editor();
        }
        if returned {
            self.editor = None;
            self.editing = None;
            self.returned = Some(id);
            self.ended.push((id, group));
        }
    }

    /// Where Return after region `index` puts the insertion point: on the grid below it (as
    /// it is edited or typeset, whichever reaches further), at its left, the baseline of a
    /// line typed there, and further down past any region that would be in the way of it.
    fn room_below(&self, index: usize) -> Pos2 {
        // A line of text's height above its baseline.
        let ascent = -self.caret_rect(Pos2::ZERO).top();
        let below = |rect: Rect| ((rect.bottom() + EDGE + GRID + ascent) / GRID).ceil() * GRID;
        let region = &self.state.worksheet.regions[index];
        let Some(own) = self.drawn(self.state.ids[index]) else {
            return pos2(region.x, region.y + GRID);
        };
        let mut at = pos2(region.x, below(own.extent));
        // A line of text there; each region in its way, and the end of its page, moves it
        // down, so this ends.
        loop {
            let worksheet = &self.state.worksheet;
            let next = worksheet.page_of(at.y) + 1;
            let end = worksheet.page_top(next);
            // Not onto a page after a page break.
            let last = worksheet.breaks.contains(&next);
            if at.y > end - START && !last {
                at.y = end + START;
            }
            let line =
                Rect::from_min_size(at - vec2(0.0, ascent), vec2(4.0 * GRID, 1.2 * FONT_SIZE));
            let extents = self.drawn.iter().map(|drawn| drawn.extent);
            let Some(blocking) = extents
                .into_iter()
                .find(|r| r.expand(EDGE).intersects(line))
            else {
                return at;
            };
            let y = below(blocking);
            if last && y >= end {
                return at;
            }
            at.y = y;
        }
    }

    /// Removes the region `id` if its text is empty, as part of the typing of `group`.
    fn remove_if_empty(&mut self, id: u64, group: u64) {
        let Some(index) = self.index(id) else {
            return;
        };
        let region = &self.state.worksheet.regions[index];
        let empty = match &region.content {
            Content::Math(text) | Content::Text(text) => text.trim().is_empty(),
            Content::Plot(plot) => plot.is_blank(),
            Content::Picture(_) => false,
        };
        if !empty {
            return;
        }
        self.change(Some(group), |state| {
            state.worksheet.regions.remove(index);
            state.ids.remove(index);
        });
        self.selected.retain(|&i| i != id);
        self.history.end_group();
    }

    /// The keys at the insertion point: typing starts a math region there, `"` a text
    /// region; the arrow keys move the point; Return, Backspace and Delete insert and remove
    /// space.
    fn point_keys(&mut self, ctx: &egui::Context) {
        let Some(point) = self.point else {
            return;
        };
        let mut typed = String::new();
        let mut pasted = false;
        ctx.input_mut(|i| {
            i.events.retain(|event| match event {
                Event::Text(text) | Event::Paste(text) => {
                    typed.push_str(text);
                    pasted |= matches!(event, Event::Paste(_));
                    false
                }
                _ => true,
            });
        });
        let step = arrow_steps(ctx, egui::Modifiers::NONE);
        if step != Vec2::ZERO {
            self.point = Some(self.step_point(point, step));
            self.reveal_point = true;
        }
        // A button that has the keyboard takes Return.
        let free = ctx.memory(|m| m.focused().is_none());
        let (insert, remove, remove_below) = ctx.input_mut(|i| {
            (
                free && i.consume_key(egui::Modifiers::NONE, Key::Enter),
                i.consume_key(egui::Modifiers::NONE, Key::Backspace),
                i.consume_key(egui::Modifiers::NONE, Key::Delete),
            )
        });
        if insert {
            self.insert_space();
        } else if remove {
            self.remove_space();
        } else if remove_below {
            self.remove_space_below();
        }
        let Some(point) = self.point else {
            return;
        };
        if typed.is_empty() || typed.trim().is_empty() {
            return;
        }
        self.start_at(ctx, point, &typed, pasted);
    }

    /// Starts a region at `point` with `typed`: a text region if it begins with `"`,
    /// otherwise a formula, in the mode new ones start in. A formula `pasted` is read as text
    /// mode does, not key by key: `10 m/3 s` divides 10 m, where the key `/` takes only the m.
    fn start_at(&mut self, ctx: &egui::Context, point: Pos2, typed: &str, pasted: bool) {
        let graphical = !typed.starts_with('"') && self.mode == FormulaMode::Graphical;
        let (content, chars) = match typed.strip_prefix('"') {
            Some(rest) => (Content::Text(rest.to_owned()), rest.chars().count()),
            None if graphical => (Content::Math(String::new()), 0),
            // In text mode as typed there, spaced as it is printed.
            None => {
                let text = tidy(typed).unwrap_or_else(|| typed.trim_start().to_owned());
                let chars = text.chars().count();
                (Content::Math(text), chars)
            }
        };
        let id = self.new_id();
        self.group += 1;
        let group = self.group;
        self.clear_selection();
        self.change(Some(group), |state| {
            state
                .worksheet
                .regions
                .push(Region::new(point.x, point.y, content));
            state.ids.push(id);
        });
        self.editing = Some((id, group));
        self.point = None;
        if graphical {
            let mut editor = Editor::default();
            match parse(typed.trim()) {
                Ok(statement) if pasted => {
                    editor.insert_row(typeset::statement(&statement, self.look().imaginary));
                }
                // One that can't be read becomes what its keys make of it.
                _ => editor.type_text(typed),
            }
            self.editor = Some(editor);
            self.store_editor();
        } else {
            ctx.memory_mut(|m| m.request_focus(editor_id(id)));
            caret_to(ctx, editor_id(id), chars);
        }
    }
}

/// The text a formula's tree is kept as, one of a `plot` or a statement: as text mode prints
/// it, or, where it doesn't parse, as the tree is written ([`Row::linear`]).
fn formula_text(root: &Row, plot: bool) -> String {
    if root.is_empty() {
        return String::new();
    }
    let linear = root.linear();
    let printed = if plot {
        parse_graph(&linear).map(|graph| graph.to_string())
    } else {
        parse(&linear).map(|statement| statement.to_string())
    };
    printed.unwrap_or(linear)
}

/// A region laid out to be shown, at 100 %: a formula and its result after it, text, or a
/// plot.
enum Typeset {
    Math {
        formula: Formula,
        result: Option<Box<Formula>>,
    },
    Text(Text),
    /// A plot, and its size.
    Plot(Box<Graphic>, Vec2),
}

impl Typeset {
    /// A formula's tree laid out with `fonts`, with its result if `shown` has one: after
    /// it, or, where the formula asks for a unit after its `=`, its number set between the
    /// two (`v = 50 km/h`, the unit the formula's own); where it asks for the polar form, the
    /// result's magnitude and angle around the formula's `∠`. All is drawn in
    /// `notation`.
    fn math(fonts: &Fonts, rows: &Row, shown: &Shown, notation: Notation) -> Typeset {
        let Shown::Value(value) = shown else {
            return Typeset::Math {
                formula: layout_as(&fonts.math, rows, FONT_SIZE, notation.decimal),
                result: None,
            };
        };
        let equals = rows.nodes.iter().rposition(|n| *n == Node::Char('='));
        let form = parse(&rows.linear())
            .ok()
            .and_then(|s| s.form().cloned())
            .unwrap_or_default();
        let polar = typeset::polar_result(value, notation.imaginary).filter(|_| form.polar);
        match (equals, polar) {
            (Some(equals), Some((magnitude, angle, unit))) => {
                let insets = [(equals, magnitude), (equals + 1, angle)].map(|(after, row)| {
                    (
                        after,
                        layout_as(&fonts.math, &row, FONT_SIZE, notation.decimal),
                    )
                });
                Typeset::Math {
                    formula: layout_with_insets(
                        &fonts.math,
                        rows,
                        FONT_SIZE,
                        notation.decimal,
                        &insets,
                    ),
                    // The value's own unit, where the formula names none.
                    result: unit
                        .filter(|_| form.unit.is_none())
                        .map(|unit| Box::new(layout_unit(&fonts.math, &unit, FONT_SIZE))),
                }
            }
            (Some(equals), None) if form.unit.is_some() => {
                let number = layout_as(
                    &fonts.math,
                    &typeset::result_value(value, notation.imaginary),
                    FONT_SIZE,
                    notation.decimal,
                );
                // A matrix in polar form goes after the `∠`, before the unit.
                let after = equals + usize::from(form.polar);
                Typeset::Math {
                    formula: layout_with_insets(
                        &fonts.math,
                        rows,
                        FONT_SIZE,
                        notation.decimal,
                        &[(after, number)],
                    ),
                    result: None,
                }
            }
            _ => Typeset::Math {
                formula: layout_as(&fonts.math, rows, FONT_SIZE, notation.decimal),
                result: Some(Box::new(layout_as(
                    &fonts.math,
                    &typeset::result(value, notation.imaginary),
                    FONT_SIZE,
                    notation.decimal,
                ))),
            },
        }
    }

    /// A text region's Markdown laid out with `fonts`, its math in
    /// `notation`.
    fn text(fonts: &Fonts, text: &str, notation: Notation) -> Typeset {
        let blocks = markdown::parse(text);
        Typeset::Text(layout_text(fonts, &blocks, FONT_SIZE, notation))
    }

    /// The height of a formula and its result above their baseline.
    fn ascent(formula: &Formula, result: Option<&Formula>) -> f32 {
        result.map_or(formula.ascent, |r| formula.ascent.max(r.ascent))
    }

    /// How far the region's place lies below its top: its (first) baseline; a plot's is at its
    /// top.
    fn baseline(&self) -> f32 {
        match self {
            Typeset::Math { formula, result } => Self::ascent(formula, result.as_deref()),
            Typeset::Text(text) => text.baseline,
            Typeset::Plot(..) => 0.0,
        }
    }

    fn size(&self) -> Vec2 {
        match self {
            Typeset::Math { formula, result } => {
                let result = result.as_deref();
                let descent = result.map_or(formula.descent, |r| formula.descent.max(r.descent));
                vec2(
                    formula.width + result.map_or(0.0, |r| r.width),
                    Self::ascent(formula, result) + descent,
                )
            }
            Typeset::Text(text) => vec2(text.width, text.height),
            Typeset::Plot(_, size) => *size,
        }
    }

    /// What to draw of it in `inks`: a formula, and its result after it, or a text.
    fn parts(&self, inks: &Inks) -> Vec<Part<'_>> {
        match self {
            Typeset::Math { formula, result } => {
                let baseline = Self::ascent(formula, result.as_deref());
                let color = |index| match (formula.in_inset(index), formula.in_unit(index)) {
                    (true, true) => inks.result_unit,
                    (true, false) => inks.result,
                    (false, true) => inks.unit,
                    (false, false) => match formula.in_command(index) {
                        Some(true) => inks.command,
                        Some(false) => inks.error,
                        None => inks.ink,
                    },
                };
                let mut parts = vec![Part::new(&formula.items, vec2(0.0, baseline), color)];
                if let Some(result) = result {
                    let offset = vec2(formula.width, baseline);
                    parts.push(Part::new(&result.items, offset, |index| {
                        if result.in_unit(index) {
                            inks.result_unit
                        } else {
                            inks.result
                        }
                    }));
                }
                parts
            }
            Typeset::Text(text) => vec![Part::new(&text.items, Vec2::ZERO, |index| {
                if text.links.iter().any(|l| l.items.contains(&index)) {
                    inks.link
                } else {
                    inks.ink
                }
            })],
            Typeset::Plot(graphic, _) => {
                let plot = &inks.plot;
                let color = |index: usize| match graphic.inks[index] {
                    Ink::Text => inks.ink,
                    Ink::Number => plot.number,
                    Ink::Grid => plot.grid,
                    Ink::Axis => plot.axis,
                    Ink::Zero => plot.zero,
                    Ink::Curve(color) => plot.curve(color),
                    Ink::Error => inks.error,
                };
                vec![Part::new(&graphic.items, Vec2::ZERO, color)]
            }
        }
    }

    /// Paints it with its left top corner at `at`, `zoom` times as large, in `inks`.
    fn paint(&self, painter: &egui::Painter, at: Pos2, zoom: f32, inks: &Inks) {
        for part in self.parts(inks) {
            paint_items(
                painter,
                part.items,
                at + part.offset * zoom,
                zoom,
                |index| part.colors[index],
            );
        }
    }
}

/// Laid out items of a region, in points at 100 %.
struct Part<'a> {
    items: &'a [Item],
    /// Where their origin is from the region's left top corner.
    offset: Vec2,
    /// The color of each.
    colors: Vec<Color32>,
}

impl Part<'_> {
    fn new(items: &[Item], offset: Vec2, color: impl Fn(usize) -> Color32) -> Part<'_> {
        Part {
            items,
            offset,
            colors: (0..items.len()).map(color).collect(),
        }
    }
}

/// The colors a region is drawn in.
struct Inks {
    ink: Color32,
    /// Units, apart from names: [`Colors::unit`] where units are muted.
    unit: Color32,
    /// A result, dimmed while one that will replace it takes long to calculate.
    result: Color32,
    result_unit: Color32,
    link: Color32,
    /// A backslash with letters that could still become a command.
    command: Color32,
    error: Color32,
    plot: PlotInks,
}

/// The colors a plot is drawn in, besides the ink.
#[derive(Clone, Copy, Debug)]
struct PlotInks {
    number: Color32,
    grid: Color32,
    axis: Color32,
    /// The lines at 0 where no axis is.
    zero: Color32,
    /// Of the curves, in order. Each is 3:1 against the paper or more, and neighbors, and the
    /// first four among each other, can be told apart with impaired color vision too. The last
    /// one, gray, is only for curves that choose it.
    curves: [Color32; COLORS as usize],
}

impl PlotInks {
    /// Of the curves' `color`, from 1.
    fn curve(&self, color: u8) -> Color32 {
        self.curves[usize::from(color - 1)]
    }
}

/// Paints laid out `items` from `origin`, `zoom` times as large, each in the color
/// `color` gives for its index.
pub(crate) fn paint_items(
    painter: &egui::Painter,
    items: &[Item],
    origin: Pos2,
    zoom: f32,
    color: impl Fn(usize) -> Color32,
) {
    let point = |x: f32, y: f32| origin + vec2(x, y) * zoom;
    let rect = |r: &mathgui_layout::Rect| {
        Rect::from_min_max(point(r.left, r.top), point(r.right, r.bottom))
    };
    for (index, item) in items.iter().enumerate() {
        let color = color(index);
        match item {
            Item::Glyph {
                c,
                x,
                baseline,
                size,
                face,
            } => {
                let font = FontId::new(size * zoom, face_family(*face));
                let galley = painter.layout_no_wrap(c.to_string(), font, color);
                // The galley is placed by its left top corner; the glyph by its baseline.
                let offset = galley
                    .rows
                    .first()
                    .and_then(|row| Some(row.pos.to_vec2() + row.row.glyphs.first()?.pos.to_vec2()))
                    .unwrap_or_default();
                painter.galley(point(*x, *baseline) - offset, galley, color);
            }
            Item::Rule(r) => {
                painter.rect_filled(rect(r), 0.0, color);
            }
            Item::Placeholder(r) => {
                painter.rect_stroke(
                    rect(r),
                    0.0,
                    Stroke::new(1.0, color.gamma_multiply(0.5)),
                    StrokeKind::Inside,
                );
            }
            Item::Shape(points) => {
                let points = points.iter().map(|&[x, y]| point(x, y)).collect();
                painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
            }
            Item::Path { points, width } => {
                let points = points.iter().map(|&[x, y]| point(x, y)).collect();
                painter.add(egui::Shape::line(points, Stroke::new(width * zoom, color)));
            }
        }
    }
}

/// The id of the text field of the region `id`.
fn editor_id(id: u64) -> Id {
    Id::unique(("mathgui editor", id))
}

/// A region's text, a formula's or a text region's; none for a picture or a plot.
fn text(region: &Region) -> &str {
    match &region.content {
        Content::Math(text) | Content::Text(text) => text,
        Content::Picture(_) | Content::Plot(_) => "",
    }
}

/// Shift with Up and Down in a formula edited as text, the text field `id` holding `text`:
/// they widen the selection a level and take that back, as in graphical mode (see [`parts`]).
/// `levels` holds the selections gone through.
fn text_mode_levels(
    ctx: &egui::Context,
    id: Id,
    text: &str,
    levels: &mut Levels<(Id, Range<usize>)>,
) {
    let pressed = |key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, key));
    let (up, down) = (pressed(Key::ArrowUp), pressed(Key::ArrowDown));
    if !up && !down {
        return;
    }
    let state = TextEditState::load(ctx, id).unwrap_or_default();
    let Some(range) = state.cursor.char_range() else {
        return;
    };
    let [start, end] = range.sorted_cursors().map(|c| usize::from(c.index));
    let now = (id, start..end);
    let selected = if up {
        parts::widen_text(text, start..end).inspect(|wider| levels.widen(now, (id, wider.clone())))
    } else {
        levels.narrow(&now).map(|(_, narrower)| narrower)
    };
    if let Some(selected) = selected {
        select_chars(ctx, id, selected);
    }
}

/// Selects in the formula `text`, shown in a text field as `output`: with a double-click the
/// operand under the pointer, with a triple-click all of it.
fn select_clicked_operand(
    ctx: &egui::Context,
    output: &egui::text_edit::TextEditOutput,
    text: &str,
) {
    let response = &output.response.response;
    if !response.double_clicked() && !response.triple_clicked() {
        return;
    }
    let galley = &output.galley;
    let selected = if response.triple_clicked() {
        Some(0..text.chars().count())
    } else {
        response.interact_pointer_pos().and_then(|p| {
            let p = p - output.galley_pos;
            let at = galley.cursor_from_pos(p);
            let after = p.x > galley.pos_from_cursor(at).min.x;
            parts::operand_at_text(text, at.index.into(), after)
        })
    };
    if let Some(range) = selected {
        select_chars(ctx, response.id, range);
        ctx.request_repaint();
    }
}

/// Spaces the formula `text`, typed as text in the field `id`, as `tidy` prints it, where
/// only spaces change (see [`tidy`]); the caret and selection stay by the same characters. Not
/// right after a space typed, which what comes next may need.
fn tidy_text(
    ctx: &egui::Context,
    id: Id,
    text: &mut String,
    tidy: impl Fn(&str) -> Option<String>,
) {
    let Some(tidied) = tidy(text) else {
        return;
    };
    if tidied == *text {
        return;
    }
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    let after_space = state.cursor.char_range().is_some_and(|range| {
        let at = usize::from(range.primary.index);
        let before = at.checked_sub(1).and_then(|i| text.chars().nth(i));
        before.is_some_and(char::is_whitespace)
    });
    if after_space {
        return;
    }
    if let Some(range) = state.cursor.char_range() {
        // A place in the text as the number of characters before it that are no spaces,
        // and back, right after the last of them.
        let solid =
            |text: &str, at: usize| text.chars().take(at).filter(|c| !c.is_whitespace()).count();
        let place = |count: usize| {
            if count == 0 {
                return 0;
            }
            tidied
                .chars()
                .enumerate()
                .filter(|(_, c)| !c.is_whitespace())
                .nth(count - 1)
                .map_or(tidied.chars().count(), |(i, _)| i + 1)
        };
        let moved = |c: CCursor| CCursor::new(place(solid(text, c.index.into())));
        state.cursor.set_char_range(Some(CCursorRange::two(
            moved(range.secondary),
            moved(range.primary),
        )));
        state.store(ctx, id);
    }
    *text = tidied;
}

/// Text mode's `text` laid out in `font` on one line in `inks`: its units
/// ([`parts::unit_chars`]) and commands that aren't finished in their own.
fn colored(text: &str, font: &FontId, inks: &Inks) -> egui::text::LayoutJob {
    let mut colors = vec![inks.ink; text.chars().count()];
    for range in parts::unit_chars(text) {
        colors[range].fill(inks.unit);
    }
    for (range, begins) in commands::unfinished(text) {
        colors[range].fill(if begins { inks.command } else { inks.error });
    }
    let mut job = egui::text::LayoutJob::default();
    let mut rest = text;
    for run in colors.chunk_by(|a, b| a == b) {
        let end = rest.char_indices().nth(run.len());
        let (part, after) = rest.split_at(end.map_or(rest.len(), |(i, _)| i));
        job.append(part, 0.0, egui::TextFormat::simple(font.clone(), run[0]));
        rest = after;
    }
    if text.is_empty() {
        job.append("", 0.0, egui::TextFormat::simple(font.clone(), inks.ink));
    }
    job
}

/// The characters of `text` selected in the text field `id` that holds it; its end, if the
/// field has no caret yet.
fn selected_chars(ctx: &egui::Context, id: Id, text: &str) -> Range<usize> {
    let chars = text.chars().count();
    TextEditState::load(ctx, id)
        .and_then(|state| state.cursor.char_range())
        .map_or(chars..chars, |range| {
            let [start, end] = range
                .sorted_cursors()
                .map(|c| usize::from(c.index).min(chars));
            start..end
        })
}

/// `text` with `new` in place of its characters `chars`.
fn replaced(text: &str, chars: Range<usize>, new: &str) -> String {
    let byte = |c: usize| text.char_indices().nth(c).map_or(text.len(), |(b, _)| b);
    let (start, end) = (byte(chars.start), byte(chars.end));
    format!("{}{new}{}", &text[..start], &text[end..])
}

/// Puts the caret of the text field `id` after its `chars`th character.
fn caret_to(ctx: &egui::Context, id: Id, chars: usize) {
    select_chars(ctx, id, chars..chars);
}

/// Selects `chars` in the text field `id`.
fn select_chars(ctx: &egui::Context, id: Id, chars: Range<usize>) {
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    let range = CCursorRange::two(CCursor::new(chars.start), CCursor::new(chars.end));
    state.cursor.set_char_range(Some(range));
    state.store(ctx, id);
}

/// How far the baseline of a line set in `font` lies below the line's top.
fn baseline(ui: &Ui, font: &FontId) -> f32 {
    let galley = ui
        .painter()
        .layout_no_wrap("x".to_owned(), font.clone(), Color32::WHITE);
    galley
        .rows
        .first()
        .and_then(|row| Some(row.pos.y + row.row.glyphs.first()?.pos.y))
        .unwrap_or(0.0)
}

/// `at` on the grid.
fn snap(at: Pos2) -> Pos2 {
    pos2((at.x / GRID).round() * GRID, (at.y / GRID).round() * GRID)
}

/// Marks what is at fault in a formula with a wavy line under it, from just below `start` to
/// `end` across.
fn paint_fault(painter: &egui::Painter, start: Pos2, end: f32, zoom: f32, color: Color32) {
    /// Half a wave, and how far it goes up and down from its middle.
    const HALF: f32 = 2.5;
    const HEIGHT: f32 = 1.1;
    /// The least a mark is long: a narrow character's would be a dot.
    const LEAST: f32 = 4.0 * HALF;
    let short = (LEAST * zoom - (end - start.x)).max(0.0);
    let (from, to) = (start.x - short / 2.0, end + short / 2.0);
    let middle = start.y + 2.5 * zoom;
    let steps = (to - from) / (HALF * zoom / 4.0);
    let points = (0..=steps.round() as usize)
        .map(|i| {
            let x = (i as f32 / steps.round() * (to - from)).min(to - from);
            let wave = (x / (HALF * zoom) * std::f32::consts::PI).sin();
            pos2(from + x, middle - wave * HEIGHT * zoom)
        })
        .collect();
    let stroke = Stroke::new((1.1 * zoom).max(1.0), color);
    painter.add(egui::Shape::line(points, stroke));
}

/// The outline of a formula or text, hovered, selected, or edited, at the outside of the edge
/// around it (`outer`), so that it leaves room around what it holds.
fn draw_outline(painter: &egui::Painter, outer: Rect, zoom: f32, color: Color32) {
    let stroke = Stroke::new(1.0, color);
    painter.rect_stroke(outer, ROUNDED * zoom, stroke, StrokeKind::Inside);
}

/// The tooltip that says what is wrong with the plot around `outer`, while `response` is
/// pointed at: below the region, or above it where the window has no room below.
fn error_tooltip(response: &egui::Response, outer: Rect, message: &str) {
    egui::Tooltip::for_enabled(&response.clone().with_new_rect(outer)).show(|ui| ui.label(message));
}

/// Shows what is wrong with formula `id` as [`error_tooltip`] does, but as long as this is
/// called; it keeps no other tooltip from showing.
fn show_error(id: u64, response: &egui::Response, message: &str) {
    egui::Tooltip::for_widget(response)
        .popup
        // The same while the formula is pointed at and edited, so that it stays as it is.
        .id(Id::unique(("mathgui error", id)))
        .interactable(false)
        .show(|ui| {
            ui.style_mut().interaction.selectable_labels = false;
            ui.label(message)
        });
}

/// The worksheet's colors: paper, its edge, the text, errors, links and the
/// outlines of the region edited and the one under the mouse.
struct Colors {
    paper: Color32,
    edge: Color32,
    ink: Color32,
    /// Units, muted: at least 4.5:1 against the paper still, and against the highlights.
    unit: Color32,
    /// Behind the formulas highlighted, in the order of [`Highlight::ALL`].
    highlights: [Color32; Highlight::ALL.len()],
    error: Color32,
    link: Color32,
    active: Color32,
    hover: Color32,
    grid: Color32,
    /// The lines at the margins.
    margin: Color32,
    plot: PlotInks,
}

impl Colors {
    /// White paper with black ink in light mode, a dark gray page with light ink in dark
    /// mode.
    fn new(ctx: &egui::Context) -> Colors {
        let dark = ctx.global_style().visuals.dark_mode;
        let accent = theme::accent(ctx);
        if dark {
            Colors {
                paper: Color32::from_gray(32),
                edge: Color32::from_gray(60),
                ink: Color32::from_gray(235),
                unit: Color32::from_gray(162),
                highlights: [
                    Color32::from_rgb(60, 52, 10),
                    Color32::from_rgb(82, 34, 44),
                    Color32::from_rgb(27, 54, 84),
                    Color32::from_rgb(31, 58, 20),
                ],
                error: Color32::from_rgb(255, 110, 100),
                link: Color32::from_rgb(110, 170, 255),
                active: accent,
                hover: Color32::from_gray(90),
                grid: Color32::from_gray(40),
                margin: Color32::from_gray(64),
                plot: PlotInks {
                    number: Color32::from_gray(165),
                    grid: Color32::from_gray(50),
                    axis: Color32::from_gray(175),
                    zero: Color32::from_gray(80),
                    curves: [
                        Color32::from_rgb(0x22, 0x68, 0xf0),
                        Color32::from_rgb(0xe7, 0x66, 0x24),
                        Color32::from_rgb(0x00, 0xa8, 0x88),
                        Color32::from_rgb(0xa3, 0x8d, 0xd6),
                        Color32::from_rgb(0xd2, 0x8e, 0x05),
                        Color32::from_rgb(0xe2, 0x4d, 0x8b),
                        Color32::from_rgb(0x0c, 0x9d, 0x1d),
                        Color32::from_rgb(0xf3, 0x6b, 0x72),
                        Color32::from_gray(140),
                    ],
                },
            }
        } else {
            Colors::light(accent)
        }
    }

    fn highlight(&self, color: Highlight) -> Color32 {
        self.highlights[color as usize]
    }

    /// Those of light mode, also a PDF's.
    fn light(accent: Color32) -> Colors {
        Colors {
            paper: Color32::WHITE,
            edge: Color32::from_gray(200),
            ink: Color32::from_gray(10),
            unit: Color32::from_gray(100),
            highlights: [
                Color32::from_rgb(255, 241, 160),
                Color32::from_rgb(255, 220, 224),
                Color32::from_rgb(210, 231, 255),
                Color32::from_rgb(208, 242, 194),
            ],
            error: Color32::from_rgb(200, 30, 30),
            link: Color32::from_rgb(20, 90, 200),
            active: accent,
            hover: Color32::from_gray(190),
            grid: Color32::from_gray(242),
            margin: Color32::from_gray(210),
            plot: PlotInks {
                number: Color32::from_gray(90),
                grid: Color32::from_gray(228),
                axis: Color32::from_gray(70),
                zero: Color32::from_gray(190),
                curves: [
                    Color32::from_rgb(0x00, 0x6a, 0xa5),
                    Color32::from_rgb(0xd4, 0x54, 0x1a),
                    Color32::from_rgb(0x08, 0x9e, 0x73),
                    Color32::from_rgb(0x70, 0x3d, 0xff),
                    Color32::from_rgb(0xa8, 0x7a, 0x00),
                    Color32::from_rgb(0xd4, 0x50, 0x8f),
                    Color32::from_rgb(0x14, 0x96, 0x27),
                    Color32::from_rgb(0xa5, 0x25, 0x42),
                    Color32::from_gray(118),
                ],
            },
        }
    }
}

/// The grid regions snap to over `page`, in thin lines of `color`: every [`GRID`] points,
/// or every few where those would lie closer than [`GRID_SPACING`] on the screen.
fn draw_grid(painter: &egui::Painter, page: Rect, zoom: f32, color: Color32) {
    let mut step = GRID * zoom;
    while step < GRID_SPACING {
        step *= 2.0;
    }
    let stroke = Stroke::new(1.0, color);
    // Inside the page's edge, which the paper's outline draws.
    let (xs, ys) = (page.x_range().shrink(0.5), page.y_range().shrink(0.5));
    let mut x = page.left() + step;
    while x < page.right() - 0.5 {
        painter.vline(x, ys, stroke);
        x += step;
    }
    let mut y = page.top() + step;
    while y < page.bottom() - 0.5 {
        painter.hline(xs, y, stroke);
        y += step;
    }
}
