//! Evaluation on a worker thread, so the window never waits for it: each change of the
//! worksheet sends it a copy, and its results come back when they are ready. A copy that
//! arrives while it is busy waits; only the newest of those waiting is evaluated.

use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui;
use mathgui_core::worksheet::{Outcome, Worksheet};

/// The worker and the newest results it sent.
pub struct Calculator {
    requests: Sender<(u64, Worksheet)>,
    results: Receiver<Results>,
    /// The number of the last worksheet sent.
    requested: u64,
    latest: Option<Results>,
    /// Whether worksheets are evaluated at once, on the window's thread, as there is no
    /// worker (the system gave no thread).
    inline: bool,
}

/// What evaluating one worksheet gave.
#[derive(Clone, Debug)]
pub struct Results {
    /// Which request it answers.
    pub generation: u64,
    /// The worksheet evaluated.
    pub worksheet: Worksheet,
    pub outcomes: Vec<Outcome>,
}

impl Calculator {
    /// Starts the worker, which wakes `ctx` with each result. It ends with the calculator.
    pub fn new(ctx: &egui::Context) -> Calculator {
        let (requests, inbox) = mpsc::channel::<(u64, Worksheet)>();
        let (outbox, results) = mpsc::channel();
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("mathgui calculator".into())
            .spawn(move || {
                while let Ok(mut request) = inbox.recv() {
                    // Only the newest waiting worksheet is worth evaluating.
                    while let Ok(newer) = inbox.try_recv() {
                        request = newer;
                    }
                    let (generation, worksheet) = request;
                    let outcomes = worksheet.evaluate().outcomes;
                    let results = Results {
                        generation,
                        worksheet,
                        outcomes,
                    };
                    if outbox.send(results).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            });
        if let Err(error) = &spawned {
            eprintln!("mathgui: evaluating on the window's thread: {error}");
        }
        Calculator {
            requests,
            results,
            requested: 0,
            latest: None,
            inline: spawned.is_err(),
        }
    }

    /// Asks for `worksheet` to be evaluated.
    pub fn request(&mut self, worksheet: Worksheet) {
        self.requested += 1;
        if self.inline {
            self.latest = Some(Results {
                generation: self.requested,
                outcomes: worksheet.evaluate().outcomes,
                worksheet,
            });
        } else {
            // The worker ends only when the calculator is dropped.
            let _ = self.requests.send((self.requested, worksheet));
        }
    }

    /// Takes the results that came in; the newest results, if any came yet.
    pub fn poll(&mut self) -> Option<&Results> {
        for results in self.results.try_iter() {
            self.latest = Some(results);
        }
        self.latest.as_ref()
    }

    /// The newest results taken in by [`Calculator::poll`].
    pub fn latest(&self) -> Option<&Results> {
        self.latest.as_ref()
    }

    /// Whether the newest results are for the last worksheet sent.
    pub fn done(&self) -> bool {
        self.latest
            .as_ref()
            .is_some_and(|r| r.generation == self.requested)
    }
}
