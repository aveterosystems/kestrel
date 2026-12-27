//! What is known of the project opened last, beside its board. What is blue opens the project there.

use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px,
};

use crate::{
    checks::standing::counted,
    start::{glance::Standing, listing::Listed},
    widgets::{
        link, main_button,
        rows::{pairs, text},
    },
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn figures_view(&self, first: &Listed, wide: f32, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let path = first.path.clone();
        let folder = match first.is_there {
            true => first.folder.clone(),
            false => format!("Not found in {}", first.folder),
        };
        let open = main_button("openLast", "Open", theme)
            .debug_selector(|| "open last".into())
            .px(px(22.))
            .on_click(cx.listener(move |this, _, window, cx| this.open_at(path.clone(), None, window, cx)));
        div()
            .flex_none()
            .w(px(wide))
            .child(
                div()
                    .text_size(px(17.))
                    .line_height(px(24.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(!first.is_there, |s| s.text_color(theme.ink3))
                    .truncate()
                    .child(first.name.clone()),
            )
            .child(div().truncate().text_color(theme.ink3).child(folder))
            .child(
                div()
                    .mt(px(14.))
                    .mb(px(16.))
                    .child(pairs(theme, self.figure_rows(first, cx))),
            )
            .child(div().flex().child(match first.is_there {
                true => open.into_any_element(),
                false => self.remove_link(0, first, cx),
            }))
    }

    fn figure_rows(&self, first: &Listed, cx: &mut Context<Self>) -> Vec<(SharedString, AnyElement)> {
        let mut rows = vec![];
        if let Some(opened) = &first.opened {
            rows.push(("Opened".into(), text(opened.clone())));
        }
        if !first.is_there {
            return rows;
        }
        let leads = |name: &'static str, words: String, command: &'static str| {
            let path = first.path.clone();
            let link = link(name, words, &self.theme)
                .debug_selector(move || format!("last {command}"))
                .on_click(
                    cx.listener(move |this, _, window, cx| this.open_at(path.clone(), Some(command), window, cx)),
                );
            (name.into(), div().flex().min_w_0().child(link.flex_initial().min_w_0()))
        };
        let standing = first.standing.iter().flat_map(figures);
        rows.extend(standing.map(|(name, words, command)| {
            let (name, link) = leads(name, words, command);
            (name, link.into_any_element())
        }));
        if let Some((subject, day)) = &first.version {
            let (name, link) = leads("Version", subject.clone(), "panel-versions");
            let day = div().flex_none().text_color(self.theme.ink3).child(day.clone());
            rows.push((name, link.gap(px(8.)).child(day).into_any_element()));
        }
        rows
    }
}

/// The figures of a project in words, each with the command that shows more of it.
pub(super) fn figures(standing: &Standing) -> Vec<(&'static str, String, &'static str)> {
    let mut out = vec![];
    if let Some(missing) = standing.to_route {
        let words = match missing {
            0 => "Nothing".to_owned(),
            _ => counted(missing, "connection"),
        };
        out.push(("To route", words, "toroute"));
    }
    let found = |[errors, warnings]: [usize; 2]| match (errors, warnings) {
        (0, 0) => "No errors".to_owned(),
        (_, 0) => counted(errors, "error"),
        (0, _) => counted(warnings, "warning"),
        _ => format!("{}, {}", counted(errors, "error"), counted(warnings, "warning")),
    };
    match (standing.board, standing.schematic) {
        (Some(board), Some(sheets)) => {
            // It leads to where most is to be done.
            let command = if board[0] == 0 && sheets[0] > 0 { "erc" } else { "drc" };
            out.push(("Checks", found([board[0] + sheets[0], board[1] + sheets[1]]), command));
        }
        (Some(board), None) => out.push(("DRC", found(board), "drc")),
        (None, Some(sheets)) => out.push(("ERC", found(sheets), "erc")),
        (None, None) => {}
    }
    if let Some(heat) = &standing.heat {
        out.push(("Heat", heat.clone(), "simheat"));
    }
    out
}
