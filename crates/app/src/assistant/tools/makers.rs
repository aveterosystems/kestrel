//! `make_models`: 3D models made by a second agent beside the design work. It is the same program on the same account
//! with a short brief and two tools, so that the drawings it looks at don't fill what the first one can keep in mind.
//! It works on the same draft, one model after the other, and is stopped along with the first.

use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use ecad_assist::{Agent, Choice, Event, Failure, Spent, Start, StepWords, Tool, Tools, new_id};
use serde_json::{Value, json};

use super::{Answer, Known, Reader, datasheets, steps::Step};
use crate::assistant::{conversation::State, instructions::maker_instructions};

pub(super) const NAME: &str = "make_models";
/// The tool of the second agent, which the first one has itself when there is no second.
pub(super) const MODEL: &str = "make_model";
/// How often is looked whether the work was stopped.
const LOOK: Duration = Duration::from_millis(100);
/// Longer than any model should take.
const PATIENCE: Duration = Duration::from_secs(900);
/// The most models in one call.
const MOST: usize = 30;

pub(super) fn tool() -> Tool {
    let text = |about: &str| json!({ "type": "string", "description": about });
    Tool {
        name: NAME,
        about: "Has the 3D models of footprints made from their drawings, beside your own work, which goes on. They \
                join the draft.",
        takes: json!({ "models": { "type": "array", "items": { "type": "object", "properties": {
            "footprint": text("Library and name."),
            "of": text("The document, as in read_document."),
            "note": text("Page of the drawing, and what to know."),
        }, "required": ["footprint", "of"] } } }),
        needs: &["models"],
        changes: true,
        words: StepWords {
            running: "Ordering",
            done: "Ordered",
            failed: "Couldn't order",
            what: |given| match given["models"].as_array().map_or(0, Vec::len) {
                1 => "a 3D model".to_owned(),
                count => format!("{count} 3D models"),
            },
        },
    }
}

const WORDS: StepWords = StepWords {
    running: "Making the 3D model of",
    done: "Made the 3D model of",
    failed: "Couldn't make the 3D model of",
    what: |given| given["footprint"].as_str().map(plain).unwrap_or_default(),
};

/// The name of a footprint without its library.
fn plain(footprint: &str) -> String {
    footprint.rsplit(':').next().unwrap_or(footprint).to_owned()
}

/// Makes models while there are any to make. Dropping it stops the work.
pub(in crate::assistant) struct Makers {
    program: PathBuf,
    choice: Choice,
    /// What the second agent works with.
    reader: Arc<Reader>,
    shared: Arc<Shared>,
}

#[derive(Default)]
struct Shared(Mutex<Orders>);

#[derive(Default)]
struct Orders {
    waiting: VecDeque<Order>,
    is_working: bool,
    is_stopped: bool,
    /// Why models weren't made, for the user, until it was told.
    notes: Vec<String>,
    /// What each of the agents took.
    spent: Vec<Vec<Spent>>,
}

struct Order {
    footprint: String,
    /// What the agent is told.
    brief: String,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Orders> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Makers {
    /// `reader` is one of its own, without makers.
    pub fn new(program: PathBuf, choice: Choice, reader: Reader) -> Self {
        Self {
            program,
            choice,
            reader: Arc::new(reader),
            shared: Arc::default(),
        }
    }

    pub fn is_busy(&self) -> bool {
        let orders = self.shared.lock();
        !orders.is_stopped && (orders.is_working || !orders.waiting.is_empty())
    }

    /// Ends the work, and forgets what was still to be made.
    pub fn stop(&self) {
        let mut orders = self.shared.lock();
        orders.is_stopped = true;
        orders.waiting.clear();
    }

    /// Why models weren't made, each told once.
    pub fn take_notes(&self) -> Vec<String> {
        std::mem::take(&mut self.shared.lock().notes)
    }

    /// What they took so far, one list for each agent.
    #[cfg(test)]
    pub fn spent(&self) -> Vec<Vec<Spent>> {
        self.shared.lock().spent.clone()
    }

    /// Takes orders, and begins if nothing is being made. An error names a footprint that isn't there.
    pub(super) fn order(&self, given: &Value, known: &Arc<Known>) -> Result<Answer, String> {
        let wanted = given["models"].as_array().map_or(&[][..], Vec::as_slice);
        if !(1..=MOST).contains(&wanted.len()) {
            return Err(format!("Give one to {MOST} models, each with its footprint and document."));
        }
        let orders: Vec<Order> = wanted.iter().map(|one| self.read(one, known)).collect::<Result<_, _>>()?;
        let count = orders.len();
        let mut all = self.shared.lock();
        all.is_stopped = false;
        all.waiting.extend(orders);
        if !std::mem::replace(&mut all.is_working, true) {
            let maker = Maker {
                program: self.program.clone(),
                choice: self.choice.clone(),
                reader: self.reader.clone(),
                shared: self.shared.clone(),
            };
            let started = thread::Builder::new().name("3D model maker".into()).spawn(move || maker.work());
            if let Err(why) = started {
                (all.is_working, all.waiting) = (false, VecDeque::new());
                return Err(format!("Couldn't start making models: {why}"));
            }
        }
        let them = if count == 1 { "It is" } else { "They are" };
        Ok(Answer::new(format!(
            "{them} being made. Go on with your own work and don't wait: the program waits at the end, shows them with \
             the draft, and tells the user of any that couldn't be made."
        )))
    }

    fn read(&self, given: &Value, known: &Arc<Known>) -> Result<Order, String> {
        let text = |key: &str| given[key].as_str().map(str::trim).unwrap_or_default();
        let (footprint, of) = (text("footprint"), text("of"));
        if of.is_empty() {
            return Err(format!("Say which document has the drawing of {footprint}. Ask the user if there's none."));
        }
        let facts = self.reader.ask(MODEL, &json!({ "footprint": footprint }), known, &|_| ())?;
        let note = text("note");
        Ok(Order {
            footprint: footprint.to_owned(),
            brief: format!(
                "Make the 3D model of {footprint}.\nIts document, for read_document: {of}\n{note}\n\n{}",
                facts.text
            ),
        })
    }
}

impl Drop for Makers {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The thread that makes one model after the other.
struct Maker {
    program: PathBuf,
    choice: Choice,
    reader: Arc<Reader>,
    shared: Arc<Shared>,
}

/// How the work on a model ended.
enum End {
    Made,
    /// With the reason, for the user.
    NotMade(String),
    Stopped,
}

impl Maker {
    fn work(self) {
        loop {
            let next = {
                let mut orders = self.shared.lock();
                let next = orders.waiting.pop_front();
                orders.is_working = next.is_some();
                next
            };
            let Some(order) = next else { return };
            let step = Step::of_words(WORDS, &json!({ "footprint": order.footprint }));
            (self.reader.tell)(step.clone(), State::Running);
            let state = match self.made(&order) {
                End::Made => State::Done,
                End::NotMade(why) => {
                    let note = format!("No 3D model of {}. {why}", plain(&order.footprint));
                    self.shared.lock().notes.push(note);
                    State::Failed
                }
                End::Stopped => State::Stopped,
            };
            (self.reader.tell)(step, state);
        }
    }

