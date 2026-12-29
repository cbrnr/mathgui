//! The header and the footer of the pages (see [`mathgui_core::headers`]): their texts shown
//! on each page, below its regions, and edited in place on one of them.
//!
//! Insert → Header and Footer, a double-click on the page near its top or bottom edge, and a
//! click on a text shown there edit it. The pointer near the edge outlines the place a
//! double-click edits. While one is edited, the three places beside each other are outlined,
//! for a click or Tab to go to; Return and Esc end it. Edited, a text shows its fields as
//! they are written, `{page}`.

use eframe::egui::{
    self, Align, Align2, Context, CursorIcon, FontId, Id, Key, Modifiers, Pos2, Rect, Sense,
    TextEdit, Ui, Vec2, pos2, vec2,
};
use mathgui_core::headers::{Edge, Field, Side, Slot, Values, filled};
use mathgui_core::markdown::{Block, Inline};
use mathgui_core::worksheet::Worksheet;
use mathgui_layout::layout_text;

use super::{Colors, EDGE, MARGIN, Sheet, Shown, Typeset, baseline, caret_to, draw_outline};

/// The size of headers and footers at 100 %, in points.
const SIZE: f32 = 12.0;

/// How far the header's baseline is below the page's top, and the footer's above the end of
/// its lines.
const FROM_EDGE: f32 = 40.0;

/// How far from the page's top or end a double-click still edits the header or footer.
const REACH: f32 = 56.0;

/// The text of a header or footer being edited.
#[derive(Clone, Copy, Debug)]
pub(super) struct Edited {
    pub slot: Slot,
    /// The page it is edited on, from 0.
    page: usize,
    /// The group its typing is undone in.
    pub group: u64,
}

/// The id of the text field of `slot`.
pub(super) fn slot_id(slot: Slot) -> Id {
    Id::unique(("mathgui header", slot))
}

/// Where the line of the header or footer is on the pages of `worksheet`: its left and
/// right end, and its baseline.
fn line(worksheet: &Worksheet, edge: Edge) -> (f32, f32, f32) {
    let y = match edge {
        Edge::Header => FROM_EDGE,
        Edge::Footer => worksheet.page_size.length() - FROM_EDGE,
    };
    let (start, end) = worksheet.between_margins();
    (start, end, y)
}

/// The left end of what is `width` wide in `slot`, on the pages of `worksheet`.
fn left(worksheet: &Worksheet, slot: Slot, width: f32) -> f32 {
    let (left, right, _) = line(worksheet, slot.edge);
    match slot.side {
        Side::Left => left,
        Side::Center => (left + right - width) / 2.0,
        Side::Right => right - width,
    }
}

/// Today's date, `2026-12-27`.
pub(super) fn today() -> String {
    jiff::ZonedDateTime::now().date().to_string()
}

impl Sheet {
    /// What headers and footers name the worksheet.
    pub fn set_title(&mut self, title: &str) {
        if self.title != title {
            title.clone_into(&mut self.title);
        }
    }

    /// The place in the header or footer being edited.
    pub fn header_edited(&self) -> Option<Slot> {
        self.header.map(|edited| edited.slot)
    }

    /// The text in `slot`, as it is written.
    pub(super) fn header_text(&self, slot: Slot) -> &str {
        let headers = &self.state.worksheet.headers;
        headers.get(&slot).map_or("", String::as_str)
    }

    /// The last page with something on it (from 0), the regions reaching down to `bottoms`:
    /// the last one of the PDF file. The paper is a little longer than its lines.
    pub(super) fn last_used(&self, bottoms: impl Iterator<Item = f32>) -> usize {
        let worksheet = &self.state.worksheet;
        let size = self.page_size();
        let past = size.height() - size.length();
        let regions = worksheet.regions.iter().map(|region| region.y);
        regions
            .chain(bottoms.map(|bottom| bottom - past))
            .map(|y| worksheet.page_of(y))
            .max()
            .unwrap_or(0)
    }

    /// The last page with something on it, as the regions were last drawn.
    pub(super) fn last_drawn(&self) -> usize {
        self.last_used(self.drawn.iter().map(|drawn| drawn.extent.bottom()))
    }

    /// How many pages there are up to the last with something on it, as they were last drawn.
    pub fn used_pages(&self) -> usize {
        self.last_drawn() + 1
    }

