//! How the tracks of single nets are to run, as the project's own file has it: an object by the name of the net.
//!
//! What this version does not know of a net is kept.

use std::{collections::BTreeMap, sync::Arc};

use ecad_model::{NeckDown, NetRouting, Nm, PadName, Topology};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Where it is in the file.
pub(super) const KEY: &str = "net_routing";

/// All that the file can hold for one net.
#[derive(Serialize, Deserialize, Default)]
struct File {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    keep_loops: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    topology: Option<Order>,
    #[serde(default, skip_serializing_if = "is_zero")]
    priority: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    neck_down: Option<Neck>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    hide_ratsnest: bool,
}

#[derive(Serialize, Deserialize)]
struct Order {
    kind: Kind,
    /// The uuid of the part of the pad it starts from, and the number of the pad.
    part: Arc<str>,
    pad: Arc<str>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    DaisyChain,
    Star,
}

#[derive(Serialize, Deserialize)]
struct Neck {
    width_mm: f64,
    longest_mm: f64,
}

/// The keys above, which go when a net has nothing for them any more.
const KNOWN: [&str; 5] = ["keep_loops", "topology", "priority", "neck_down", "hide_ratsnest"];

fn is_zero(figure: &u8) -> bool {
    *figure == 0
}

/// What the file asks for, by net. `Err` has what to tell the user of nets whose settings make no sense, and those
/// that do are in the first.
pub(super) fn read(value: Option<&Value>) -> (BTreeMap<Arc<str>, NetRouting>, Result<(), String>) {
    let Some(value) = value else {
        return (BTreeMap::new(), Ok(()));
    };
    let (mut nets, mut wrong) = (BTreeMap::new(), vec![]);
    for (net, value) in value.as_object().into_iter().flatten() {
        match File::deserialize(value).ok().and_then(of_file) {
            Some(routing) if routing != NetRouting::default() => drop(nets.insert(net.as_str().into(), routing)),
            Some(_) => {}
            None => wrong.push(net.as_str()),
        }
    }
    let told = match (&wrong[..], value.is_object()) {
        ([], true) => Ok(()),
        ([], false) => Err("Skipped the net settings, they couldn't be read.".to_owned()),
        (nets, _) => Err(format!(
            "Skipped net settings that couldn't be read: {}.",
            nets.join(", ")
        )),
    };
    (nets, told)
}

/// Puts the settings of every net into what the file has for them. Nets it has wrong stay as they are there until they
/// get others.
pub(super) fn put(nets: &BTreeMap<Arc<str>, NetRouting>, all: &mut Map<String, Value>) -> Result<(), String> {
    let was = read(all.get(KEY)).0;
    if was == *nets {
        return Ok(());
    }
    let mut kept = all
        .remove(KEY)
        .and_then(|value| value.as_object().cloned())
        .unwrap_or_default();
    let names: std::collections::BTreeSet<&Arc<str>> = was.keys().chain(nets.keys()).collect();
    for name in names.into_iter().filter(|name| was.get(*name) != nets.get(*name)) {
        let entry = kept.remove(&**name).and_then(|value| value.as_object().cloned());
        let mut entry = entry.unwrap_or_default();
        KNOWN.iter().for_each(|key| drop(entry.remove(*key)));
        let to = nets.get(name).map(to_file).unwrap_or_default();
        if let Value::Object(new) = serde_json::to_value(to).map_err(|e| e.to_string())? {
            entry.extend(new);
        }
        if !entry.is_empty() {
            kept.insert(name.to_string(), entry.into());
        }
    }
    if !kept.is_empty() {
        all.insert(KEY.into(), kept.into());
    }
    Ok(())
}

fn of_file(file: File) -> Option<NetRouting> {
    let length = |mm: f64| (mm > 0.0 && mm <= 1000.0).then(|| (mm * 1e6).round() as Nm);
    let neck = match file.neck_down {
        Some(neck) => Some(NeckDown {
            width: length(neck.width_mm)?,
            longest: length(neck.longest_mm)?,
        }),
        None => None,
    };
    let topology = file.topology.map_or(Topology::Shortest, |order| {
        let start = PadName {
            footprint: order.part,
            number: order.pad,
        };
        match order.kind {
            Kind::DaisyChain => Topology::DaisyChain(start),
            Kind::Star => Topology::Star(start),
        }
    });
    (file.priority <= 100).then_some(NetRouting {
        keeps_loops: file.keep_loops,
        topology,
        priority: file.priority,
        neck,
        hides_ratsnest: file.hide_ratsnest,
    })
}

fn to_file(routing: &NetRouting) -> File {
    let order = |kind, start: &PadName| Order {
        kind,
        part: start.footprint.clone(),
        pad: start.number.clone(),
    };
    File {
        keep_loops: routing.keeps_loops,
        topology: match &routing.topology {
            Topology::Shortest => None,
            Topology::DaisyChain(start) => Some(order(Kind::DaisyChain, start)),
            Topology::Star(start) => Some(order(Kind::Star, start)),
        },
        priority: routing.priority,
        neck_down: routing.neck.map(|neck| Neck {
            width_mm: neck.width as f64 / 1e6,
            longest_mm: neck.longest as f64 / 1e6,
        }),
        hide_ratsnest: routing.hides_ratsnest,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole() -> BTreeMap<Arc<str>, NetRouting> {
        let start = PadName {
            footprint: "0b1c".into(),
            number: "A1".into(),
        };
        let clock = NetRouting {
            keeps_loops: true,
            topology: Topology::DaisyChain(start),
            priority: 100,
            neck: Some(NeckDown {
                width: 123_456,
                longest: 1_000_000,
            }),
            hides_ratsnest: true,
        };
        BTreeMap::from([("/a b/{slash}\"C\"".into(), clock)])
    }

    #[test]
    fn settings_come_back_and_what_is_not_known_stays() {
        let mut all = Map::new();
        put(&whole(), &mut all).unwrap();
        assert_eq!(read(all.get(KEY)), (whole(), Ok(())));
        let net = whole().keys().next().unwrap().to_string();
        all[KEY][&net]["shield"] = "GND".into();
        all[KEY]["later"] = serde_json::json!({"shield": "GND"});
        put(&BTreeMap::new(), &mut all).unwrap();
        let left = serde_json::json!({net: {"shield": "GND"}, "later": {"shield": "GND"}});
        assert_eq!(all[KEY], left);
        let mut all = Map::new();
        put(&BTreeMap::new(), &mut all).unwrap();
        assert!(all.is_empty());
    }

    #[test]
    fn what_makes_no_sense_is_told_and_stays_in_the_file() {
        let file = serde_json::json!({"A": {"priority": 101}, "B": {"priority": 100},
            "C": {"neck_down": {"width_mm": 0.0, "longest_mm": 1.0}}, "D": {"topology": {"kind": "ring"}}});
        let (nets, told) = read(Some(&file));
        assert_eq!(nets.keys().map(|n| &**n).collect::<Vec<_>>(), ["B"]);
        assert_eq!(
            told.unwrap_err(),
            "Skipped net settings that couldn't be read: A, C, D."
        );
        let mut all = Map::from_iter([(KEY.to_owned(), file)]);
        put(&BTreeMap::new(), &mut all).unwrap();
        assert!(all[KEY].get("B").is_none() && all[KEY]["A"]["priority"] == 101);
        assert!(read(Some(&3.into())).1.is_err());
    }
}
