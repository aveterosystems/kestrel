//! Taking shapes out of a solid. Every surface is cut by the planes of the other shape, and the part of it that is still
//! a surface afterwards is kept.

use glam::DVec3;

use super::shaping::Triangle;

/// How far a corner can be from a plane, in millimetres, and still lie on it. Models are kept in single precision.
const NEAR: f64 = 1e-5;

/// What is left of a solid without the shapes in `cuts`, each of which is closed.
pub(super) fn carved(solid: &[Triangle], cuts: &[Vec<Triangle>]) -> Vec<Triangle> {
    let whole = Tree::of(solid);
    let trees: Vec<(Tree, [DVec3; 2])> = cuts.iter().map(|cut| (Tree::of(cut), reach(cut))).collect();
    // What lies in the same plane as a cut and looks the same way has nothing left behind it.
    let mut left: Vec<Triangle> = solid.to_vec();
    for (tree, room) in &trees {
        left = keep(left, tree, room, Keep::OUTSIDE);
    }
    let room = reach(solid);
    for (i, cut) in cuts.iter().enumerate() {
        let mut walls = keep(cut.clone(), &whole, &room, Keep::INSIDE);
        for (j, (tree, room)) in trees.iter().enumerate().filter(|(j, _)| *j != i) {
            // Of two cuts that share a wall one keeps it, and where they touch there is none.
            let same_is_front = i < j;
            walls = keep(
                walls,
                tree,
                room,
                Keep {
                    same_is_front,
                    opposite_is_front: false,
                    inside: false,
                },
            );
        }
        left.extend(walls.into_iter().map(turned_over));
    }
    left
}

/// Which parts of a surface to keep against a tree, and on which side what lies in one of its planes counts.
#[derive(Clone, Copy)]
struct Keep {
    inside: bool,
    /// What looks the same way as the plane counts as in front of it.
    same_is_front: bool,
    opposite_is_front: bool,
}

impl Keep {
    const OUTSIDE: Self = Self {
        inside: false,
        same_is_front: false,
        opposite_is_front: true,
    };
    const INSIDE: Self = Self {
        inside: true,
        same_is_front: true,
        opposite_is_front: true,
    };
}

fn keep(all: Vec<Triangle>, tree: &Tree, room: &[DVec3; 2], how: Keep) -> Vec<Triangle> {
    let mut kept = vec![];
    for triangle in all {
        let [low, high] = reach(&[triangle]);
        let is_apart = low.cmpgt(room[1] + NEAR).any() || high.cmplt(room[0] - NEAR).any();
        if is_apart {
            if !how.inside {
                kept.push(triangle);
            }
            continue;
        }
        let (mut parts, mut dropped) = (vec![], false);
        tree.sort(triangle, how, &mut parts, &mut dropped);
        // One that is kept whole stays whole, not in the parts that the planes made of it.
        match dropped {
            true => kept.extend(parts),
            false => kept.push(triangle),
        }
    }
    kept
}

/// The planes of a closed surface, each with those in front of it and behind it.
struct Tree {
    normal: DVec3,
    far: f64,
    front: Option<Box<Tree>>,
    back: Option<Box<Tree>>,
}

impl Tree {
    fn of(all: &[Triangle]) -> Self {
        Self::grown(all.to_vec()).map_or_else(
            || Self {
                normal: DVec3::Z,
                far: f64::NEG_INFINITY,
                front: None,
                back: None,
            },
            |tree| *tree,
        )
    }

    fn grown(all: Vec<Triangle>) -> Option<Box<Self>> {
        let first = all.first()?;
        let normal = plane(first);
        let mut tree = Self {
            normal,
            far: normal.dot(first.at[0]),
            front: None,
            back: None,
        };
        let (mut front, mut back) = (vec![], vec![]);
        for triangle in all {
            match tree.side(&triangle) {
                Side::On => {}
                Side::Front => front.push(triangle),
                Side::Back => back.push(triangle),
                Side::Both => tree.split(&triangle, &mut front, &mut back),
            }
        }
        tree.front = Self::grown(front);
        tree.back = Self::grown(back);
        Some(Box::new(tree))
    }

