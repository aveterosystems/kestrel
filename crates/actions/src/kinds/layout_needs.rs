//! Saying what the layout needs beyond what is found in the circuit, and what of that is wrong.

use ecad_edit::Command;
use ecad_model::{Board, Nm, Point, Rect};
use ecad_needs::{Ask, Corrections, Document, Key, Kind as Subject, Need, Origin, Sure};
use serde_json::{Value, json};

use crate::{
    Action, Done, Kind, Run,
    given::Given,
    needs::{self, Listed, Sort, all_of, possible},
    words::{counted, listed},
};

/// One thing that is said of the list of needs.
#[derive(Clone, Debug, PartialEq)]
pub enum Saying {
    Needed(Need),
    /// Something on the list isn't needed.
    Wrong(Key),
    /// The last word on something is taken back.
    TakenBack(Key),
}

pub(crate) const KIND: Kind = Kind {
    name: "set_layout_needs",
    about: "Adds to read_layout_needs what a datasheet or the user asks, or marks what is wrong there. Call it before \
        place_parts.",
    takes: || {
        json!({ "needs": {
            "type": "array",
            "items": { "type": "object", "required": ["ask", "of"], "properties": {
                "ask": { "enum": Sort::ALL.map(|(name, _)| name) },
                "of": {
                    "type": "array", "items": { "type": "string" },
                    "description": "near: part or pin, then the pin it belongs at. loop, order: pins along the current or \
                                    signal, a loop from its capacitor. together: main part first. apart: one part, or two. \
                                    within: the parts of a circuit.",
                },
                "mm": { "type": "number", "description": "near: at most, if there is a figure. apart: at least." },
                "area": {
                    "type": "array", "items": { "type": "array", "items": { "type": "number" } },
                    "description": "within: two corners across from each other, [[x, y], [x, y]] in mm.",
                },
                "firm": { "type": "boolean", "description": "within: false if they may go elsewhere. Default true." },
                "why": { "type": "string" },
                "source": { "type": "string", "description": "Title of the document, user or assistant." },
                "page": { "type": "string" },
                "is": { "enum": ["needed", "wrong", "taken_back"], "description": "Default needed." },
            } },
        } })
    },
    needs: &["needs"],
    verbs: ("Setting", "Set", "Couldn't set"),
    object: "layout needs",
    needs_board: true,
    read,
};

const FIELDS: [&str; 9] = ["ask", "of", "mm", "area", "firm", "why", "source", "page", "is"];
const LONGEST: f64 = 1000.0;
/// Stands for a document where the assistant goes by what it knows. It counts as one, so the user's word stays above it.
const ASSISTANT: &str = "the assistant";

fn read(given: &Given) -> Result<Action, String> {
    let all = given.given["needs"].as_array().filter(|all| !all.is_empty());
    let all =
        all.ok_or("needs has to be a list, such as [{\"ask\": \"near\", \"of\": [\"C4\", \"U1.6\"], \"mm\": 3}].")?;
    let mut said: Vec<Saying> = Vec::new();
    for one in all {
        let saying = saying(given, one).map_err(|why| format!("{}: {why}", named(one)))?;
        let key = saying.key();
        let is_same = |other: &Saying| matches!((other.key(), &key), (Some(a), Some(b)) if a.means(b));
        // “C4 doesn't belong at U1.6 but at U2.3” comes as two, and what is needed says both.
        if matches!(saying, Saying::Wrong(_)) && said.iter().any(|other| is_same(other) && other.is_needed()) {
            continue;
        }
        if saying.is_needed() {
            said.retain(|other| !matches!(other, Saying::Wrong(_)) || !is_same(other));
        }
        if said.iter().any(is_same) {
            return Err(format!(
                "{}: it is in the list twice. Name single pins, such as C4.1, to have each at another pin.",
                named(one)
            ));
        }
        said.push(saying);
    }
    Ok(Action::SetLayoutNeeds(said))
}

/// Such as "near C4, U1.6", to say which of them a refusal is about.
fn named(one: &Value) -> String {
    let of = one["of"].as_array().into_iter().flatten().filter_map(Value::as_str);
    format!("{} {}", one["ask"].as_str().unwrap_or("A need of"), listed(of, 6))
}