    fn is_stopped(&self) -> bool {
        self.shared.lock().is_stopped || self.reader.known().is_none_or(|known| known.is_stopped())
    }

    /// Has an agent of its own make a model.
    fn made(&self, order: &Order) -> End {
        let tools = Arc::new(Few {
            reader: self.reader.clone(),
            has_made: AtomicBool::new(false),
        });
        let (tell, heard) = mpsc::channel();
        let start = Start {
            program: self.program.clone(),
            instructions: maker_instructions(),
            tools: tools.clone(),
            session: None,
            choice: self.choice.clone(),
            may_search: false,
        };
        let agent = match Agent::start(start, move |event| drop(tell.send(event))) {
            Ok(agent) => agent,
            Err(why) => return End::NotMade(in_words(why)),
        };
        agent.say(&new_id(), &order.brief);
        let place = {
            let mut orders = self.shared.lock();
            orders.spent.push(vec![]);
            orders.spent.len() - 1
        };
        let (began, mut words) = (Instant::now(), String::new());
        let why = loop {
            if self.is_stopped() {
                return End::Stopped;
            }
            match heard.recv_timeout(LOOK) {
                Ok(Event::Words(more)) => words += &more,
                Ok(Event::Paragraph) => words.clear(),
                Ok(Event::Spent(spent)) => self.shared.lock().spent[place] = spent,
                Ok(Event::Done { .. }) => break words,
                Ok(Event::Failed(why) | Event::Ended(why)) => break in_words(why),
                Err(mpsc::RecvTimeoutError::Disconnected) => break "Claude Code ended.".to_owned(),
                Err(mpsc::RecvTimeoutError::Timeout) if began.elapsed() > PATIENCE => break "It took too long.".to_owned(),
                Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        };
        // One that was made is there, whatever came after.
        match tools.has_made.load(Ordering::Relaxed) {
            true => End::Made,
            false => End::NotMade(why.trim().to_owned()),
        }
    }
}

fn in_words(why: Failure) -> String {
    match why {
        Failure::Limit { .. } => "The limit of your Claude account is reached.".to_owned(),
        Failure::Ended(why) | Failure::Other(why) if !why.is_empty() => why,
        _ => "Claude Code couldn't be asked.".to_owned(),
    }
}

/// The two tools of the second agent.
struct Few {
    reader: Arc<Reader>,
    has_made: AtomicBool,
}

impl Tools for Few {
    fn list(&self) -> Vec<Tool> {
        let mut all = self.reader.list();
        all.retain(|tool| [datasheets::NAME, MODEL].contains(&tool.name));
        all
    }

    fn call(&self, name: &str, given: &Value) -> Result<String, String> {
        self.answer(name, given).map(|answer| answer.text)
    }

    fn answer(&self, name: &str, given: &Value) -> Result<ecad_assist::Answer, String> {
        if ![datasheets::NAME, MODEL].contains(&name) {
            return Err(super::no_tool(name));
        }
        let answer = self.reader.answer(name, given)?;
        // Without lines it only asked what the footprint is like.
        if name == MODEL && !answer.pictures.is_empty() {
            self.has_made.store(true, Ordering::Relaxed);
        }
        Ok(answer)
    }
}
