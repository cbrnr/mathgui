//! Keys that wait for the next one, as the system composes text: on many keyboards `^` is a
//! dead key, for the letters with a circumflex. A formula has none of these, and there `^`
//! takes effect as it is pressed, as on keyboards where it is a key as any other.
//!
//! macOS hands over a dead key only as text being composed ([`ImeEvent`]), and only to what
//! takes such text ([`accept`]).

use eframe::egui::{self, Event, ImeEvent, Rect};

/// Makes the `^` being composed one that is typed, for a formula, and ends its composition, so
/// that the next key is itself (`x^e`, not `xê`). With `all`, for what isn't a text field of
/// egui's, other composed text is typed too once it is complete.
pub fn type_circumflex(ctx: &egui::Context, all: bool) {
    let typed = ctx.input_mut(|i| type_events(&mut i.events, all));
    if typed {
        ctx.memory_mut(|m| m.interrupt_ime());
        discard();
    }
}

/// Does so with `events`. Whether there was a `^`.
fn type_events(events: &mut Vec<Event>, all: bool) -> bool {
    let mut typed = false;
    // Whether the text composed now begins with a `^` typed already: the next key can come in
    // the same frame, before the composition was ended.
    let mut open = false;
    events.retain_mut(|event| {
        let Event::Ime(ime) = event else {
            return true;
        };
        let text = match ime {
            ImeEvent::Preedit { text, .. } if text == "^" => {
                if open {
                    return false;
                }
                (typed, open) = (true, true);
                "^".to_owned()
            }
            ImeEvent::Commit(text) if open => {
                open = false;
                after_circumflex(text)
            }
            ImeEvent::Commit(text) if all => text.clone(),
            _ => return !open && !all,
        };
        *event = Event::Text(text);
        !matches!(event, Event::Text(text) if text.is_empty())
    });
    typed
}

/// What was typed after the `^` that `text` is composed with: `2` for `^2`, `e` for `ê`.
fn after_circumflex(text: &str) -> String {
    const COMPOSED: &str = "âêîôûĉĝĥĵŝŵŷẑÂÊÎÔÛĈĜĤĴŜŴŶẐ";
    const LETTERS: &str = "aeioucghjswyzAEIOUCGHJSWYZ";
    if let Some(rest) = text.strip_prefix('^') {
        return rest.to_owned();
    }
    let letter = |c| {
        let mut pairs = COMPOSED.chars().zip(LETTERS.chars());
        pairs.find(|(composed, _)| *composed == c).map(|(_, l)| l)
    };
    text.chars().map(|c| letter(c).unwrap_or(c)).collect()
}

/// Has the system compose text for what is drawn in `rect` and isn't a text field of egui's.
/// Only on macOS: elsewhere what dead keys give arrives as typed text.
pub fn accept(ctx: &egui::Context, rect: Rect) {
    if cfg!(target_os = "macos") {
        ctx.output_mut(|o| {
            o.ime = Some(egui::output::IMEOutput {
                purpose: egui::IMEPurpose::Normal,
                rect,
                cursor_rect: rect,
                should_interrupt_composition: false,
            });
        });
    }
}

/// Has macOS forget the dead key: egui's and winit's end of a composition leaves it waiting,
/// and the next key would be composed with it all the same.
#[cfg(target_os = "macos")]
fn discard() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSTextInputContext;

    if let Some(context) = MainThreadMarker::new().and_then(NSTextInputContext::currentInputContext)
    {
        context.discardMarkedText();
    }
}

#[cfg(not(target_os = "macos"))]
fn discard() {}