fn saying(given: &Given, one: &Value) -> Result<Saying, String> {
    let fields = one.as_object().ok_or("each need has to say ask and of.")?;
    if let Some(field) = fields.keys().find(|field| !FIELDS.contains(&field.as_str())) {
        return Err(format!("There is no {field}. It takes {}.", FIELDS.join(", ")));
    }
    let sort = Sort::ALL.iter().find(|(name, _)| one["ask"].as_str() == Some(name));
    let (_, sort) =
        sort.ok_or_else(|| format!("ask has to be one of {}.", Sort::ALL.map(|(name, _)| name).join(", ")))?;
    let of = one["of"].as_array().ok_or("of has to be a list of names.")?;
    let of: Vec<&str> = of.iter().filter_map(Value::as_str).collect();
    match one["is"].as_str().unwrap_or("needed") {
        "needed" => Ok(Saying::Needed(Need {
            kind: Subject::Other,
            ask: ask(given.board, *sort, &of, one)?,
            reason: sentence(text(one, "why").ok_or("why is missing.")?),
            sure: Sure::Certain,
            origin: origin(one)?,
        })),
        "wrong" => Ok(Saying::Wrong(needs::key(given.board, *sort, &of)?)),
        "taken_back" => Ok(Saying::TakenBack(needs::key(given.board, *sort, &of)?)),
        other => Err(format!("is has to be needed, wrong or taken_back, and is {other}.")),
    }
}

fn ask(board: &Board, sort: Sort, of: &[&str], one: &Value) -> Result<Ask, String> {
    let has_area = ["area", "firm"].iter().any(|field| !one[*field].is_null());
    match area(one)? {
        Some(_) if sort == Sort::Within && !one["mm"].is_null() => Err("Only near and apart take mm.".into()),
        Some(area) if sort == Sort::Within => {
            let firm = one["firm"].as_bool().or(one["firm"].is_null().then_some(true));
            needs::within(board, of, area, firm.ok_or("firm has to be true or false.")?)
        }
        _ if sort != Sort::Within && has_area => Err("Only within takes area and firm.".into()),
        _ => needs::ask(board, sort, of, length(one)?),
    }
}

fn area(one: &Value) -> Result<Option<Rect>, String> {
    if one["area"].is_null() {
        return Ok(None);
    }
    let corners: Option<[[f64; 2]; 2]> = serde_json::from_value(one["area"].clone()).ok();
    let is_on_a_page = |corners: &[[f64; 2]; 2]| corners.iter().flatten().all(|at| at.abs() < 2.0 * LONGEST);
    let corners = corners.filter(is_on_a_page);
    let corners = corners.ok_or("area takes two corners as [x, y] in mm, such as [[10, 10], [40, 25]].")?;
    let area = Rect::around(corners.map(|[x, y]| Point::mm(x, y)));
    match area.min.x == area.max.x || area.min.y == area.max.y {
        true => Err("area has two corners on one line.".into()),
        false => Ok(Some(area)),
    }
}

fn length(one: &Value) -> Result<Option<Nm>, String> {
    match &one["mm"] {
        Value::Null => Ok(None),
        value => match value.as_f64().filter(|figure| (0.01..=LONGEST).contains(figure)) {
            Some(figure) => Ok(Some(ecad_model::mm(figure))),
            None => Err(format!("mm has to be a number from 0.01 to {LONGEST}, and is {value}.")),
        },
    }
}

fn text(one: &Value, key: &str) -> Option<String> {
    let text = match &one[key] {
        Value::Number(number) => number.to_string(),
        value => value.as_str()?.trim().to_owned(),
    };
    (!text.is_empty()).then_some(text)
}

fn sentence(words: String) -> String {
    match words.ends_with(['.', '!', '?']) {
        true => words,
        false => words + ".",
    }
}

fn origin(one: &Value) -> Result<Origin, String> {
    let missing = "source is missing: the title of the document, user, or assistant for what you think right yourself.";
    let title = text(one, "source").ok_or(missing)?;
    if title == "user" {
        return Ok(Origin::User);
    }
    if title == "assistant" {
        return Ok(Origin::Document(Document {
            title: ASSISTANT.to_owned(),
            ..Document::default()
        }));
    }
    let page = text(one, "page").ok_or_else(|| format!("page is missing: where {title} says so."))?;
    Ok(Origin::Document(Document {
        title,
        page,
        ..Document::default()
    }))
}

impl Saying {
    fn key(&self) -> Option<Key> {
        match self {
            Self::Needed(need) => need.ask.key(),
            Self::Wrong(key) | Self::TakenBack(key) => Some(key.clone()),
        }
    }