    fn side(&self, triangle: &Triangle) -> Side {
        let far = triangle.at.map(|p| self.normal.dot(p) - self.far);
        match (far.iter().any(|d| *d > NEAR), far.iter().any(|d| *d < -NEAR)) {
            (false, false) => Side::On,
            (true, false) => Side::Front,
            (false, true) => Side::Back,
            (true, true) => Side::Both,
        }
    }

    /// Sorts a triangle into the parts to keep, cut where the planes cross it.
    fn sort(&self, triangle: Triangle, how: Keep, kept: &mut Vec<Triangle>, dropped: &mut bool) {
        let (mut front, mut back) = (vec![], vec![]);
        match self.side(&triangle) {
            Side::On => {
                let is_front = match plane(&triangle).dot(self.normal) > 0.0 {
                    true => how.same_is_front,
                    false => how.opposite_is_front,
                };
                if is_front { &mut front } else { &mut back }.push(triangle);
            }
            Side::Front => front.push(triangle),
            Side::Back => back.push(triangle),
            Side::Both => self.split(&triangle, &mut front, &mut back),
        }
        for (parts, next, is_inside) in [(front, &self.front, false), (back, &self.back, true)] {
            for part in parts {
                match next {
                    Some(tree) => tree.sort(part, how, kept, dropped),
                    None if is_inside == how.inside => kept.push(part),
                    None => *dropped = true,
                }
            }
        }
    }

    /// Cuts a triangle along the plane.
    fn split(&self, triangle: &Triangle, front: &mut Vec<Triangle>, back: &mut Vec<Triangle>) {
        let corner = |i: usize| (triangle.at[i], triangle.normal[i]);
        let far = triangle.at.map(|p| self.normal.dot(p) - self.far);
        let (mut before, mut behind) = (vec![], vec![]);
        for i in 0..3 {
            let j = (i + 1) % 3;
            if far[i] >= -NEAR {
                before.push(corner(i));
            }
            if far[i] <= NEAR {
                behind.push(corner(i));
            }
            if (far[i] > NEAR && far[j] < -NEAR) || (far[i] < -NEAR && far[j] > NEAR) {
                let part = far[i] / (far[i] - far[j]);
                let between = |a: DVec3, b: DVec3| a + (b - a) * part;
                let at = between(triangle.at[i], triangle.at[j]);
                let normal = between(triangle.normal[i], triangle.normal[j]).normalize_or(triangle.normal[i]);
                before.push((at, normal));
                behind.push((at, normal));
            }
        }
        front.extend(fan(&before));
        back.extend(fan(&behind));
    }
}

enum Side {
    On,
    Front,
    Back,
    Both,
}

/// A flat shape without corners that turn in, as triangles.
fn fan(corners: &[(DVec3, DVec3)]) -> impl Iterator<Item = Triangle> + '_ {
    let made = corners.windows(2).skip(1).map(|pair| {
        let all = [corners[0], pair[0], pair[1]];
        Triangle {
            at: all.map(|c| c.0),
            normal: all.map(|c| c.1),
        }
    });
    made.filter(|t| (t.at[1] - t.at[0]).cross(t.at[2] - t.at[0]).length() > 1e-10)
}

fn plane(triangle: &Triangle) -> DVec3 {
    let [a, b, c] = triangle.at;
    (b - a).cross(c - a).normalize_or(DVec3::Z)
}

fn turned_over(triangle: Triangle) -> Triangle {
    let ([a, b, c], [i, j, k]) = (triangle.at, triangle.normal);
    Triangle {
        at: [a, c, b],
        normal: [-i, -k, -j],
    }
}

/// The room that triangles take, from the lowest corner to the highest.
pub(super) fn reach(all: &[Triangle]) -> [DVec3; 2] {
    let corners = all.iter().flat_map(|t| t.at);
    corners.fold([DVec3::INFINITY, DVec3::NEG_INFINITY], |[low, high], p| {
        [low.min(p), high.max(p)]
    })
}
