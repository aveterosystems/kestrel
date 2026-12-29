//! A need and what the board makes of it, in words.

use std::sync::Arc;

use ecad_model::{Board, Nm, Point, to_mm};
use ecad_needs::{Ask, Judgement, Kind, Measured, Need, Origin, PinName, Spot, Sure, part_with};

use crate::words::{counted, listed, mm, trimmed};

/// How lengths are written, such as in the unit of the window.
type Length<'a> = &'a dyn Fn(Nm) -> String;

/// Such as "C4 is 6.2 mm from U2.4, and needs at most 3 mm".
pub fn short(board: &Board, need: &Need, judged: &Judgement) -> String {
    let names = Names(board);
    let is = figure(&judged.measured, &mm);
    let wants = wanted(&need.ask, &mm);
    match &need.ask {
        Ask::Near { what, to, .. } => format!("{} is {is} from {}, and needs {wants}", names.spot(what), names.pin(to)),
        Ask::Loop { pads } => format!("The current loop {} is {is}, and needs to be small", names.pins(pads)),
        Ask::Order { pads } => format!("The signal passes {}: {is}", names.pins(pads)),
        Ask::Together { parts } => format!("{} belong together: {is}", names.parts(parts)),
        Ask::Edge { part } => format!("{} belongs at the board edge: {is} away", names.part(part)),
        Ask::Apart { part, .. } if need.kind == Kind::Antenna => {
            let part = names.part(part);
            format!("The antenna of {part} has {is} clear of copper beside it and in front, and needs {wants}")
        }
        Ask::Apart { part, from, .. } => {
            format!(
                "{} is {is} from {}, and needs {wants}",
                names.part(part),
                names.other(from)
            )
        }
        Ask::SameSide { parts } => format!("{} belong on one side: {is}", names.parts(parts)),
        Ask::Within { parts, area, .. } => {
            let at = |at: Point| format!("[{}, {}]", trimmed(to_mm(at.x), 2), trimmed(to_mm(at.y), 2));
            let (from, to) = (at(area.min), at(area.max));
            format!("{} belong {wants}, from {from} to {to}: {is}", names.parts(parts))
        }
    }
}

/// The same with why, and who says so.
pub fn whole(board: &Board, need: &Need, judged: &Judgement) -> String {
    let sure = match need.sure {
        Sure::Unsure => " Not certain.",
        _ => "",
    };
    let short = short(board, need, judged);
    format!("{short}. {}{sure} Source: {}.", need.reason, source(&need.origin))
}

/// The parts that no source gives a limit for, which are never counted as not met, with the one that is the furthest from
/// its pin. Nothing when all have a limit.
pub fn without_limit(board: &Board, needs: &[Need], judged: &[Judgement]) -> Option<String> {
    let mut open = vec![];
    for (need, judged) in needs.iter().zip(judged) {
        if let (
            Ask::Near {
                what, to, limit: None, ..
            },
            Measured::Gap(gap),
        ) = (&need.ask, judged.measured)
        {
            open.push((gap, what, to));
        }
    }
    let (gap, what, to) = open.iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
    let names = Names(board);
    Some(format!(
        "Without a limit from a source: {}. The furthest is {}, {} from {}.",
        counted(open.len(), "part"),
        names.spot(what),
        figure(&Measured::Gap(*gap), &mm),
        names.pin(to),
    ))
}

/// Who says that something is needed.
pub fn source(origin: &Origin) -> String {
    match origin {
        Origin::Found(None) => "rule of thumb".to_owned(),
        Origin::Found(Some(rule)) => format!("{}, {}, page {}", rule.title, rule.number, rule.page),
        Origin::Document(of) if of.page.is_empty() => of.title.clone(),
        Origin::Document(of) => format!("{}, page {}", of.title, of.page),
        Origin::User => "the user".to_owned(),
    }
}

/// What is asked for as a heading: "C4 close to U2.4".
pub fn heading(board: &Board, need: &Need) -> String {
    let names = Names(board);
    match &need.ask {
        Ask::Near { what, to, .. } => format!("{} close to {}", names.spot(what), names.pin(to)),
        Ask::Loop { pads } => format!("Small loop {}", names.pins(pads)),
        Ask::Order { pads } => format!("In order {}", names.pins(pads)),
        Ask::Together { parts } => format!("Together {}", names.parts(parts)),
        Ask::Edge { part } => format!("{} at the board edge", names.part(part)),
        Ask::Apart { part, .. } if need.kind == Kind::Antenna => {
            format!("{} antenna clear of copper", names.part(part))
        }
        Ask::Apart { part, from, .. } => format!("{} away from {}", names.part(part), names.other(from)),
        Ask::SameSide { parts } => format!("On one side {}", names.parts(parts)),
        Ask::Within { parts, .. } => format!("Room of {}", names.parts(parts)),
    }
}

/// The figure that is asked for, such as "at most 3 mm".
pub fn wanted(ask: &Ask, length: Length) -> String {
    match ask {
        Ask::Near { limit: Some(limit), .. } => format!("at most {}", length(*limit)),
        Ask::Near { .. } | Ask::Together { .. } => "as close as possible".to_owned(),
        Ask::Apart { least, .. } => format!("at least {}", length(*least)),
        Ask::Loop { .. } => "as small as possible".to_owned(),
        Ask::Order { .. } => "in order".to_owned(),
        Ask::Edge { .. } => "at the edge".to_owned(),
        Ask::SameSide { .. } => "one side".to_owned(),
        Ask::Within { area, firm, .. } => {
            let size = area.max - area.min;
            let if_possible = if *firm { "" } else { " if possible" };
            format!("within {} by {}{if_possible}", length(size.x), length(size.y))
        }
    }
}

/// What the board has of it, such as "6.2 mm".
pub fn figure(measured: &Measured, length: Length) -> String {
    match measured {
        // A hundredth is finer than parts are placed.
        Measured::Gap(gap) => length((*gap as Nm + 5_000) / 10_000 * 10_000),
        Measured::Loop { area, .. } => format!("{} mm²", trimmed(*area, 1)),
        Measured::Order { in_order: true, .. } => "in order".to_owned(),
        Measured::Order { in_order: false, .. } => "not in this order".to_owned(),
        Measured::Sides { same: true } => "they are".to_owned(),
        Measured::Sides { same: false } => "they aren't".to_owned(),
        Measured::Outside(0.0) => "inside".to_owned(),
        Measured::Outside(out) => format!("{} outside", length((*out as Nm + 9_999) / 10_000 * 10_000)),
        Measured::Missing => "missing".to_owned(),
    }
}

/// The names of parts and pins on a board, by their ids.
struct Names<'a>(&'a Board);

impl Names<'_> {
    fn part(&self, id: &str) -> &str {
        part_with(self.0, id).map_or("a part", |at| self.0.footprints[at].reference())
    }

    fn other(&self, id: &Option<Arc<str>>) -> &str {
        id.as_ref().map_or("other parts", |id| self.part(id))
    }

    fn parts(&self, ids: &[Arc<str>]) -> String {
        listed(ids.iter().map(|id| self.part(id)), 8)
    }

    fn pin(&self, pin: &PinName) -> String {
        format!("{}.{}", self.part(&pin.part), pin.number)
    }

    fn pins(&self, pins: &[PinName]) -> String {
        listed(pins.iter().map(|pin| self.pin(pin)), 8)
    }

    fn spot(&self, spot: &Spot) -> String {
        match spot {
            Spot::Part(id) => self.part(id).to_owned(),
            Spot::Pin(pin) => self.pin(pin),
        }
    }
}