    /// The text in `slot` laid out for a page with `values`, and where its left top corner
    /// is on it; none for an empty one.
    pub(super) fn lay_header(&self, slot: Slot, values: &Values<'_>) -> Option<(Pos2, Typeset)> {
        let text = self.header_text(slot);
        if text.trim().is_empty() {
            return None;
        }
        let blocks = [Block::Line(filled(text, values))];
        let laid = Typeset::Text(layout_text(
            &self.fonts,
            &blocks,
            SIZE,
            self.look().notation(),
        ));
        let worksheet = &self.state.worksheet;
        let (_, _, y) = line(worksheet, slot.edge);
        let at = pos2(left(worksheet, slot, laid.size().x), y - laid.baseline());
        Some((at, laid))
    }

    /// Edits the header or footer on the page in sight: where the caret or the selection is
    /// if that is, or else in the middle of the window. At the first text there is, or in the
    /// center.
    pub fn edit_header(&mut self, ctx: &Context, edge: Edge) {
        let slots = Side::ALL.map(|side| Slot { edge, side });
        let slot = slots
            .into_iter()
            .find(|&slot| !self.header_text(slot).is_empty());
        let center = Slot {
            edge,
            side: Side::Center,
        };
        self.start_header(ctx, slot.unwrap_or(center), self.page_in_sight());
    }

    /// The page a header or footer asked for from the menus is edited on.
    pub(super) fn page_in_sight(&self) -> usize {
        let sight = self.page_at(self.area.min)..=self.page_at(self.area.max);
        self.space_line()
            .map(|y| self.state.worksheet.page_of(y))
            .or(self.header.map(|edited| edited.page))
            .filter(|page| sight.contains(page))
            .unwrap_or_else(|| self.page_at(self.area.center()))
    }

    /// Starts editing the text in `slot` on `page`, the caret at its end.
    fn start_header(&mut self, ctx: &Context, slot: Slot, page: usize) {
        self.deselect(ctx);
        self.group += 1;
        self.header = Some(Edited {
            slot,
            page,
            group: self.group,
        });
        self.reveal_header = true;
        ctx.memory_mut(|m| m.request_focus(slot_id(slot)));
        caret_to(ctx, slot_id(slot), self.header_text(slot).chars().count());
    }

    /// Ends the editing of a header or footer.
    pub(super) fn end_header(&mut self, ctx: &Context) {
        let Some(Edited { slot, group, .. }) = self.header.take() else {
            return;
        };
        ctx.memory_mut(|m| m.surrender_focus(slot_id(slot)));
        let text = self.header_text(slot);
        if text.trim() != text {
            let text = text.trim().to_owned();
            self.change(Some(group), |state| state.worksheet.set_header(slot, &text));
        }
    }

    /// Puts `field` into the header or footer edited, at its caret. Without one, edits the
    /// place where the field usually goes, with the field after the text there, unless it is
    /// there already.
    pub fn insert_field(&mut self, ctx: &Context, field: Field) {
        let written = field.text();
        if let Some(Edited { slot, group, .. }) = self.header {
            self.insert_into_header(ctx, slot, group, written, 0);
            return;
        }
        let slot = field.home();
        self.start_header(ctx, slot, self.page_in_sight());
        let text = self.header_text(slot);
        if text.contains(written) {
            return;
        }
        let before = match field {
            _ if text.is_empty() => "",
            Field::Pages => " / ",
            _ => " ",
        };
        let text = format!("{before}{written}");
        self.insert_into_header(ctx, slot, self.group, &text, 0);
    }

    /// Inserts `text` into the text edited in `slot`, in place of its selection, the caret
    /// `back` characters before its end, as part of the typing of `group`.
    pub(super) fn insert_into_header(
        &mut self,
        ctx: &Context,
        slot: Slot,
        group: u64,
        text: &str,
        back: usize,
    ) {
        let id = slot_id(slot);
        let old = self.header_text(slot);
        let selected = super::selected_chars(ctx, id, old);
        let caret = selected.start + text.chars().count() - back;
        let new = super::replaced(old, selected, text);
        self.change(Some(group), |state| state.worksheet.set_header(slot, &new));
        ctx.memory_mut(|m| m.request_focus(id));
        caret_to(ctx, id, caret);
    }

    /// The place in the header or footer a double-click at `at` on the screen edits, and its
    /// page: none unless that is on a page near its top or bottom edge.
    fn header_at(&self, at: Pos2) -> Option<(Slot, usize)> {
        if !self.on_paper(at) {
            return None;
        }
        let page = self.page_at(at);
        let on_page = (at - self.paper_rect(page).min) / self.zoom;
        let size = self.page_size();
        let edge = if on_page.y < REACH {
            Edge::Header
        } else if on_page.y > size.length() - REACH {
            Edge::Footer
        } else {
            return None;
        };
        let (left, right, _) = line(&self.state.worksheet, edge);
        let side = match (on_page.x - left) / (right - left) {
            x if x < 1.0 / 3.0 => Side::Left,
            x if x < 2.0 / 3.0 => Side::Center,
            _ => Side::Right,
        };
        Some((Slot { edge, side }, page))
    }

