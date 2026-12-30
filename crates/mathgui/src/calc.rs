//! Evaluation on a worker thread, so the window never waits for it: each change of the
//! worksheet sends it a copy, and its results come back when they are ready. Only the newest copy
//! counts: a new one cancels the evaluation of the one before. What a change doesn't affect isn't
//! computed again ([`Evaluator`]).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};

use eframe::egui;
use mathgui_core::evaluator::{Evaluator, STACK};
use mathgui_core::worksheet::{self, Worksheet};

/// A worksheet to evaluate.
struct Request {
    generation: u64,
    worksheet: Worksheet,
    /// Set once its results don't count anymore.
    canceled: Arc<AtomicBool>,
}

impl Request {
    /// Its results, but for a canceled one.
    fn answer(self, evaluator: &mut Evaluator) -> Option<Results> {
        let results = evaluator.evaluate(&self.worksheet, &self.canceled)?;
        Some(Results {
            generation: self.generation,
            worksheet: self.worksheet,
            results,
        })
    }
}

/// The worker and the newest results it sent.
pub struct Calculator {
    requests: Sender<Request>,
    results: Receiver<Results>,
    /// The number of the last worksheet sent.
    requested: u64,
    /// Cancels the evaluation of that one.
    cancel: Arc<AtomicBool>,
    latest: Option<Results>,
    /// What evaluates worksheets at once, on the window's thread, where there is no worker (the
    /// system gave no thread).
    inline: Option<Evaluator>,
}

/// What evaluating one worksheet gave.
#[derive(Clone, Debug)]
pub struct Results {
    /// Which request it answers.
    pub generation: u64,
    /// The worksheet evaluated.
    pub worksheet: Worksheet,
    pub results: worksheet::Results,
}

impl Calculator {
    /// Starts the worker, which wakes `ctx` with each result. It ends with the calculator.
    pub fn new(ctx: &egui::Context) -> Calculator {
        let (requests, inbox) = mpsc::channel::<Request>();
        let (outbox, results) = mpsc::channel();
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("mathgui calculator".into())
            .stack_size(STACK)
            .spawn(move || {
                let mut evaluator = Evaluator::default();
                while let Ok(request) = inbox.recv() {
                    // All but the newest are canceled.
                    let Some(results) = request.answer(&mut evaluator) else {
                        continue;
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
            cancel: Arc::default(),
            latest: None,
            inline: spawned.is_err().then(Evaluator::default),
        }
    }

    /// Asks for `worksheet` to be evaluated, in place of the one before.
    pub fn request(&mut self, worksheet: Worksheet) {
        self.requested += 1;
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::default();
        let request = Request {
            generation: self.requested,
            worksheet,
            canceled: self.cancel.clone(),
        };
        if let Some(evaluator) = &mut self.inline {
            self.latest = request.answer(evaluator);
        } else {
            // The worker ends only when the calculator is dropped.
            let _ = self.requests.send(request);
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

impl Drop for Calculator {
    /// Lets the worker end at once.
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
