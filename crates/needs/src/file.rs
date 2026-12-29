//! Corrections as the project's own file has them: what is wrong, and a list of needs, each saying what it asks for.
//!
//! Lengths are in millimetres. What this version does not know of an entry is kept as long as the entry is.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

use crate::{Ask, Corrections, Document, Key, Kind, Need, Origin, Sure};

const WRONG: &str = "wrong";
const NEEDS: &str = "needs";

/// Longer than any board.
const LONGEST_MM: f64 = 10_000.0;

/// A need as the file has it. The user says what no document does.
#[derive(Serialize, Deserialize)]
struct Entry {
    kind: Kind,
    #[serde(flatten)]
    ask: Ask,
    #[serde(default)]
    reason: String,
    #[serde(default = "certain")]
    sure: Sure,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    document: Option<Document>,
}

fn certain() -> Sure {
    Sure::Certain
}

impl Corrections {
    /// Reads them from their part of the project's file. The second says how many entries could not be read, and those
    /// stay in the file.
    pub fn read(part: &Map<String, Value>) -> (Self, usize) {
        let list = |key: &str| part.get(key).and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
        let wrong: Vec<Key> = list(WRONG).iter().filter_map(|v| Key::deserialize(v).ok()).collect();
        let needs: Vec<Need> = list(NEEDS).iter().filter_map(read_need).collect();
        let skipped = list(WRONG).len() + list(NEEDS).len() - wrong.len() - needs.len();
        (Self { wrong, needs }, skipped)
    }

    /// Puts them into their part of the project's file. What was found is left out: it is found again.
    pub fn write(&self, part: &mut Map<String, Value>) -> Result<(), String> {
        let wrong: Result<Vec<Value>, _> = self.wrong.iter().map(serde_json::to_value).collect();
        let wrong = wrong.map_err(|e| e.to_string())?;
        put(part, WRONG, wrong, |value| Key::deserialize(value).is_ok());
        let old = part.get(NEEDS).and_then(Value::as_array).cloned().unwrap_or_default();
        let mut needs = vec![];
        for need in &self.needs {
            let kept = old
                .iter()
                .find(|value| read_need(value).as_ref() == Some(need))
                .cloned();
            match (kept, entry(need)) {
                (Some(kept), _) => needs.push(kept),
                (None, Some(entry)) => needs.push(serde_json::to_value(entry).map_err(|e| e.to_string())?),
                (None, None) => {}
            }
        }
        put(part, NEEDS, needs, |value| read_need(value).is_some());
        Ok(())
    }
}

/// Puts a list in its place, with the old entries that cannot be read after it.
fn put(part: &mut Map<String, Value>, key: &str, mut list: Vec<Value>, is_known: impl Fn(&Value) -> bool) {
    let old = part.remove(key).and_then(|v| v.as_array().cloned()).unwrap_or_default();
    list.extend(old.into_iter().filter(|value| !is_known(value)));
    if !list.is_empty() {
        part.insert(key.into(), list.into());
    }
}

fn read_need(value: &Value) -> Option<Need> {
    let entry = Entry::deserialize(value).ok()?;
    is_whole(&entry.ask).then(|| Need {
        kind: entry.kind,
        ask: entry.ask,
        reason: entry.reason,
        sure: entry.sure,
        origin: entry.document.map_or(Origin::User, Origin::Document),
    })
}

fn entry(need: &Need) -> Option<Entry> {
    let document = match &need.origin {
        Origin::Found(_) => return None,
        Origin::Document(document) => Some(document.clone()),
        Origin::User => None,
    };
    Some(Entry {
        kind: need.kind,
        ask: need.ask.clone(),
        reason: need.reason.clone(),
        sure: need.sure,
        document,
    })
}

/// Whether it asks for something that can be asked for.
fn is_whole(ask: &Ask) -> bool {
    match ask {
        Ask::Near { limit, weight, .. } => limit.is_none_or(|limit| limit > 0) && (0.0..=1.0).contains(weight),
        Ask::Loop { pads } => pads.len() > 2,
        Ask::Order { pads } => pads.len() > 1,
        Ask::Together { parts } | Ask::SameSide { parts } => parts.len() > 1,
        Ask::Apart { least, .. } => *least > 0,
        Ask::Edge { .. } => true,
        Ask::Within { parts, area, .. } => !parts.is_empty() && area.min.x < area.max.x && area.min.y < area.max.y,
    }
}

fn from_file<E: serde::de::Error>(length: f64) -> Result<ecad_model::Nm, E> {
    let fits = (0.0..=LONGEST_MM).contains(&length);
    let length = fits.then(|| ecad_model::mm(length));
    length.ok_or_else(|| E::custom("a length that no board has"))
}

/// A length in the file.
pub(crate) mod millimetres {
    use ecad_model::Nm;

    use super::*;

    pub(crate) fn serialize<S: Serializer>(length: &Nm, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_f64(ecad_model::to_mm(*length))
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Nm, D::Error> {
        from_file(f64::deserialize(from)?)
    }
}

/// Two corners of an area across from each other, each as x and y in the board file.
pub(crate) mod corners {
    use ecad_model::{Point, Rect, to_mm};

    use super::*;

