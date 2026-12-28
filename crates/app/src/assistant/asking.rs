//! Sending a question with what is selected, stopping, and starting again.

use std::sync::{Arc, atomic::Ordering};

use async_channel::Sender;
use ecad_assist::{Agent, Choice, Event, Failure, Phase, Start, new_id};
use gpui::{Context, Window};

use super::{
    Assistant, Running,
    account::home,
    conversation::{Item, Reply, State, What},
    instructions::instructions,
    telling::is_same_design,
    tools::{Makers, Reader, Request, Step},
};
use crate::{drawings::film::Snapshot, layout::Panel, workspace::Workspace};

/// Something that comes from the agent or from a tool it uses.
pub(super) enum Heard {
    Agent(Event),
    Step(Step, State),
    /// The draft after a change to it, or that it is gone.
    Draft(Option<Snapshot>),
    /// A tool waits for the window or the user.
    Request(Request, Reply),
    /// The log can't be written, and why.
    Unlogged(String),
}

impl Workspace {
    /// Opens the panel with the keyboard in its box, or with the page that says what the assistant is while it is off.
    pub(crate) fn open_assistant(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings.assistant {
            self.look_in_on_assistant(cx);
        } else {
            self.change_layout(cx, |layout| layout.show(Panel::Assistant, true));
        }
        self.focus_assistant(window, cx);
    }

    /// Gives the keyboard to the box. Without one the panel takes it, so that what is typed doesn't work the drawing.
    pub(crate) fn focus_assistant(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.has_ask_box() {
            true => self.inputs.ask.update(cx, |input, cx| input.focus(window, cx)),
            false => self.assistant_focus.focus(window, cx),
        }
    }

    /// Asks what is in the box.
    pub(crate) fn ask_assistant(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let words = self.inputs.ask.read(cx).value().trim().to_owned();
        // Whoever is quick doesn't have to wait until it is known that all is well.
        self.assistant.asks_when_ready = !words.is_empty() && self.assistant.account.is_being_looked_for();
        if words.is_empty() || !self.can_ask() {
            return;
        }
        self.inputs.ask.update(cx, |input, cx| input.set_value("", window, cx));
        match self.assistant.talk.open_questions() {
            Some(_) => self.answer_question(words, cx),
            None => self.ask_words(words, cx),
        }
    }

    /// Whether there is a box to ask in. It is there before it is known whether the agent can answer.
    pub(super) fn has_ask_box(&self) -> bool {
        self.settings.assistant && self.file.is_some() && !self.assistant.is_private
    }

    /// Whether a question could be sent now.
    pub(super) fn can_ask(&self) -> bool {
        self.has_ask_box() && self.assistant.account.program().is_some()
    }

    /// Asks something. While there is work under way it waits until the agent reads it.
    pub(super) fn ask_words(&mut self, words: String, cx: &mut Context<Self>) {
        self.assistant.held.store(false, Ordering::Relaxed);
        // It goes on with its draft, and hands it over again when it is done. Until then that stays on show.
        let bench = self.assistant.bench.clone();
        let draft = bench.try_lock().ok().and_then(|bench| bench.snapshot());
        if let Some(draft) = draft.filter(|_| self.is_trying()) {
            self.watch(draft, cx);
        }
        self.withdraw_proposal(cx);
        let about = self.asked_with();
        let sent = format!("{}{words}", self.now_in_words());
        self.assistant.decided = None;
        let id = new_id();
        let now = cx.background_executor().now();
        self.renew_known();
        self.assistant.asked_about = Some(self.design.clone());
        if !self.assistant.talk.is_busy() {
            let choice = &self.settings.assistant_choice;
            self.assistant.let_go_of_old_choice(&choice.told());
            // One that goes on has said already which model it is.
            if self.assistant.agent.is_none() {
                self.assistant.talk.asked = choice.answerer();
            }
            self.assistant.let_go_of_old_leave();
            self.assistant.let_go_of_old_log(self.settings.assistant_log);
        }
        self.assistant.talk.say(words, about, id.clone(), now);
        if let Err(why) = self.send_to_agent(&id, &sent, cx) {
            self.assistant.lose_agent(why, now);
            self.offer_draft(cx);
        }
        // After it was sent, so that it is there when a waiting tool ends.
        self.assistant.documents.begin();
        let scroll = self.scroll("assistant");
        self.assistant.following.begin(&scroll);
        self.keep_time(cx);
        self.keep_conversation(cx);
        cx.notify();
    }

    /// The agent has nothing of the conversation any more, so it is told what was said, and asked again.
    pub(super) fn ask_anew(&mut self, cx: &mut Context<Self>) {
        self.assistant.kept.lose_session();
        self.assistant.agent = None;
        self.assistant.talk.end(State::Failed, cx.background_executor().now());
        self.ask_the_last_again(cx);
    }

    /// Asks something again that has no answer.
    pub(super) fn ask_again(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(words) = self.assistant.talk.take_back(id) {
            self.ask_words(words, cx);
        }
    }

    /// Asks the last question again, which has no answer.
    pub(super) fn ask_the_last_again(&mut self, cx: &mut Context<Self>) {
        let is_message = |item: &&Item| matches!(item.what, What::Message(_));
        let last = self.assistant.talk.items.iter().rev().find(is_message);
        if let Some(last) = last.filter(|item| item.state == State::Failed) {
            self.ask_again(last.id, cx);
        }
    }

