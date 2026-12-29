//! Squares that hang together, found by their runs in each row.

/// The runs of marked squares, and which region each is in.
pub(super) struct Regions {
    runs: Vec<Run>,
    /// Where the runs of each row start, and where the last ones end.
    rows: Vec<usize>,
    pub count: usize,
    columns: usize,
}

struct Run {
    from: usize,
    to: usize,
    region: u32,
}

impl Regions {
    /// `slanted` says whether two squares that only meet at a corner hang together.
    pub fn new(marked: &[bool], columns: usize, slanted: bool) -> Self {
        let mut found = Self {
            runs: Vec::new(),
            rows: vec![0],
            count: 0,
            columns,
        };
        let mut leader: Vec<u32> = Vec::new();
        for row in marked.chunks_exact(columns) {
            let above = found.rows.len().checked_sub(2).map_or(0, |n| found.rows[n])..found.runs.len();
            found.add_runs(row, &mut leader);
            join_rows(
                &found.runs[above.clone()],
                &found.runs[above.end..],
                slanted,
                &mut leader,
            );
            found.rows.push(found.runs.len());
        }
        let mut names = vec![u32::MAX; leader.len()];
        for run in &mut found.runs {
            let top = root(&mut leader, run.region) as usize;
            if names[top] == u32::MAX {
                names[top] = found.count as u32;
                found.count += 1;
            }
            run.region = names[top];
        }
        found
    }

    fn add_runs(&mut self, row: &[bool], leader: &mut Vec<u32>) {
        let mut at = 0;
        while let Some(start) = row[at..].iter().position(|on| *on) {
            let from = at + start;
            let to = row[from..].iter().position(|on| !on).map_or(row.len(), |n| from + n);
            let region = leader.len() as u32;
            leader.push(region);
            self.runs.push(Run { from, to, region });
            at = to;
        }
    }

    /// The region that a square is in, if it is marked.
    pub fn of(&self, square: usize) -> Option<u32> {
        let (row, column) = (square / self.columns, square % self.columns);
        let runs = &self.runs[self.rows[row]..self.rows[row + 1]];
        let after = runs.partition_point(|run| run.from <= column);
        let run = runs.get(after.checked_sub(1)?)?;
        (column < run.to).then_some(run.region)
    }

    /// The first and the last square of each run, with its region.
    pub fn ends(&self) -> impl Iterator<Item = (u32, [usize; 2])> {
        let rows = self.rows.windows(2).enumerate();
        rows.flat_map(|(row, ends)| {
            let start = row * self.columns;
            let runs = self.runs[ends[0]..ends[1]].iter();
            runs.map(move |run| (run.region, [start + run.from, start + run.to - 1]))
        })
    }
}

fn join_rows(above: &[Run], below: &[Run], slanted: bool, leader: &mut [u32]) {
    let slant = usize::from(slanted);
    let mut first = 0;
    for run in below {
        while above.get(first).is_some_and(|other| other.to + slant <= run.from) {
            first += 1;
        }
        let near = above[first..].iter().take_while(|other| other.from < run.to + slant);
        for other in near {
            join(leader, run.region, other.region);
        }
    }
}

/// The first of those that something was joined to.
pub(super) fn root(leader: &mut [u32], mut n: u32) -> u32 {
    while leader[n as usize] != n {
        leader[n as usize] = leader[leader[n as usize] as usize];
        n = leader[n as usize];
    }
    n
}

pub(super) fn join(leader: &mut [u32], a: u32, b: u32) {
    let (a, b) = (root(leader, a), root(leader, b));
    leader[a.max(b) as usize] = a.min(b);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squares_hang_together_by_their_sides_and_if_wanted_by_their_corners() {
        let picture = "##..#\
                       ..#.#\
                       #.###";
        let marked: Vec<bool> = picture.chars().map(|c| c == '#').collect();
        let straight = Regions::new(&marked, 5, false);
        assert_eq!(straight.count, 3);
        assert_eq!(straight.of(4), straight.of(7));
        assert_eq!((straight.of(2), straight.of(5)), (None, None));
        let slanted = Regions::new(&marked, 5, true);
        assert_eq!(slanted.count, 2);
        assert_eq!(slanted.of(0), slanted.of(14));
        assert_ne!(slanted.of(10), slanted.of(0));
        let ends: Vec<_> = straight.ends().map(|(_, ends)| ends).collect();
        assert_eq!(ends, [[0, 1], [4, 4], [7, 7], [9, 9], [10, 10], [12, 14]]);
    }
}
