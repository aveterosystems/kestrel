//! Things in columns, so that what feeds others stands left of them and the first of each column stands in one line,
//! and so do the second ones where there is room for that.
//!
//! Every way to cut the order into columns is looked at. What makes one better than another is our own choice.

use super::flow::Link;
use super::paper::Paper;
use crate::squares::{Area, Cell};

/// More than this many things have too many ways to cut them, and are filled in column after column.
const MOST_CUT: usize = 12;
/// How much further apart things stand where there is room to spare, about 20 mm and 10 mm.
const SPARE: Cell = Cell::new(16, 8);

/// What a link costs that stays in its column, and each column that it passes by.
const SAME_COLUMN: f64 = 1.0;
const PASSED: f64 = 0.3;
/// What it costs when two that could be in one column aren't.
const SPLIT: f64 = 0.5;
/// What rows cost that aren't in line.
const OUT_OF_LINE: f64 = 1.0;
/// What it costs to use the whole height.
const HEIGHT: f64 = 5.0;

/// Things to put on the paper.
pub(super) struct Wanted<'a> {
    pub areas: &'a [Area],
    links: &'a [Link],
    ranks: &'a [usize],
    /// From left to right.
    pub order: Vec<usize>,
}

impl<'a> Wanted<'a> {
    pub fn new(areas: &'a [Area], links: &'a [Link], ranks: &'a [usize]) -> Self {
        let mut order: Vec<usize> = (0..areas.len()).collect();
        order.sort_by_key(|&n| ranks[n]);
        // Within a column each stands about as high as what it is fed by.
        let mut heights = vec![0.0; areas.len()];
        for rank in 0..=ranks.iter().copied().max().unwrap_or(0) {
            let mut own: Vec<usize> = order.iter().copied().filter(|&n| ranks[n] == rank).collect();
            let height = |n: usize| {
                let feeding = links.iter().filter(|link| link.to == n && ranks[link.from] < rank);
                let (sum, weight) = feeding.fold((0.0, 0.0), |(sum, weight), link| {
                    (sum + heights[link.from] * link.weight, weight + link.weight)
                });
                if weight > 0.0 { sum / weight } else { 0.0 }
            };
            let wanted: Vec<f64> = (0..areas.len()).map(height).collect();
            own.sort_by(|&a, &b| wanted[a].total_cmp(&wanted[b]).then(a.cmp(&b)));
            own.iter().enumerate().for_each(|(n, &one)| heights[one] = n as f64);
            let first = order.iter().position(|&n| ranks[n] == rank).unwrap_or(0);
            order.splice(first..first + own.len(), own);
        }
        Self {
            areas,
            links,
            ranks,
            order,
        }
    }

    /// Only some of them, in the same order.
    pub fn of(&self, is_one: impl Fn(usize) -> bool) -> Self {
        Self {
            order: self.order.iter().copied().filter(|&n| is_one(n)).collect(),
            ..*self
        }
    }

    fn size(&self, n: usize) -> Cell {
        self.areas[n].size()
    }
}

/// The best way to set things in columns inside a region of the paper, as how far to move each of them.
pub(super) fn columns(wanted: &Wanted, paper: &Paper, region: Area) -> Option<Vec<Cell>> {
    let ways = if wanted.order.len() <= MOST_CUT {
        every_cut(&wanted.order)
    } else {
        filled(wanted, region.size().y, paper.apart)
    };
    let mut best: Option<(f64, Grid)> = None;
    for way in ways {
        for in_line in [true, false] {
            let grid = Grid {
                columns: way.clone(),
                in_line,
                apart: paper.apart,
                more: Cell::default(),
            };
            let Some(high) = grid.fits(wanted, paper, region) else {
                continue;
            };
            let cost = grid.cost(wanted) + HEIGHT * f64::from(high) / f64::from(region.size().y);
            if best.as_ref().is_none_or(|best| cost < best.0 - 1e-9) {
                best = Some((cost, grid));
            }
        }
    }
    let (_, mut grid) = best?;
    let more = |by: Cell, grid: &Grid| Grid {
        more: by,
        ..grid.clone()
    };
    for x in (0..=SPARE.x).rev() {
        let found = (0..=SPARE.y).rev().map(|y| more(Cell::new(x, y), &grid));
        if let Some(wide) = found
            .into_iter()
            .find(|grid| grid.fits(wanted, paper, region).is_some())
        {
            grid = wide;
            break;
        }
    }
    Some(in_the_middle(wanted, paper, region, grid.places(wanted, region.min)))
}

/// Every way to cut an order into columns.
fn every_cut(order: &[usize]) -> Vec<Vec<Vec<usize>>> {
    let cuts = 0..1_usize << order.len().saturating_sub(1);
    let cut = |cuts: usize| {
        let mut columns: Vec<Vec<usize>> = vec![Vec::new()];
        for (n, &one) in order.iter().enumerate() {
            if n > 0 && cuts & 1 << (n - 1) != 0 {
                columns.push(Vec::new());
            }
            columns.last_mut().expect("there is always one").push(one);
        }
        columns
    };
    cuts.map(cut).collect()
}