    fn send_to_agent(&mut self, id: &str, words: &str, cx: &mut Context<Self>) -> Result<(), Failure> {
        if let Some(running) = &self.assistant.agent {
            running.agent.say(id, words);
            return Ok(());
        }
        let words = match self.assistant.kept.has_session() {
            true => words.to_owned(),
            false => format!("{}{words}", self.assistant.so_far()),
        };
        let running = self.start_agent(cx)?;
        self.assistant.talk.enter(Phase::Starting);
        running.agent.say(id, &words);
        self.assistant.agent = Some(running);
        Ok(())
    }

    /// Has the tools read the design as it is now. What is being worked out for a question on its way holds for one that
    /// adds to it.
    pub(super) fn renew_known(&self) {
        let Ok(mut known) = self.assistant.known.lock() else {
            return;
        };
        let is_same = known
            .as_ref()
            .is_some_and(|known| is_same_design(known.design(), &self.design));
        let is_at_work = self.assistant.talk.is_busy() && known.as_ref().is_some_and(|known| !known.is_stopped());
        if is_same && is_at_work {
            return;
        }
        // Right after a proposal was taken back, the nets and lists are still those with it.
        let is_behind = self.drafting.is_behind() || self.editing.is_behind();
        let before = known.as_ref().filter(|_| is_same && is_behind);
        *known = Some(Arc::new(before.map_or_else(|| self.known(), |known| known.again())));
    }

    /// The tools for the design that is open. What they say of their work comes out of the channel.
    pub(super) fn reader(&self, send: &Sender<Heard>) -> Reader {
        let (from_tools, drafts, requests) = (send.clone(), send.clone(), send.clone());
        Reader {
            known: self.assistant.known.clone(),
            bench: self.assistant.bench.clone(),
            // Nobody listens any more once the conversation is over.
            tell: Box::new(move |step, state| drop(from_tools.try_send(Heard::Step(step, state)))),
            show: Box::new(move |draft| drop(drafts.try_send(Heard::Draft(draft)))),
            hand_over: Box::new(move |request, reply| drop(requests.try_send(Heard::Request(request, reply)))),
            held: self.assistant.held.clone(),
            makers: None,
        }
    }

    fn start_agent(&mut self, cx: &mut Context<Self>) -> Result<Running, Failure> {
        let program = self.assistant.account.program().cloned().ok_or(Failure::SignedOut)?;
        let (send, heard) = async_channel::unbounded();
        let choice = self.settings.assistant_choice.told();
        let kind = self.agent_kind();
        let trouble = send.clone();
        let log = self.log(move |why| drop(trouble.try_send(Heard::Unlogged(why))));
        let makers = Makers::new(kind, program.clone(), choice.clone(), self.reader(&send));
        let makers = Arc::new(makers.logged(log.clone()));
        let reader = Reader {
            makers: Some(makers.clone()),
            ..self.reader(&send)
        };
        let may_search = kind.can_search() && self.assistant.documents.is_web_allowed();
        self.assistant.documents.let_search(may_search);
        let start = Start {
            kind,
            program,
            instructions: instructions(),
            tools: Arc::new(reader),
            session: self.assistant.kept.session(kind),
            choice: choice.clone(),
            may_search,
            home: home(kind),
            log: log.clone(),
        };
        let agent = Agent::start(start, move |event| drop(send.try_send(Heard::Agent(event))))?;
        let name = new_id();
        let own_name = name.clone();
        let _listens = cx.spawn(async move |this, cx| {
            while let Ok(heard) = heard.recv().await {
                let is_over = this.update(cx, |this, cx| {
                    // What it said may have led to another one taking its place, and the rest is of no use then.
                    let is_ours = this
                        .assistant
                        .agent
                        .as_ref()
                        .is_some_and(|running| running.name == own_name);
                    if is_ours {
                        this.hear_from_agent(heard, cx);
                    }
                    !is_ours
                });
                if is_over.unwrap_or(true) {
                    return;
                }
            }
        });
        Ok(Running {
            name,
            agent,
            _listens,
            choice,
            may_search,
            log,
            makers,
        })
    }

    /// Ends the work that is under way. The conversation can go on. Asking twice does nothing more.
    pub(crate) fn stop_assistant(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let Some(run) = self.assistant.talk.run.as_mut().filter(|run| run.stopping.is_none()) else {
            return;
        };
        run.stopping = Some(now);
        self.assistant.stop_working();
        if let Some(running) = &self.assistant.agent
            && let Err(why) = running.agent.stop()
        {
            self.assistant.hear(Heard::Agent(Event::Ended(why)), now);
        }
        cx.notify();
    }

    pub(super) fn start_over(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.withdraw_proposal(cx);
        self.stop_watching(cx);
        self.forget_assistant(false);
        self.inputs.ask.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }
}

impl Assistant {
    /// Ends what the tools are working out.
    pub(super) fn stop_working(&self) {
        if let Some(known) = self.known() {
            known.stop();
        }
        if let Some(running) = &self.agent {
            running.makers.stop();
        }
    }

    /// The program answers as it was started. If the user has chosen another model or effort since, it starts anew.
    fn let_go_of_old_choice(&mut self, choice: &Choice) {
        self.agent.take_if(|running| running.choice != *choice);
    }

    /// The same goes for whether it may search the web.
    fn let_go_of_old_leave(&mut self) {
        let may_search = self.talk.asked.kind.can_search() && self.documents.is_web_allowed();
        self.agent.take_if(|running| running.may_search != may_search);
    }

    /// And for whether its work is written down.
    fn let_go_of_old_log(&mut self, is_wanted: bool) {
        let can_log = self.kept.log.is_some() && self.kept.root.is_some();
        self.agent
            .take_if(|running| running.log.is_some() != (is_wanted && can_log));
    }
}
