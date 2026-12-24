//! The minimum spanning tree over clusters, which is always among the edges of a Delaunay mesh.
//!
//! Ported from `RN_NET::compute` and `RN_NET::kruskalMST` in KiCad's
//! `pcbnew/ratsnest/ratsnest_data.cpp`.
//! Copyright (C) 2013-2017 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use ecad_model::Point;

use super::Link;
use crate::item::Slot;
use crate::items::Items;

struct Node {
    at: Point,
    cluster: usize,
    slot: Slot,
}

pub(super) fn span(items: &Items, clusters: &[&Vec<Slot>]) -> Vec<Link> {
    let mut nodes = Vec::new();
    for (cluster, slots) in clusters.iter().enumerate() {
        for &slot in *slots {
            let anchors = items[slot].anchors.iter();
            nodes.extend(anchors.map(|&at| Node { at, cluster, slot }));
        }
    }
    // Stable, so that equal places keep the order of the board and the answer is always the same.
    nodes.sort_by_key(|n| n.at);
    let mut edges = candidates(&nodes);
    edges.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));

    let mut groups = Groups((0..clusters.len()).collect());
    let mut links = Vec::with_capacity(clusters.len() - 1);
    for (_, a, b) in edges {
        let (a, b) = (&nodes[a], &nodes[b]);
        if groups.join(a.cluster, b.cluster) {
            links.push(Link {
                from: (a.slot, a.at),
                to: (b.slot, b.at),
            });
        }
    }
    links
}

/// The edges worth looking at, with their lengths. Each joins two clusters.
fn candidates(nodes: &[Node]) -> Vec<(f64, usize, usize)> {
    let mut edges = Vec::new();
    let mut add = |a: usize, b: usize| {
        if nodes[a].cluster != nodes[b].cluster {
            edges.push((nodes[a].at.distance(nodes[b].at), a.min(b), a.max(b)));
        }
    };
    // The first node at each place stands for all of them.
    let mut spots = Vec::new();
    let mut start = 0;
    for group in nodes.chunk_by(|a, b| a.at == b.at) {
        (start + 1..start + group.len()).for_each(|other| add(other - 1, other));
        spots.push(start);
        start += group.len();
    }
    // The mesh is empty when all places are on one line. This path joins them then.
    spots.windows(2).for_each(|w| add(w[0], w[1]));

    let origin = nodes.first().map_or(Point::ZERO, |n| n.at);
    let points: Vec<_> = spots
        .iter()
        .map(|&s| nodes[s].at - origin)
        .map(|p| delaunator::Point {
            x: p.x as f64,
            y: p.y as f64,
        })
        .collect();
    let mesh = delaunator::triangulate(&points);
    for (edge, &from) in mesh.triangles.iter().enumerate() {
        // Every inner edge comes twice, once from each side.
        if mesh.halfedges[edge] == delaunator::EMPTY || edge < mesh.halfedges[edge] {
            add(spots[from], spots[mesh.triangles[delaunator::next_halfedge(edge)]]);
        }
    }
    edges
}

/// Which clusters are joined so far: each points to another of its group, or to itself.
struct Groups(Vec<usize>);

impl Groups {
    fn root(&mut self, mut i: usize) -> usize {
        while self.0[i] != i {
            self.0[i] = self.0[self.0[i]];
            i = self.0[i];
        }
        i
    }

    /// `false` when they already were.
    fn join(&mut self, a: usize, b: usize) -> bool {
        let (a, b) = (self.root(a), self.root(b));
        self.0[a.max(b)] = a.min(b);
        a != b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The length of the tree that is found by trying every pair.
    fn shortest(nodes: &[Node], clusters: usize) -> f64 {
        let mut joined = vec![false; clusters];
        joined[0] = true;
        let mut total = 0.0;
        for _ in 1..clusters {
            let pairs = nodes.iter().flat_map(|a| nodes.iter().map(move |b| (a, b)));
            let open = pairs.filter(|(a, b)| joined[a.cluster] && !joined[b.cluster]);
            let (length, next) = open
                .map(|(a, b)| (a.at.distance(b.at), b.cluster))
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .unwrap();
            joined[next] = true;
            total += length;
        }
        total
    }

    fn found(mut nodes: Vec<Node>, clusters: usize) -> (f64, usize) {
        nodes.sort_by_key(|n| n.at);
        let mut edges = candidates(&nodes);
        edges.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut groups = Groups((0..clusters).collect());
        let used = edges
            .iter()
            .filter(|e| groups.join(nodes[e.1].cluster, nodes[e.2].cluster));
        used.fold((0.0, 0), |(length, count), e| (length + e.0, count + 1))
    }

    #[test]
    fn the_mesh_holds_the_shortest_tree() {
        let mut state = 7u64;
        let mut random = |below: u64| {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((state >> 33) % below) as i64
        };
        for round in 0..40 {
            // Some rounds have all nodes on one line, and some have many in one place.
            let (wide, high) = [(1_000_000, 1_000_000), (1000, 1), (4, 4)][round % 3];
            let node = |i: usize, x: i64, y: i64| Node {
                at: Point::new(x, y),
                cluster: i % 12,
                slot: 0,
            };
            let nodes: Vec<_> = (0..60).map(|i| node(i, random(wide), random(high))).collect();
            let best = shortest(&nodes, 12);
            let (length, count) = found(nodes, 12);
            assert_eq!(count, 11);
            assert!((length - best).abs() < 1.0, "{round}: {length} {best}");
        }
    }
}
