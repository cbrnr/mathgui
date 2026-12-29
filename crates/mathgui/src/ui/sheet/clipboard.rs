//! Cutting, copying, pasting and duplicating the regions selected. The clipboard has them
//! as a worksheet file does, as text, so other worksheets take them.

use eframe::egui::{self, Event, Pos2, Vec2, vec2};
use mathgui_core::worksheet::{Content, Region, Worksheet};

use super::selection::{moved, put};
use super::{GRID, Sheet};

/// How far beside regions their copies go.
const BESIDE: Vec2 = vec2(2.0 * GRID, 2.0 * GRID);

impl Sheet {
    /// Copies or cuts the regions selected, and pastes regions, as this frame's events ask.
    pub(super) fn clipboard_keys(&mut self, ctx: &egui::Context) {
        let selected = !self.selected().is_empty();
        let (mut copy, mut cut) = (false, false);
        let mut pasted = Vec::new();
        ctx.input_mut(|i| {
            i.events.retain(|event| {
                match event {
                    Event::Copy if selected => copy = true,
                    Event::Cut if selected => cut = true,
                    Event::Paste(text) => match Worksheet::read(text) {
                        Ok(worksheet) => pasted.push(worksheet.regions),
                        Err(_) => return true,
                    },
                    _ => return true,
                }
                false
            });
        });
        if copy || cut {
            ctx.copy_text(self.selected_regions().write());
        }
        if cut {
            self.remove_selected();
        }
        for regions in pasted {
            self.end_empty_marquee();
            self.paste(regions);
        }
    }

    /// Pastes the text of regions, not the file's text the clipboard has them as, into the
    /// region edited: into a formula the first formula's, into text all of it.
    pub(super) fn paste_into_region(&self, ctx: &egui::Context) {
        let math = self.text_mode().is_some();
        ctx.input_mut(|i| {
            for event in &mut i.events {
                let Event::Paste(text) = event else {
                    continue;
                };
                let Ok(worksheet) = Worksheet::read(text) else {
                    continue;
                };
                let texts: Vec<&str> = worksheet
                    .regions
                    .iter()
                    .filter_map(|region| match &region.content {
                        Content::Math(text) => Some(text.as_str()),
                        Content::Text(text) if !math => Some(text.as_str()),
                        Content::Text(_) | Content::Picture(_) | Content::Plot(_) => None,
                    })
                    .collect();
                *text = if math {
                    texts.first().copied().unwrap_or_default().to_owned()
                } else {
                    texts.join("\n")
                };
            }
        });
    }

    /// Puts copies of the regions selected beside them, selected in their place.
    pub fn duplicate(&mut self) {
        let copies = self.selected_regions().regions;
        self.add(copies, BESIDE);
    }

    /// The regions selected, as a worksheet of their own.
    fn selected_regions(&self) -> Worksheet {
        let regions = &self.state.worksheet.regions;
        Worksheet {
            regions: self
                .selected()
                .into_iter()
                .map(|index| regions[index].clone())
                .collect(),
            ..Worksheet::default()
        }
    }

    /// Puts `regions` on the page, selected: the first line of them at the insertion point
    /// (a picture's top at the caret's), or, unless the user put it somewhere, where they were
    /// copied, beside any regions there.
    fn paste(&mut self, regions: Vec<Region>) {
        let left = regions.iter().map(|r| r.x).fold(f32::INFINITY, f32::min);
        let by = match self.point.filter(|_| !self.at_beginning()) {
            Some(point) => {
                let lift = point.y - self.picture_place(point).y;
                let first = regions
                    .iter()
                    .map(|r| match r.content {
                        Content::Picture(_) | Content::Plot(_) => r.y + lift,
                        Content::Math(_) | Content::Text(_) => r.y,
                    })
                    .fold(f32::INFINITY, f32::min);
                point - Pos2::new(left, first)
            }
            None => {
                let taken = |by: Vec2| {
                    regions.iter().any(|new| {
                        let there = &self.state.worksheet.regions;
                        there
                            .iter()
                            .any(|r| (r.x, r.y) == (new.x + by.x, new.y + by.y))
                    })
                };
                // Each step goes further down, so this ends below the last region.
                let mut by = Vec2::ZERO;
                while taken(by) {
                    by += BESIDE;
                }
                by
            }
        };
        self.add(regions, by);
    }

    /// Adds `regions` moved by `by`, as one change, and selects them.
    fn add(&mut self, regions: Vec<Region>, by: Vec2) {
        if regions.is_empty() {
            return;
        }
        let ids: Vec<u64> = regions.iter().map(|_| self.new_id()).collect();
        let from: Vec<(u64, Pos2)> = ids
            .iter()
            .zip(&regions)
            .map(|(&id, r)| (id, Pos2::new(r.x, r.y)))
            .collect();
        self.point = None;
        self.clear_selection();
        self.change(None, |state| {
            state.worksheet.regions.extend(regions);
            state.ids.extend(&ids);
            let to = moved(state, &from, by);
            put(state, &to);
        });
        self.reveal = ids.first().copied();
        self.selected = ids;
    }
}
