//! Solving away from the interface thread.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

use ecad_model::Board;

use super::{Aim, Results, Solver, Study};
use crate::{Control, Failure, Setup};

/// What the background thread has to say.
#[derive(Clone, Debug)]
pub enum News {
    /// What it is doing now, in words for the user.
    Step(&'static str),
    /// An answer. Better ones follow until its `last` is set.
    Answer(Results),
    /// There will be no answer. Never sent for a question that was stopped or replaced.
    Failed(Failure),
}

struct Question {
    board: Board,
    setup: Setup,
    study: Study,
    aim: Aim,
    stop: Arc<AtomicBool>,
}

/// One thread that answers the newest question and drops the one before. It keeps its mesh while
/// the board stays the same.
pub struct Background {
    ask: Sender<Question>,
    current: Mutex<Arc<AtomicBool>>,
}

impl Background {
    /// `tell` is called on the background thread, with the number of the question.
    pub fn new(tell: impl Fn(u64, News) + Send + Sync + 'static) -> std::io::Result<Self> {
        let (ask, questions) = channel();
        std::thread::Builder::new()
            .name("simulation".into())
            .spawn(move || work(questions, tell))?;
        Ok(Self {
            ask,
            current: Mutex::default(),
        })
    }

    /// Asks about a board as it is now, in place of whatever was asked before. Questions are
    /// numbered from one in the order asked.
    pub fn ask(&self, board: &Board, setup: Setup, study: Study, aim: Aim) {
        let stop = Arc::new(AtomicBool::new(false));
        // Held while sending, so that the newest question is also the last in the queue.
        let mut current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        current.store(true, Ordering::Relaxed);
        *current = stop.clone();
        let _ = self.ask.send(Question {
            board: board.clone(),
            setup,
            study,
            aim,
            stop,
        });
    }

    /// Drops the current question.
    pub fn stop(&self) {
        self.current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .store(true, Ordering::Relaxed);
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        self.stop();
    }
}

fn work(questions: Receiver<Question>, tell: impl Fn(u64, News) + Sync) {
    let mut kept: Option<(Board, Solver)> = None;
    for (number, q) in (1..).zip(questions) {
        if q.stop.load(Ordering::Relaxed) {
            continue;
        }
        let solver = match kept.take() {
            Some((board, solver)) if same(&board, &q.board) => solver,
            _ => Solver::new(&q.board),
        };
        let (_, solver) = kept.insert((q.board, solver));
        let step = |s| tell(number, News::Step(s));
        let control = Control {
            stop: Some(&q.stop),
            progress: Some(&step),
        };
        match solver.solve(&q.setup, q.study, &q.aim, &control, |r| {
            tell(number, News::Answer(r.clone()))
        }) {
            Ok(_) | Err(Failure::Stopped) => {}
            Err(e) => tell(number, News::Failed(e)),
        }
    }
}

/// Whether two snapshots share everything a solve reads.
fn same(a: &Board, b: &Board) -> bool {
    Arc::ptr_eq(&a.layers, &b.layers)
        && Arc::ptr_eq(&a.stackup, &b.stackup)
        && Arc::ptr_eq(&a.nets, &b.nets)
        && Arc::ptr_eq(&a.tracks, &b.tracks)
        && Arc::ptr_eq(&a.vias, &b.vias)
        && Arc::ptr_eq(&a.zones, &b.zones)
        && Arc::ptr_eq(&a.footprints, &b.footprints)
        && Arc::ptr_eq(&a.shapes, &b.shapes)
}