    pub(crate) fn serialize<S: Serializer>(area: &Rect, to: S) -> Result<S::Ok, S::Error> {
        [area.min, area.max].map(|at| [to_mm(at.x), to_mm(at.y)]).serialize(to)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Rect, D::Error> {
        let corners = <[[f64; 2]; 2]>::deserialize(from)?;
        // Boards lie anywhere on their page, and KiCad's reach 2 m either way.
        if corners.iter().flatten().any(|at| at.is_nan() || at.abs() > LONGEST_MM) {
            return Err(serde::de::Error::custom("a corner that is on no board"));
        }
        Ok(Rect::around(corners.map(|[x, y]| Point::mm(x, y))))
    }
}

/// A length that need not be there.
pub(crate) mod some_millimetres {
    use ecad_model::Nm;

    use super::*;

    pub(crate) fn serialize<S: Serializer>(length: &Option<Nm>, to: S) -> Result<S::Ok, S::Error> {
        length.map(ecad_model::to_mm).serialize(to)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Nm>, D::Error> {
        Option::<f64>::deserialize(from)?.map(from_file).transpose()
    }
}

#[cfg(test)]
mod tests {
    use ecad_model::{Point, Rect};

    use super::*;
    use crate::{PinName, Spot};

    fn corrections() -> Corrections {
        let pin = |part: &str, number: &str| PinName {
            part: part.into(),
            number: number.into(),
        };
        let need = |ask, origin| Need {
            kind: Kind::Decoupling,
            ask,
            reason: "Keeps \"VDD\" steady.".into(),
            sure: Sure::Likely,
            origin,
        };
        let document = Document {
            title: "Data sheet".into(),
            page: "21".into(),
            address: "https://example.com/a.pdf".into(),
        };
        let near = Ask::Near {
            what: Spot::Part("/a/b".into()),
            to: pin("/c", "4"),
            limit: Some(3_000_001),
            weight: 0.9,
        };
        let apart = Ask::Apart {
            part: "/a".into(),
            from: None,
            least: 15_000_000,
        };
        let area = Ask::Within {
            parts: vec!["/a".into(), "/b".into()],
            area: Rect::around([Point::mm(-1.5, 2.0), Point::mm(30.0, 40.25)]),
            firm: true,
        };
        Corrections {
            wrong: vec![
                Key::Near(Spot::Pin(pin("/a", "1"))),
                Key::Apart("/a".into(), Some("/b".into())),
                Key::Edge("/j".into()),
            ],
            needs: vec![
                need(near, Origin::Document(document)),
                need(apart, Origin::User),
                need(area, Origin::User),
                need(
                    Ask::Loop {
                        pads: vec![pin("/a", "1"), pin("/b", "1"), pin("/b", "2")],
                    },
                    Origin::User,
                ),
            ],
        }
    }

    #[test]
    fn corrections_come_back_as_they_were() {
        let mut part = Map::new();
        corrections().write(&mut part).unwrap();
        assert_eq!(Corrections::read(&part), (corrections(), 0));
        let first = &part[NEEDS][0];
        assert_eq!(
            (first["ask"].as_str(), first["limit_mm"].as_f64()),
            (Some("near"), Some(3.000001))
        );
        // Nothing is left behind when all of them go.
        Corrections::default().write(&mut part).unwrap();
        assert!(part.is_empty());
    }

    #[test]
    fn what_is_not_known_or_makes_no_sense_stays_in_the_file() {
        let mut part = Map::new();
        corrections().write(&mut part).unwrap();
        part[NEEDS][0]["seen"] = "2026".into();
        let odd = [
            serde_json::json!({"ask": "twisted", "kind": "decoupling"}),
            serde_json::json!({"ask": "edge", "part": "/x", "kind": "a_later_kind"}),
            serde_json::json!({"ask": "near", "kind": "bulk", "what": "/c", "to": {"part": "/u", "number": "1"},
                "limit_mm": -3.0, "weight": 0.5}),
            serde_json::json!({"ask": "near", "kind": "bulk", "what": "/c", "to": {"part": "/u", "number": "1"},
                "limit_mm": 1e300, "weight": 0.5}),
            serde_json::json!({"ask": "loop", "kind": "hot_loop", "pads": []}),
            serde_json::json!({"ask": "within", "kind": "other", "parts": ["/a"], "corners_mm": [[1, 1], [1, 9]],
                "firm": true}),
            serde_json::json!({"ask": "within", "kind": "other", "parts": ["/a"], "corners_mm": [[1, 1], [1e300, 9]],
                "firm": true}),
            3.into(),
        ];
        part[NEEDS].as_array_mut().unwrap().extend(odd.clone());
        let (read, skipped) = Corrections::read(&part);
        assert_eq!((&read, skipped), (&corrections(), odd.len()));
        read.write(&mut part).unwrap();
        assert_eq!(part[NEEDS][0]["seen"], "2026");
        assert_eq!(part[NEEDS].as_array().unwrap()[4..], odd);
        // The user took everything back, and what was not understood is still not ours to throw away.
        Corrections::default().write(&mut part).unwrap();
        assert_eq!(part[NEEDS].as_array().unwrap()[..], odd);
        assert_eq!(
            Corrections::read(&Map::from_iter([(NEEDS.to_owned(), 1.into())])).0,
            Corrections::default()
        );
    }
}
