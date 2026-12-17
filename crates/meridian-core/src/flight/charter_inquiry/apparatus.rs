//! Closed meshes of the four C01 physical parts, in source metres.
//! The receiver is face zero of each head. Its opposite face joins the support.
use crate::docking::{Basis3, RigidPose, Vec3};
use crate::station::OriginalStationData;

#[derive(Clone, Copy)]
pub(super) struct Part {
    center: Vec3,
    half_size: Vec3,
}

const fn part(center: Vec3, half_size: Vec3) -> Part {
    Part { center, half_size }
}

const HEAD: Vec3 = Vec3::new(1.0, 1.0, 1.0);
pub(super) const PARTS: [Part; 4] = [
    part(Vec3::new(0.0, 50.0, 2.0), Vec3::new(301.0, 51.0, 1.0)),
    part(Vec3::new(-300.0, 0.0, 0.0), HEAD),
    part(Vec3::new(0.0, 100.0, 0.0), HEAD),
    part(Vec3::new(300.0, 0.0, 0.0), HEAD),
];

const FACES: [[usize; 4]; 6] = [
    [0, 3, 2, 1],
    [4, 5, 6, 7],
    [0, 1, 5, 4],
    [1, 2, 6, 5],
    [2, 3, 7, 6],
    [3, 0, 4, 7],
];

impl Part {
    fn vertex(self, index: usize) -> Vec3 {
        let a = self.half_size;
        let p = self.center;
        Vec3::new(
            p.x + if matches!(index, 1 | 2 | 5 | 6) {
                a.x
            } else {
                -a.x
            },
            p.y + if matches!(index, 2 | 3 | 6 | 7) {
                a.y
            } else {
                -a.y
            },
            p.z + if index >= 4 { a.z } else { -a.z },
        )
    }

    fn face(self, index: usize) -> [Vec3; 4] {
        FACES[index].map(|i| self.vertex(i))
    }
}

/// Geometry in the reserved host frame. Rendering and swept player contact use
/// the same four closed indexed meshes, including both sides of each joint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CharterApparatus {
    pub(super) frame: RigidPose,
}

impl CharterApparatus {
    pub fn frame(self) -> RigidPose {
        self.frame
    }
    pub fn local_faces(self) -> impl Iterator<Item = (usize, usize, [Vec3; 4])> {
        PARTS.into_iter().enumerate().flat_map(|(member, part)| {
            (0..FACES.len()).map(move |face| (member, face, part.face(face)))
        })
    }
    pub(super) fn world_point(self, point: Vec3) -> Vec3 {
        let offset = self.frame.orientation.apply(point);
        let origin = self.frame.position;
        Vec3::new(
            origin.x + offset.x,
            origin.y + offset.y,
            origin.z + offset.z,
        )
    }
    pub(in crate::flight) fn motion_clear(
        self,
        data: &OriginalStationData,
        start: RigidPose,
        end: RigidPose,
        angular: f64,
    ) -> bool {
        // A rigid rotation cannot enlarge the source radius. The L1 bound
        // 301 + 101 + 3 encloses all four parts. An axis separating the
        // complete translation segment and both radii excludes any corner.
        let r = (405.0 + data.player_radius() + 1.0).next_up();
        let a = start.position;
        let b = end.position;
        let c = self.frame.position;
        if [(a.x, b.x, c.x), (a.y, b.y, c.y), (a.z, b.z, c.z)]
            .into_iter()
            .any(|(u, v, center)| {
                u.min(v) > (center + r).next_up() || u.max(v) < (center - r).next_down()
            })
        {
            return true;
        }
        PARTS.into_iter().all(|part| {
            let vertices: [Vec3; 8] = std::array::from_fn(|i| self.world_point(part.vertex(i)));
            let mut low = vertices[0];
            let mut high = vertices[0];
            for p in &vertices[1..] {
                low = Vec3::new(low.x.min(p.x), low.y.min(p.y), low.z.min(p.z));
                high = Vec3::new(high.x.max(p.x), high.y.max(p.y), high.z.max(p.z));
            }
            let triangles = FACES.into_iter().flat_map(|[a, b, c, d]| {
                [
                    [vertices[a], vertices[b], vertices[c]],
                    [vertices[a], vertices[c], vertices[d]],
                ]
            });
            data.motion_clear_geometry(start, end, angular, (low, high), triangles)
        })
    }
}

pub(super) fn envelope(orientation: Basis3) -> Option<f64> {
    if !joints_close(&PARTS) || !orientation.is_valid_rotation() {
        return None;
    }
    let mut bound = 0.0_f64;
    for part in PARTS {
        for i in 0..8 {
            let p = orientation.apply(part.vertex(i));
            let r = ((p.x.abs() + p.y.abs()).next_up() + p.z.abs()).next_up();
            bound = bound.max(r);
        }
    }
    Some((bound + 2000.0_f64.next_up()).next_up())
}

// Checked in exact source coordinates before the common rigid transform. All
// three head backs meet the support front over exactly 2 by 2 metres. No
// internal triangle is deleted to manufacture a gap or an unobstructed ray.
fn joints_close(parts: &[Part; 4]) -> bool {
    let front = parts[0].face(0);
    let mut previous_right = f64::NEG_INFINITY;
    for head in &parts[1..] {
        let back = head.face(1);
        let [low, right, high, _] = back;
        if !back.iter().all(|p| {
            p.z == front[0].z
                && (front[0].x..=front[2].x).contains(&p.x)
                && (front[0].y..=front[2].y).contains(&p.y)
        }) || right.x - low.x != 2.0
            || high.y - low.y != 2.0
            || previous_right >= low.x
            || head.face(0)[0].z >= low.z
        {
            return false;
        }
        previous_right = right.x;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn c01_charter_fixture_checks_three_exact_joint_areas_and_retains_closed_faces() {
        assert!(joints_close(&PARTS));
        for i in 1..4 {
            let mut gap = PARTS;
            gap[i].center.z -= 0.25;
            assert!(!joints_close(&gap));
            let mut intersection = PARTS;
            intersection[i].center.z += 0.25;
            assert!(!joints_close(&intersection));
            let mut mistaken_edge = PARTS;
            mistaken_edge[i].center.x = 301.0;
            assert!(!joints_close(&mistaken_edge));
        }
        // Every directed edge of each closed part has exactly one opposite use.
        for quad in FACES {
            for i in 0..4 {
                let (a, b) = (quad[i], quad[(i + 1) % 4]);
                assert_eq!(
                    FACES
                        .iter()
                        .flat_map(|f| (0..4).map(|j| (f[j], f[(j + 1) % 4])))
                        .filter(|&edge| edge == (b, a))
                        .count(),
                    1
                );
            }
        }
    }
}
