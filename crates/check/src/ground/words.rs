//! How whole the ground is in a line or two, for an answer about the board or for a report.

use ecad_model::{Board, LayerId, NetId, Nm, Point, to_mm};
use ecad_nets::net_short;

use super::{Detour, Ground, wide_clearance};

/// What runs on the ground layer of a board, and what that does to the ways back. One to three lines.
pub fn lines(board: &Board) -> Vec<String> {
    Ground::of(board).lines(board)
}

impl Ground {
    /// The same of a ground that has been looked at.
    pub fn lines(&self, board: &Board) -> Vec<String> {
        if self.layers.is_empty() {
            return vec!["No ground layer: no layer has a ground area over half of the board.".into()];
        }
        let second = match self.is_filled {
            true => self.ways_back(board),
            false => "It isn't filled, so its cuts and the ways back aren't known.".into(),
        };
        let wide = wide_clearance(board).filter(|_| !self.returns.is_empty());
        let wide = wide.map(|clearance| {
            format!(
                "The ground area keeps {} mm from other nets, which cuts it between vias close together. Try 0.2 mm.",
                to_mm(clearance)
            )
        });
        [self.runs_on_it(board), second].into_iter().chain(wide).collect()
    }

    fn runs_on_it(&self, board: &Board) -> String {
        let names: Vec<&str> = self.layers.iter().map(|layer| layer_name(board, *layer)).collect();
        let layers = match names[..] {
            [one] => format!("Ground layer {one}"),
            _ => format!("Ground layers {}", names.join(", ")),
        };
        let Some(longest) = self.runs.first() else {
            return format!("{layers}: no tracks of other nets.");
        };
        let count = match self.runs.len() {
            1 => "1 run".to_owned(),
            count => format!("{count} runs"),
        };
        let long = mm(self.runs.iter().map(|run| run.length).sum());
        let on = match names.len() {
            1 => String::new(),
            _ => format!(" on {}", layer_name(board, longest.layer)),
        };
        let [from, to] = longest.ends.map(place);
        let (net, length) = (net_name(board, longest.net), mm(longest.length));
        format!("{layers}: {count} of other nets, {long}, longest {net} {length}{on} from {from} to {to}.")
    }

    fn ways_back(&self, board: &Board) -> String {
        let mut said = String::new();
        if let Some(cut) = self.cuts.first() {
            let [a, b] = cut.ends;
            let at = Point::new((a.x + b.x) / 2, (a.y + b.y) / 2);
            let nets: Vec<String> = cut.nets.iter().take(3).map(|net| net_name(board, *net)).collect();
            let by = if nets.is_empty() { "" } else { " by " };
            said = format!(
                "Longest cut {} at {}{by}{}. ",
                mm(cut.length),
                place(at),
                nets.join(", ")
            );
        }
        said += &match self.returns.first() {
            Some(back) => format!(
                "Worst way back: {}",
                self.worst(&net_name(board, back.net), &back.detours[0])
            ),
            None => "No return current has to go round a cut.".into(),
        };
        let longer = self.longer * 100.0;
        said + &format!(" Ways through the ground: {longer:.1} % longer than straight on average.")
    }

    fn worst(&self, net: &str, detour: &Detour) -> String {
        let at = place(detour.at);
        match (detour.extra, detour.cut) {
            (None, _) => format!("{net} has none at {at}."),
            (Some(extra), Some(_)) => format!("{net} goes {} further round the cut at {at}.", mm(extra)),
            (Some(extra), None) => format!("{net} goes {} further at {at}, where the ground ends.", mm(extra)),
        }
    }
}

fn net_name(board: &Board, net: NetId) -> String {
    board
        .nets
        .get(net.0 as usize)
        .map_or(String::new(), |net| net_short(&net.name))
}

fn layer_name(board: &Board, layer: LayerId) -> &str {
    board.layers.get(layer.0 as usize).map_or("", |layer| &layer.name)
}

/// To a tenth below 10 mm, and to whole ones above.
fn mm(length: Nm) -> String {
    let length = to_mm(length);
    match length < 9.95 {
        true => format!("{length:.1} mm"),
        false => format!("{length:.0} mm"),
    }
}

fn place(at: Point) -> String {
    format!("{:.1},{:.1}", to_mm(at.x), to_mm(at.y))
}
