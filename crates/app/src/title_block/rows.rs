//! The title block and the page in the properties.

use ecad_edit::{PageSetting, TitleLine, schematic::Command};
use ecad_model::Title;
use ecad_nets::{PAPER_SIZES, Paper};
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};
use jiff::ZonedDateTime;

use super::{PAGE, PageBox, PageOf, TITLE_BLOCK};
use crate::{
    editing::typed::new_box,
    overlays::{MenuLine, OverlayContent},
    widgets::{
        Seg, choice, opens, refusal, row_chooser,
        rows::{named, row_end, row_word},
        seg,
    },
    workspace::Workspace,
};

/// The sizes to choose from, in groups, by their words in files.
const SIZES: [&[&str]; 3] = [
    &["A5", "A4", "A3", "A2", "A1", "A0"],
    &["A", "B", "C", "D", "E"],
    &["USLetter", "USLegal", "USLedger"],
];

impl PageBox {
    pub(super) fn name(self) -> String {
        match self {
            Self::Line(TitleLine::Title) => "Title".into(),
            Self::Line(TitleLine::Revision) => "Revision".into(),
            Self::Line(TitleLine::Date) => "Date".into(),
            Self::Line(TitleLine::Company) => "Company".into(),
            Self::Line(TitleLine::Comment(n)) => format!("Comment {n}"),
            Self::Width => "Width".into(),
            Self::Height => "Height".into(),
        }
    }
}

impl Workspace {
    /// Both sections, for the properties with nothing selected.
    pub(crate) fn page_sections(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(page) = self.page_on_show() else { return vec![] };
        let Some(title) = self.title_of(page).cloned() else {
            return vec![];
        };
        let note = self.when_shut(TITLE_BLOCK, |_| title.title.to_string());
        let mut rows = vec![];
        for line in lines(&title) {
            rows.push(self.page_row(page, PageBox::Line(line), line.of(&title).to_owned(), window, cx));
        }
        self.go_to_title_box(window, cx);
        let first = self.section(TITLE_BLOCK, note, rows, window, cx);
        let paper = Paper::read(&title.paper);
        let note = self.when_shut(PAGE, |this| this.name_of(paper));
        let mut rows = self.paper_rows(page, paper, window, cx);
        if matches!(page, PageOf::Sheet(_)) {
            rows.push(self.hops_row(cx));
        }
        vec![first, self.section(PAGE, note, rows, window, cx)]
    }

    fn paper_rows(
        &mut self,
        page: PageOf,
        paper: Paper,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let chooser = row_chooser("page size", "Page size", self.name_of(paper), &self.theme)
            .debug_selector(|| "page size".into());
        let chooser = opens(chooser, cx, move |this, at, window, cx| {
            let list = this.size_lines(page, paper);
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        });
        let same = self.on_all_sheets(page, "size", PageSetting::Paper(paper), cx);
        let size = div().relative().child(chooser).children(self.row_end_of(vec![same]));
        let mut rows = vec![named(&self.theme, "Size", size).into_any_element()];
        if let Paper::Custom { width, height } = paper {
            let unit = self.unit();
            for (key, side) in [(PageBox::Width, width), (PageBox::Height, height)] {
                rows.push(self.page_row(page, key, unit.short(side as f64), window, cx));
            }
        }
        let ways = ["Landscape", "Portrait"].map(choice).into();
        let on = Some(usize::from(paper.is_portrait()));
        let turned = seg(
            "orientation",
            Seg::Wide,
            ways,
            on,
            &self.theme,
            cx,
            move |this, n, _, cx| {
                this.put_on_page(page, PageSetting::Paper(paper.turned(n == 1)), cx);
            },
        );
        rows.push(div().mt(px(6.)).child(turned.w_full()).into_any_element());
        rows
    }

    fn name_of(&self, paper: Paper) -> String {
        match paper {
            Paper::Named { size, .. } => size.name.to_owned(),
            Paper::Custom { .. } => "Custom".to_owned(),
        }
    }

