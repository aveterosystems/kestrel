//! Sending a question with what is selected, stopping, and starting again.

use std::{fmt::Write, sync::Arc};

use ecad_assist::{Agent, Event, Phase, Start, new_id};
use gpui::{Context, Task, Window};

use super::{
    Account, Assistant,
    conversation::{Item, State, What},
    instructions::instructions,
    tools::{Reader, Step},
};
use crate::{
    checks::is_same,
    design::Design,
    layout::Panel,
    workspace::{Selection, View, Workspace},
};

/// How many parts are named when many are selected.
const NAMED: usize = 40;

/// Something that comes from Claude Code or from a tool it uses.
pub(super) enum Heard {
    Agent(Event),
    Step(Step, State),
}

impl Workspace {
    /// Opens the panel with the keyboard in its box.
    pub(crate) fn open_assistant(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.change_layout(cx, |layout| layout.show(Panel::Assistant, true));
        self.inputs.ask.update(cx, |input, cx| input.focus(window, cx));
    }

    /// Asks what is in the box.
    pub(crate) fn ask_assistant(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let words = self.inputs.ask.read(cx).value().trim().to_owned();
        if words.is_empty() || !self.can_ask() {
            return;
        }
        self.inputs.ask.update(cx, |input, cx| input.set_value("", window, cx));
        self.ask_words(words, cx);
    }

    /// Whether a question could be sent now.
    pub(super) fn can_ask(&self) -> bool {
        let is_in = matches!(self.assistant.account, Account::SignedIn(_));
        is_in && self.file.is_some() && !self.assistant.is_private
    }

    /// Asks something. While there is work under way it waits until Claude Code reads it.
    pub(super) fn ask_words(&mut self, words: String, cx: &mut Context<Self>) {
        // It goes on with its draft, and hands it over again when it is done.
        self.withdraw_proposal(cx);
        let about = self.asked_with();
        let sent = format!("{}{words}", self.now_in_words());
        self.assistant.decided = None;
        let id = new_id();
        let now = cx.background_executor().now();
        self.renew_known();
        self.assistant.asked_about = Some(self.design.clone());
        self.assistant.talk.say(words, about, id.clone(), now);
        if let Err(why) = self.send_to_agent(&id, &sent, cx) {
            self.assistant.agent = None;
            self.assistant.talk.end(State::Failed, now);
            self.assistant.talk.abandon();
            self.assistant.talk.note(What::Failure(why));
        }
        let scroll = self.scroll("assistant");
        self.assistant.following.begin(&scroll);
        self.keep_time(cx);
        cx.notify();
    }

    /// Asks something again that has no answer.
    pub(super) fn ask_again(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(words) = self.assistant.talk.take_back(id) {
            self.ask_words(words, cx);
        }
    }

    /// Asks the last question again, which has no answer as nobody was signed in.
    pub(super) fn ask_the_last_again(&mut self, cx: &mut Context<Self>) {
        let is_message = |item: &&Item| matches!(item.what, What::Message(_));
        let last = self.assistant.talk.items.iter().rev().find(is_message);
        if let Some(last) = last.filter(|item| item.state == State::Failed) {
            self.ask_again(last.id, cx);
        }
    }

    fn send_to_agent(&mut self, id: &str, words: &str, cx: &mut Context<Self>) -> Result<(), String> {
        if let Some((agent, _)) = &self.assistant.agent {
            return agent.say(id, words);
        }
        let words = format!("{}{words}", self.assistant.so_far());
        let agent = self.start_agent(cx)?;
        self.assistant.talk.enter(Phase::Starting);
        let said = agent.0.say(id, &words);
        self.assistant.agent = Some(agent);
        said
    }

    /// Has the tools read the design as it is now. What is being worked out for a question on its way holds for one that
    /// adds to it.
    fn renew_known(&self) {
        let is_same = |before: &Arc<Design>| is_same_design(before, &self.design);
        let Ok(mut known) = self.assistant.known.lock() else {
            return;
        };
        let is_at_work = self.assistant.talk.is_busy() && known.as_ref().is_some_and(|known| !known.is_stopped());
        if !is_at_work || !self.assistant.asked_about.as_ref().is_some_and(is_same) {
            *known = Some(Arc::new(self.known()));
        }
    }