/// Columns that are filled from top to bottom, up to one height after another.
fn filled(wanted: &Wanted, most: i32, apart: i32) -> Vec<Vec<Vec<usize>>> {
    let highest = wanted.order.iter().map(|&n| wanted.size(n).y).max().unwrap_or(0);
    let fill = |height: i32| {
        let mut columns: Vec<Vec<usize>> = Vec::new();
        let mut used = i32::MAX;
        for &n in &wanted.order {
            let high = wanted.size(n).y + apart;
            match columns.last_mut() {
                Some(column) if used + high <= height + apart => {
                    column.push(n);
                    used += high;
                }
                _ => {
                    columns.push(vec![n]);
                    used = high;
                }
            }
        }
        columns
    };
    (highest..=most).step_by(4).map(fill).collect()
}

/// Things in columns with their places among each other.
#[derive(Clone, Debug)]
struct Grid {
    columns: Vec<Vec<usize>>,
    /// Whether all rows are in line, and not the first one alone.
    in_line: bool,
    /// How far apart they have to stand, and how much further they do.
    apart: i32,
    more: Cell,
}

impl Grid {
    /// How far to move each thing when the first corner is at a place.
    fn places(&self, wanted: &Wanted, corner: Cell) -> Vec<Cell> {
        let mut places = vec![Cell::default(); wanted.areas.len()];
        let rows = self.columns.iter().map(Vec::len).max().unwrap_or(0);
        let mut tops = vec![corner.y; self.columns.len()];
        for row in 0..rows {
            let mut x = corner.x;
            for (column, top) in std::iter::zip(&self.columns, &mut tops) {
                if let Some(&n) = column.get(row) {
                    places[n] = Cell::new(x, *top) - wanted.areas[n].min;
                    *top += wanted.size(n).y + self.apart + self.more.y;
                }
                let wide = column.iter().map(|&n| wanted.size(n).x).max().unwrap_or(0);
                x += wide + self.apart + self.more.x;
            }
            if self.in_line {
                let goes_on = |column: &Vec<usize>| column.len() > row + 1;
                let next = std::iter::zip(&self.columns, &mut tops).filter(|(column, _)| goes_on(column));
                let next: Vec<&mut i32> = next.map(|(_, top)| top).collect();
                let lowest = next.iter().map(|top| **top).max().unwrap_or(corner.y);
                next.into_iter().for_each(|top| *top = lowest);
            }
        }
        places
    }

    /// How high it all is, if it fits.
    fn fits(&self, wanted: &Wanted, paper: &Paper, region: Area) -> Option<i32> {
        let places = self.places(wanted, region.min);
        let areas = || std::iter::zip(wanted.areas, &places).map(|(area, by)| area.moved(*by));
        let is_in = |area: Area| area.max.x <= region.max.x && area.max.y <= region.max.y && paper.is_free(&area);
        let high = areas().map(|area| area.max.y - region.min.y).max().unwrap_or(0);
        areas().all(is_in).then_some(high)
    }

    fn cost(&self, wanted: &Wanted) -> f64 {
        let column = |n: usize| self.columns.iter().position(|column| column.contains(&n)).unwrap_or(0);
        let links = wanted.links.iter().map(|link| {
            let far = column(link.from).abs_diff(column(link.to));
            let cost = if far == 0 {
                SAME_COLUMN
            } else {
                PASSED * (far - 1) as f64
            };
            cost * link.weight
        });
        let ends = self
            .columns
            .windows(2)
            .filter_map(|two| Some((*two[0].last()?, *two[1].first()?)));
        let splits = ends.filter(|&(a, b)| wanted.ranks[a] == wanted.ranks[b]).count();
        links.sum::<f64>() + splits as f64 * SPLIT + if self.in_line { 0.0 } else { OUT_OF_LINE }
    }
}

/// Moves a drawing that takes more than half of the width of an empty sheet to its middle. A smaller one leaves room
/// beside it for what is still to come, and all leave what they can below.
fn in_the_middle(wanted: &Wanted, paper: &Paper, region: Area, mut places: Vec<Cell>) -> Vec<Cell> {
    if paper.standing.is_some() {
        return places;
    }
    let all = |places: &[Cell]| {
        std::iter::zip(wanted.areas, places).fold(Area::EMPTY, |all, (a, by)| all.union(a.moved(*by)))
    };
    let (used, whole) = (all(&places).size(), region.size());
    if used.x * 2 > whole.x {
        let by = Cell::new((whole.x - used.x) / 2, 0);
        let moved: Vec<Cell> = places.iter().map(|&place| place + by).collect();
        if std::iter::zip(wanted.areas, &moved).all(|(area, by)| paper.is_free(&area.moved(*by))) {
            places = moved;
        }
    }
    places
}