    fn size_lines(&self, page: PageOf, now: Paper) -> Vec<Option<MenuLine>> {
        let unit = self.unit();
        let line = |word: &&str| {
            let size = PAPER_SIZES.into_iter().find(|size| size.word == *word)?;
            let lying = Paper::Named { size, portrait: false };
            let (width, height) = lying.size();
            let sides = format!(
                "{} × {} {}",
                unit.short(width as f64),
                unit.short(height as f64),
                unit.name()
            );
            let to = PageSetting::Paper(lying.turned(now.is_portrait()));
            let line = MenuLine::new(size.name, move |this, _, cx| this.put_on_page(page, to.clone(), cx));
            let is_on = matches!(now, Paper::Named { size: now, .. } if now == size);
            Some(line.keys(sides).on(is_on))
        };
        let mut list: Vec<Option<MenuLine>> = vec![];
        for group in SIZES {
            list.extend(group.iter().filter_map(line).map(Some));
            list.push(None);
        }
        let (width, height) = now.size();
        let to = PageSetting::Paper(Paper::Custom { width, height });
        let custom = MenuLine::new("Custom", move |this, _, cx| this.put_on_page(page, to.clone(), cx));
        list.push(Some(custom.on(matches!(now, Paper::Custom { .. }))));
        list
    }

    /// A box with its name before it, and behind it what can be done besides typing.
    fn page_row(
        &mut self,
        page: PageOf,
        key: PageBox,
        shown: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let entered = move |this: &mut Self, leaving, window: &mut Window, cx: &mut Context<Self>| {
            this.page_entered(key, leaving, window, cx)
        };
        let make = |window: &mut Window, cx: &mut Context<Self>| new_box(key.name().into(), entered, window, cx);
        let (theme, about) = (self.theme.clone(), (page, self.revision_of(page)));
        let (empty, unit) = match key {
            PageBox::Line(_) => ("None", ""),
            PageBox::Width | PageBox::Height => ("", self.unit().name()),
        };
        let boxes = &mut self.title_block.boxes;
        let body = boxes.show_in_row(&key, (shown.clone(), (empty, unit), about), make, &theme, window, cx);
        let refusal = refusal(boxes.wrong(&key), &theme);
        let end = match key {
            PageBox::Line(line) => {
                let today = (line == TitleLine::Date)
                    .then(|| self.today(page, &shown, cx))
                    .flatten();
                let to = PageSetting::Line(line, shown.as_str().into());
                let same = self.on_all_sheets(page, &key.name(), to, cx);
                self.row_end_of(vec![today, same])
            }
            _ => None,
        };
        let body = div()
            .relative()
            .debug_selector(move || format!("box {}", key.name()))
            .child(body)
            .children(end)
            .children(refusal);
        named(&theme, key.name(), body).into_any_element()
    }

    fn row_end_of(&self, words: Vec<Option<AnyElement>>) -> Option<Div> {
        let words: Vec<AnyElement> = words.into_iter().flatten().collect();
        (!words.is_empty()).then(|| row_end(self.by_tab, &self.theme).children(words))
    }

    /// Puts today's date in, unless it is there.
    fn today(&self, page: PageOf, shown: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let today = ZonedDateTime::now().strftime("%Y-%m-%d").to_string();
        if today == shown {
            return None;
        }
        let to = PageSetting::Line(TitleLine::Date, today.into());
        let word = row_word("today", "Today", "Use today's date", &self.theme)
            .debug_selector(|| "today".into())
            .on_click(cx.listener(move |this, _, _, cx| this.put_on_page(page, to.clone(), cx)));
        Some(word.into_any_element())
    }

    /// Puts what a sheet says on all others too, if any of them says something else.
    fn on_all_sheets(&self, page: PageOf, name: &str, to: PageSetting, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !matches!(page, PageOf::Sheet(_)) {
            return None;
        }
        let sheets = self.sheets_in_use();
        let is_other = |sheet: &u32| {
            let title = self.title_of(PageOf::Sheet(*sheet));
            title.is_some_and(|title| match &to {
                PageSetting::Paper(paper) => Paper::read(&title.paper) != *paper,
                PageSetting::Line(line, text) => line.of(title) != &**text,
            })
        };
        if !sheets.iter().any(is_other) {
            return None;
        }
        let command = Command::Page { sheets, to };
        let id = gpui::SharedString::from(format!("all sheets {name}"));
        let word = row_word(id.clone(), "All sheets", "Use on all sheets", &self.theme)
            .debug_selector(|| id.to_string())
            .on_click(cx.listener(move |this, _, _, cx| drop(this.draft(&command, cx))));
        Some(word.into_any_element())
    }
}

/// The lines that have a row: the comments up to the first free one after the last.
fn lines(title: &Title) -> impl Iterator<Item = TitleLine> + use<> {
    let comments = (title.comments.len() as u8 + 1).min(TitleLine::COMMENTS);
    let first = [
        TitleLine::Title,
        TitleLine::Revision,
        TitleLine::Date,
        TitleLine::Company,
    ];
    first.into_iter().chain((1..=comments).map(TitleLine::Comment))
}