    /// Edits the header or footer if `at` on the screen, double-clicked, is on a page near
    /// its top or bottom edge. Whether it is.
    pub(super) fn double_click_header(&mut self, ctx: &Context, at: Pos2) -> bool {
        let Some((slot, page)) = self.header_at(at) else {
            return false;
        };
        self.start_header(ctx, slot, page);
        true
    }

    /// Shows the headers and footers of the pages in sight, and the text edited, on its page
    /// wherever that is, so that it keeps the keyboard. The place at `pointer`, on the page's
    /// empty space, is outlined.
    pub(super) fn show_headers(&mut self, ui: &mut Ui, pointer: Option<Pos2>, colors: &Colors) {
        if let Some(edited) = &mut self.header {
            edited.page = edited.page.min(self.pages.saturating_sub(1));
        }
        self.header_tab(ui.ctx());
        let pointed = pointer.and_then(|at| self.header_at(at));
        let none = self.header.is_none() && self.state.worksheet.headers.is_empty();
        if none && pointed.is_none() {
            return;
        }
        let sight = ui.clip_rect();
        let in_sight = self.page_at(sight.min)..=self.page_at(sight.max);
        let edited = self.header.map(|edited| edited.page);
        let beyond = edited.filter(|page| !in_sight.contains(page));
        let (last, date) = (self.last_drawn(), today());
        let title = self.title.clone();
        for page in in_sight.chain(beyond) {
            // A page at the end still empty counts too, as it will once something is on it.
            let values = Values {
                page: page + 1,
                pages: last.max(page) + 1,
                title: &title,
                date: &date,
            };
            for edge in Edge::ALL {
                for side in Side::ALL {
                    let slot = Slot { edge, side };
                    match self.header {
                        Some(edited) if edited.page == page && edited.slot == slot => {
                            self.edited_header(ui, edited, colors);
                        }
                        _ => {
                            let pointed = pointed == Some((slot, page));
                            self.typeset_header(ui, slot, &values, pointed, colors);
                        }
                    }
                }
            }
        }
    }

    /// Tab and Shift+Tab go from the text edited to the next place beside it.
    fn header_tab(&mut self, ctx: &Context) {
        let Some(Edited { slot, page, .. }) = self.header else {
            return;
        };
        if !ctx.memory(|m| m.has_focus(slot_id(slot))) {
            return;
        }
        // First, as egui takes a key with Shift for the key without, too.
        let step = ctx.input_mut(|i| {
            if i.consume_key(Modifiers::SHIFT, Key::Tab) {
                2
            } else {
                usize::from(i.consume_key(Modifiers::NONE, Key::Tab))
            }
        });
        if step > 0 {
            let side = Side::ALL[(slot.side as usize + step) % 3];
            self.start_header(ctx, Slot { side, ..slot }, page);
        }
    }

    /// The box of `slot` on `page` on the screen, for text `width` wide on it: a third of
    /// the line, or as wide as the text.
    fn header_box(&self, slot: Slot, page: usize, width: f32) -> Rect {
        let worksheet = &self.state.worksheet;
        let (start, end, y) = line(worksheet, slot.edge);
        let width = ((end - start) / 3.0 - 2.0 * EDGE).max(width);
        let height = 1.4 * SIZE;
        let at = vec2(left(worksheet, slot, width), y - SIZE);
        Rect::from_min_size(
            self.paper_rect(page).min + at * self.zoom,
            vec2(width, height) * self.zoom,
        )
    }

