//! The name of the board, its revision and its date, as its title block has them.

use ecad_model::{Board, Schematic, Title};

use super::{Marking, MarkingAbout, MarkingKind};

/// By the title block of the board, else by that of the first sheet, else by the name of the project.
pub(super) fn title(board: &Board, schematic: &Schematic) -> Option<Marking> {
    let on_sheet = schematic.sheets.first().map(|sheet| &sheet.title);
    let own = [
        ("TITLE", &board.title.title),
        ("REVISION", &board.title.revision),
        ("ISSUE_DATE", &board.title.date),
    ];
    let of_sheet = |title: fn(&Title) -> &std::sync::Arc<str>| on_sheet.map_or("", |sheet| title(sheet));
    let sheet = [of_sheet(|t| &t.title), of_sheet(|t| &t.revision), of_sheet(|t| &t.date)];
    // With variables the text follows the title block.
    let line = |n: usize| match own[n] {
        (name, line) if !line.trim().is_empty() => format!("${{{name}}}"),
        _ => sheet[n].trim().to_owned(),
    };
    let name = match line(0) {
        name if name.is_empty() => {
            let is_named = board.variables.get("PROJECTNAME").is_some_and(|name| !name.is_empty());
            is_named.then(|| "${PROJECTNAME}".to_owned())?
        }
        name => name,
    };
    let revision = Some(line(1))
        .filter(|line| !line.is_empty())
        .map(|line| format!("Rev {line}"));
    let date = Some(line(2)).filter(|line| !line.is_empty());
    let issue: Vec<String> = revision.into_iter().chain(date).collect();
    let words = match issue.is_empty() {
        true => name,
        false => format!("{name}\n{}", issue.join("  ")),
    };
    Some(Marking {
        kind: MarkingKind::Title,
        about: MarkingAbout::Board,
        words,
    })
}