    fn start_agent(&self, cx: &mut Context<Self>) -> Result<(Agent, Task<()>), String> {
        let Account::SignedIn(program) = &self.assistant.account else {
            return Err("Claude Code isn't signed in.".to_owned());
        };
        let (send, heard) = async_channel::unbounded();
        let from_tools = send.clone();
        let reader = Reader {
            known: self.assistant.known.clone(),
            bench: self.assistant.bench.clone(),
            // Nobody listens any more once the conversation is over.
            tell: Box::new(move |step, state| drop(from_tools.try_send(Heard::Step(step, state)))),
        };
        let start = Start {
            program: program.clone(),
            instructions: instructions(),
            tools: Arc::new(reader),
        };
        let agent = Agent::start(start, move |event| drop(send.try_send(Heard::Agent(event))))?;
        let listen = cx.spawn(async move |this, cx| {
            while let Ok(heard) = heard.recv().await {
                if this.update(cx, |this, cx| this.hear_from_agent(heard, cx)).is_err() {
                    return;
                }
            }
        });
        Ok((agent, listen))
    }

    /// Ends the work that is under way. The conversation can go on. Asking twice does nothing more.
    pub(crate) fn stop_assistant(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let Some(run) = self.assistant.talk.run.as_mut().filter(|run| run.stopping.is_none()) else {
            return;
        };
        run.stopping = Some(now);
        self.assistant.stop_working();
        if let Some((agent, _)) = &self.assistant.agent
            && agent.stop().is_err()
        {
            self.assistant.hear(Heard::Agent(Event::Ended(String::new())), now);
        }
        cx.notify();
    }

    pub(super) fn start_over(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.withdraw_proposal(cx);
        self.forget_assistant(false);
        self.inputs.ask.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    /// What is selected, as the box and the question show it. `None` when it is nothing, or was left out.
    pub(super) fn asked_with(&self) -> Option<String> {
        let is_out = self.assistant.left_out.as_ref() == Some(&self.selection);
        let is_some = self.selection != Selection::Nothing && !self.in_library_editor();
        (is_some && !is_out).then(|| self.selection_in_short())
    }

    /// What the agent is told of the window with a question.
    pub(super) fn now_in_words(&self) -> String {
        let mut all = vec![];
        if self.asked_with().is_some() {
            all.push(format!("Selected: {}.", self.selected_in_words()));
        }
        all.push(format!("On show: {}.", self.view_in_words()));
        all.extend(self.assistant.decided.map(str::to_owned));
        let is_new = |before: &Arc<Design>| !is_same_design(before, &self.design);
        if self.assistant.asked_about.as_ref().is_some_and(is_new) {
            all.push("The design has changed since the last question, so read again what matters.".to_owned());
        }
        format!("[{}]\n\n", all.join(" "))
    }

    fn view_in_words(&self) -> &'static str {
        match self.view {
            View::Schematic => "the schematic",
            View::Split => "the schematic and the board",
            View::Simulate => "simulation results",
            _ => "the board",
        }
    }

    fn selected_in_words(&self) -> String {
        let parts = self.selected_parts();
        if !parts.is_empty() {
            let names: Vec<String> = parts
                .iter()
                .take(NAMED)
                .map(|part| self.part_reference(*part))
                .collect();
            let more = parts.len().saturating_sub(NAMED);
            let more = if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            };
            return format!("{}{more}", names.join(", "));
        }
        match self.selected_net() {
            Some(net) => format!("net {}", self.design.net_name(net)),
            None => self.selection_in_short(),
        }
    }
}

impl Assistant {
    /// Ends what the tools are working out.
    pub(super) fn stop_working(&self) {
        if let Some(known) = self.known() {
            known.stop();
        }
    }

    /// The conversation so far, for a program that wasn't there for it.
    fn so_far(&self) -> String {
        let mut out = String::new();
        // The last one is the question that is about to be asked.
        for item in self.talk.items.iter().rev().skip(1).rev() {
            let _ = match &item.what {
                What::Message(message) => writeln!(out, "User: {}", message.words),
                What::Answer(answer) => writeln!(out, "You: {}", answer.text),
                What::Thought(_) | What::Step(_) | What::Notice(_) | What::Failure(_) => Ok(()),
            };
        }
        match out.is_empty() {
            true => out,
            false => format!("[This is how the conversation went so far.]\n{out}\n"),
        }
    }
}

/// Whether what the tools read of both is the same.
fn is_same_design(a: &Design, b: &Design) -> bool {
    is_same(&a.board, &b.board) && Arc::ptr_eq(&a.schematic, &b.schematic) && Arc::ptr_eq(&a.demands, &b.demands)
}