    fn is_needed(&self) -> bool {
        matches!(self, Self::Needed(_))
    }
}

pub(crate) fn run(all: &[Saying], run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    let before = all_of(board, run.schematic);
    let mut said = Corrections::on(board);
    let (mut counts, mut left) = ([0; 3], Vec::new());
    for saying in all {
        match saying {
            Saying::Needed(need) => {
                possible(run.world.rules(), &need.ask, run.length)?;
                if is_there(&before, need)? {
                    left.push(format!("Already on the list: {}.", needs::heading(board, need)));
                    continue;
                }
                one_room_each(board, need, &said)?;
                counts[0] += 1;
                said.add(of_the_same_kind(need, &before));
            }
            Saying::Wrong(key) => {
                // The rest of what is said still holds.
                if let Err(why) = on_the_list(&before, key) {
                    left.push(why);
                    continue;
                }
                counts[1] += 1;
                said.mark_wrong(key.clone());
            }
            Saying::TakenBack(key) => {
                let own = said.clone();
                said.take_back(key);
                if own == said {
                    return Err("Nothing was said of that, so there is nothing to take back.".into());
                }
                counts[2] += 1;
            }
        }
    }
    if counts == [0; 3] {
        return Err(left.join(" "));
    }
    let [added, wrong, back] = counts;
    let parts = [
        (added > 0).then(|| format!("added {}", counted(added, "layout need"))),
        (wrong > 0).then(|| format!("marked {} as wrong", counted(wrong, "layout need"))),
        (back > 0).then(|| format!("took back {}", counted(back, "correction"))),
    ];
    let words = parts.into_iter().flatten().collect::<Vec<_>>().join(", ");
    let words = format!("{}{}.", words[..1].to_uppercase(), &words[1..]);
    Ok(Done {
        left,
        ..Done::new([Command::LayoutNeeds(said.text_for(board)?)], words)
    })
}

/// Whether the very same is asked for already. What the user says isn't changed by what a document says.
fn is_there(before: &[Listed], need: &Need) -> Result<bool, String> {
    let Some(same) = about_the_same(before, need).filter(|one| !one.is_wrong) else {
        return Ok(false);
    };
    let is_repeated = asks_the_same(&same.need.ask, &need.ask);
    if !is_repeated && same.need.origin == Origin::User && need.origin != Origin::User {
        return Err("The user asks for something else there. Ask them first.".into());
    }
    // Something found that may be wrong is worth saying again.
    Ok(is_repeated && same.need.sure != Sure::Unsure)
}

/// A part can't be in two rooms.
fn one_room_each(board: &Board, need: &Need, said: &Corrections) -> Result<(), String> {
    let Ask::Within { parts, .. } = &need.ask else {
        return Ok(());
    };
    let is_other = |other: &&Need| matches!(other.ask, Ask::Within { .. }) && other.ask.key() != need.ask.key();
    for other in said.needs.iter().filter(is_other) {
        if other.ask.parts().iter().any(|part| parts.contains(part)) {
            return Err(format!(
                "Some of these are in another room already: {}. Remove that one first.",
                needs::heading(board, other)
            ));
        }
    }
    Ok(())
}

fn about_the_same<'a>(before: &'a [Listed], need: &Need) -> Option<&'a Listed> {
    let key = need.ask.key()?;
    before.iter().find(|one| one.need.is_about(&key))
}

/// However much it counts.
fn asks_the_same(one: &Ask, other: &Ask) -> bool {
    match (one, other) {
        (
            Ask::Near { what, to, limit, .. },
            Ask::Near {
                what: w,
                to: t,
                limit: l,
                ..
            },
        ) => (what, to, limit) == (w, t, l),
        _ => one == other,
    }
}

fn on_the_list(before: &[Listed], key: &Key) -> Result<(), String> {
    match before.iter().find(|one| one.need.is_about(key)) {
        Some(one) if one.is_wrong => Err("That is marked as wrong already.".into()),
        Some(_) => Ok(()),
        None => Err("That isn't on the list. read_layout_needs has what is.".into()),
    }
}

/// What is said of something found is about the same subject, such as the capacitor of a supply pin.
fn of_the_same_kind(need: &Need, before: &[Listed]) -> Need {
    Need {
        kind: about_the_same(before, need).map_or(need.kind, |one| one.need.kind),
        ..need.clone()
    }
}