    /// The text in `slot` as a page with `values` shows it. A click on it, or in its box
    /// while a text beside it is edited, edits it; a click on a link opens it. Its box is
    /// outlined then, and with the pointer on the text or near it (`pointed`).
    fn typeset_header(
        &mut self,
        ui: &Ui,
        slot: Slot,
        values: &Values<'_>,
        pointed: bool,
        colors: &Colors,
    ) {
        let zoom = self.zoom;
        let page = values.page - 1;
        let beside = self
            .header
            .is_some_and(|edited| edited.page == page && edited.slot.edge == slot.edge);
        let laid = self.lay_header(slot, values);
        let width = laid.as_ref().map_or(0.0, |(_, laid)| laid.size().x);
        let around = self.header_box(slot, page, width);
        if laid.is_none() && !beside {
            // No widget: a click here is still the page's.
            if pointed {
                draw_outline(ui.painter(), around.expand(EDGE * zoom), zoom, colors.hover);
            }
            return;
        }
        let origin = self.paper_rect(page).min;
        let text = laid.as_ref().map(|(at, laid)| {
            Rect::from_min_size(origin + at.to_vec2() * zoom, laid.size() * zoom)
        });
        let rect = match text {
            Some(rect) if !beside => rect,
            _ => around,
        };
        let outer = rect.expand(EDGE * zoom);
        let response = ui.interact(
            outer,
            Id::unique(("mathgui header shown", slot, page)),
            Sense::click(),
        );
        let shown = plain(&filled(self.header_text(slot), values));
        let label = format!("{} {}: {shown}", slot.edge.name(), slot.side.name());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &label));
        let link = text.and_then(|text| {
            let (_, Typeset::Text(laid)) = laid.as_ref()? else {
                return None;
            };
            let at = (response.hover_pos()? - text.min) / zoom;
            laid.link_at(at.x, at.y).map(|link| link.url.clone())
        });
        if response.hovered() {
            ui.ctx().set_cursor_icon(if link.is_some() {
                CursorIcon::PointingHand
            } else {
                CursorIcon::Text
            });
        }
        if beside || pointed || response.hovered() {
            draw_outline(ui.painter(), around.expand(EDGE * zoom), zoom, colors.hover);
        }
        if let (Some(text), Some((_, laid))) = (text, &laid) {
            let inks = self.inks(&Shown::Nothing, colors);
            laid.paint(ui.painter(), text.min, zoom, &inks);
        }
        if response.clicked() {
            match link {
                Some(url) => ui.ctx().open_url(egui::OpenUrl::new_tab(url)),
                None => self.start_header(ui.ctx(), slot, page),
            }
        }
    }

    /// The text field of the text edited.
    fn edited_header(&mut self, ui: &mut Ui, edited: Edited, colors: &Colors) {
        let zoom = self.zoom;
        let ctx = ui.ctx().clone();
        let Edited { slot, page, group } = edited;
        let id = slot_id(slot);
        let mut text = self.header_text(slot).to_owned();
        let font = FontId::proportional(SIZE * zoom);
        let galley = ui
            .painter()
            .layout_no_wrap(text.clone(), font.clone(), colors.ink);
        let around = self.header_box(slot, page, galley.size().x / zoom + 2.0);
        // Its baseline where the text's is shown.
        let (_, _, y) = line(&self.state.worksheet, slot.edge);
        let top = self.paper_rect(page).top() + y * zoom - baseline(ui, &font);
        let rect = Rect::from_min_size(
            pos2(around.left(), top),
            vec2(around.width(), galley.size().y),
        );
        let outer = around.expand(EDGE * zoom);
        let align = match slot.side {
            Side::Left => Align::Min,
            Side::Center => Align::Center,
            Side::Right => Align::Max,
        };
        let mut unwrapped = |ui: &Ui, text: &dyn egui::TextBuffer, _wrap_width: f32| {
            let text = text.as_str().to_owned();
            ui.fonts_mut(|f| f.layout_no_wrap(text, font.clone(), colors.ink))
        };
        let editor = TextEdit::singleline(&mut text)
            .id(id)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .font(font.clone())
            .text_color(colors.ink)
            .layouter(&mut unwrapped)
            .align(Align2([align, Align::Min]))
            .desired_width(rect.width())
            .clip_text(false);
        let place = egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(Align::Min));
        let response = ui
            .scope_builder(place, |ui| editor.show(ui))
            .inner
            .response
            .response;
        draw_outline(ui.painter(), outer, zoom, colors.active);
        if std::mem::take(&mut self.reveal_header) {
            ui.scroll_to_rect(outer.expand2(Vec2::splat(MARGIN)), None);
        }
        if response.changed() {
            self.change(Some(group), |state| state.worksheet.set_header(slot, &text));
        }
        let kept = self.pressed_outside(&ctx);
        if kept && !response.has_focus() {
            ctx.memory_mut(|m| m.request_focus(id));
        }
        if !kept && !self.away && !response.has_focus() {
            self.end_header(&ctx);
        }
    }
}

/// The text of `line` alone, for screen readers.
fn plain(line: &[Inline]) -> String {
    line.iter()
        .map(|inline| match inline {
            Inline::Text { text, .. }
            | Inline::Code(text)
            | Inline::Math(text)
            | Inline::Link { text, .. } => text.as_str(),
        })
        .collect()
}
