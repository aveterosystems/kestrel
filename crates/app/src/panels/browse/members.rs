//! Under the list, what the class, pair, signal or rule chosen holds: nets with their lengths, parts, or
//! findings of the checks, to pick one.

use ecad_model::NetId;
use gpui::{AnyElement, Context, ParentElement, Styled, div, prelude::*, px};

use crate::{
    checks::Set,
    panels::{
        browse::BrowseKind,
        section::{list_line, scroller},
    },
    widgets::heading,
    workspace::{Selection, Workspace},
};

/// The most room the nets take before they scroll.
const MOST: f32 = 200.;

/// One line under the list, and what clicking it looks at.
enum Member {
    Net(NetId),
    Part(usize),
    /// A finding of the board's checks, by its place among them.
    Finding(usize),
}

impl Workspace {
    /// What the class, pair, signal or rule chosen holds, or nothing when none is.
    pub(super) fn browse_members(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let chosen = self.browser.chosen?;
        let (name, _) = self.browse_row_text(self.browser.kind, chosen)?;
        let (title, members, none) = self.members_of(chosen, &name)?;
        let scroll = self.scroll("members");
        // Room for every line up to a limit, after which the list scrolls.
        let high = (members.len().max(1) as f32 * self.row_height() + 6.).min(MOST);
        let theme = &self.theme;
        let rows = members.into_iter().enumerate().map(|(k, member)| {
            let (text, small, on) = self.member_text(&member);
            list_line(("member", k), text, small, on, self.row_height(), theme)
                .when(on, |s| s.bg(theme.pick))
                .on_click(cx.listener(move |this, _, _, cx| this.choose_member(&member, cx)))
                .into_any_element()
        });
        let rows: Vec<AnyElement> = rows.collect();
        let empty = rows
            .is_empty()
            .then(|| div().px(px(8.)).py(px(4.)).text_color(theme.ink2).child(none));
        Some(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .border_t_1()
                .border_color(theme.line)
                .px(px(6.))
                .child(heading(title).px(px(8.)).pt(px(8.)))
                .children(empty)
                .when(!rows.is_empty(), |s| {
                    s.child(div().flex().h(px(high)).child(scroller(
                        "members",
                        &scroll,
                        div().pb(px(6.)).children(rows),
                    )))
                })
                .into_any_element(),
        )
    }

    /// The heading, the lines, and what to say when there are none.
    fn members_of(&self, chosen: u32, name: &str) -> Option<(String, Vec<Member>, &'static str)> {
        let nets = |nets: Vec<NetId>| nets.into_iter().map(Member::Net).collect::<Vec<_>>();
        Some(match self.browser.kind {
            BrowseKind::Classes => (format!("Nets of {name}"), nets(self.class_nets(chosen)), "No nets."),
            BrowseKind::Pairs => {
                let (plus, minus) = self.pair_nets(chosen)?;
                (format!("Nets of {name}"), nets(vec![plus, minus]), "No nets.")
            }
            BrowseKind::Signals => {
                let signal = self.browser.signals.get(chosen as usize)?;
                let mut list = nets(signal.nets.clone());
                list.extend(signal.parts.iter().map(|&p| Member::Part(p)));
                (format!("Nets and parts of {name}"), list, "No nets.")
            }
            BrowseKind::Rules => match self.broken_by(name) {
                Some(found) => (
                    "What breaks it".to_owned(),
                    found.into_iter().map(Member::Finding).collect(),
                    "Nothing breaks it.",
                ),
                None => ("What breaks it".to_owned(), vec![], "The checks have not run yet."),
            },
            _ => return None,
        })
    }

    /// What a line says, its second column, and whether it is lit.
    fn member_text(&self, member: &Member) -> (String, String, bool) {
        match *member {
            Member::Net(n) => {
                let long = self.net_length(n).map_or_else(String::new, |l| self.unit().show(l, 1));
                (self.design.net_marked(n), long, self.selected_net() == Some(n))
            }
            Member::Part(p) => {
                let part = &self.design.board.footprints[p];
                let on = self.selected_parts().contains(&p);
                (part.reference().to_owned(), part.value().to_owned(), on)
            }
            Member::Finding(at) => {
                let finding = self.checks.of(Set::Board).findings.as_ref().and_then(|f| f.all.get(at));
                let on = self
                    .chosen_finding()
                    .is_some_and(|(c, _)| c.set == Set::Board && c.at == at);
                // The rule chosen already says what is wrong, so each line says what it is between.
                let text = finding.map_or_else(String::new, |f| match f.between.is_empty() {
                    true => f.text.clone(),
                    false => f.between.join(", "),
                });
                (text, String::new(), on)
            }
        }
    }

    fn choose_member(&mut self, member: &Member, cx: &mut Context<Self>) {
        match *member {
            Member::Net(n) => self.select(Selection::Net(n), true, cx),
            Member::Part(p) => self.select(Selection::Parts(vec![p]), true, cx),
            Member::Finding(at) => self.choose_finding(Set::Board, at, cx),
        }
    }

    /// The nets of a class worth listing, in name order.
    pub(super) fn class_nets(&self, class: u32) -> Vec<NetId> {
        let board = &self.design.board;
        let in_class = |n: &&NetId| board.nets.get(n.0 as usize).is_some_and(|net| net.class == class);
        self.design.facts.net_list.iter().filter(in_class).copied().collect()
    }

    /// The positive and negative halves of the pair whose positive half is net `plus`.
    pub(super) fn pair_nets(&self, plus: u32) -> Option<(NetId, NetId)> {
        let pair = self.browser.pairs.get(plus as usize)?.as_ref()?;
        Some((NetId(plus), pair.other))
    }
}
