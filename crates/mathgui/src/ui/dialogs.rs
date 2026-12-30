//! Modal dialogs over the worksheet: the question whether to save changes before they are
//! lost, that whether to restore those of an earlier run, the offer of a newer version, and
//! notices (a file that can't be opened or saved).

use eframe::egui::{self, RichText};

use crate::ui::push_button::PushButton;
use crate::ui::theme;

/// The answer to [`unsaved_question`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Save,
    DontSave,
    Cancel,
}

/// The dialogs' width inside their margins.
const WIDTH: f32 = 340.0;

/// Asks whether to save the changes to the worksheet `name` first; the answer once given.
/// Return saves, Esc cancels.
pub fn unsaved_question(ctx: &egui::Context, name: &str) -> Option<Answer> {
    let modal = theme::modal(
        ctx,
        egui::Id::unique("mathgui unsaved"),
        "MathGUI",
        WIDTH,
        |ui| {
            ui.label(RichText::new(format!("Save the changes to {name}?")).strong());
            ui.add_space(4.0);
            ui.add(crate::ui::hint("Without saving, they are lost."));
            ui.add_space(12.0);
            let mut answer = None;
            theme::button_row(ui, |ui| {
                if ui
                    .add(PushButton::new("Save").default_button().dialog())
                    .clicked()
                {
                    answer = Some(Answer::Save);
                }
                if ui
                    .add(PushButton::new("Cancel").cancel_button().dialog())
                    .clicked()
                {
                    answer = Some(Answer::Cancel);
                }
                if ui.add(PushButton::new("Don't Save").dialog()).clicked() {
                    answer = Some(Answer::DontSave);
                }
            });
            answer
        },
    );
    modal.inner.or(modal.close.then_some(Answer::Cancel))
}

/// The answer to [`restore_question`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restore {
    Restore,
    /// Asks again at the next start.
    Later,
    Discard,
}

/// Asks whether to restore the unsaved changes to the worksheet `name`, which `about` tells more
/// of; the answer once given. Return restores, Esc puts it off.
pub fn restore_question(ctx: &egui::Context, name: &str, about: &str) -> Option<Restore> {
    let modal = theme::modal(
        ctx,
        egui::Id::unique("mathgui restore"),
        "MathGUI",
        WIDTH,
        |ui| {
            let question = format!("Restore the unsaved changes to {name}?");
            ui.label(RichText::new(question).strong());
            ui.add_space(4.0);
            ui.add(crate::ui::hint(about));
            ui.add_space(12.0);
            let mut answer = None;
            theme::button_row(ui, |ui| {
                for (button, means) in [
                    (
                        PushButton::new("Restore").default_button(),
                        Restore::Restore,
                    ),
                    (PushButton::new("Later").cancel_button(), Restore::Later),
                    (PushButton::new("Discard"), Restore::Discard),
                ] {
                    if ui.add(button.dialog()).clicked() {
                        answer = Some(means);
                    }
                }
            });
            answer
        },
    );
    modal.inner.or(modal.close.then_some(Restore::Later))
}

/// The answer to [`update_offer`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    /// Opens the release's page in the browser.
    Download,
    /// Offers this version no more at startup.
    Skip,
    /// Offers it again with the next check.
    Later,
}

/// Offers the version `newer` in place of `current`; the answer once given. Return downloads,
/// Esc puts it off.
pub fn update_offer(ctx: &egui::Context, newer: &str, current: &str) -> Option<Offer> {
    let modal = theme::modal(
        ctx,
        egui::Id::unique("mathgui update"),
        "MathGUI",
        WIDTH,
        |ui| {
            ui.label(RichText::new(format!("MathGUI {newer} is available.")).strong());
            ui.add_space(4.0);
            ui.add(crate::ui::hint(&format!(
                "You have {current}. Download opens the new version's page on GitHub."
            )));
            ui.add_space(12.0);
            let mut answer = None;
            theme::button_row(ui, |ui| {
                for (button, means) in [
                    (
                        PushButton::new("Download").default_button(),
                        Offer::Download,
                    ),
                    (PushButton::new("Later").cancel_button(), Offer::Later),
                    (PushButton::new("Skip This Version"), Offer::Skip),
                ] {
                    if ui.add(button.dialog()).clicked() {
                        answer = Some(means);
                    }
                }
            });
            answer
        },
    );
    modal.inner.or(modal.close.then_some(Offer::Later))
}

/// Shows `message`; whether it was dismissed (OK, Return or Esc).
pub fn notice(ctx: &egui::Context, message: &str) -> bool {
    let modal = theme::modal(
        ctx,
        egui::Id::unique("mathgui notice"),
        "MathGUI",
        WIDTH,
        |ui| {
            ui.add(egui::Label::new(message).wrap());
            ui.add_space(12.0);
            let mut ok = false;
            theme::button_row(ui, |ui| {
                ok = ui
                    .add(
                        PushButton::new("OK")
                            .default_button()
                            .cancel_button()
                            .dialog(),
                    )
                    .clicked();
            });
            ok
        },
    );
    modal.inner || modal.close
}
