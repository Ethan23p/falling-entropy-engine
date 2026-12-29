//! The universe as someone looking from outside sees it: everything positioned on the play field. It
//! is for drawing and for tests. Nothing in it goes back into a cell.

use crate::cell::{Constraint, Feedback};
use crate::{Field, Kind, Packet, Physics, Pos, Solid, Universe};

#[derive(Clone, Debug)]
pub struct Map {
    pub physics: Physics,
    pub cells: Vec<Placed>,
    pub solids: Vec<Solid>,
    /// The static packets of slate.
    pub slate: Vec<Pos>,
}

/// A cell and all it publishes, on the play field.
#[derive(Clone, Debug)]
pub struct Placed {
    pub position: Pos,
    /// Whether there is no cell here.
    pub wall: bool,
    pub phase: u32,
    pub step: usize,
    pub fields: Vec<Field>,
    pub cached: Vec<Packet>,
    /// What stops each cached packet, where it does stop.
    pub stopped: Vec<Vec<Constraint>>,
    pub feedback: Vec<Feedback>,
    pub moved: Vec<Packet>,
    /// Whether it may take its next step.
    pub ready: bool,
}

impl Placed {
    pub fn density(&self) -> &Field {
        self.fields.iter().find(|f| f.kind == Kind::Density).expect("every cell has a density field")
    }
}

impl Map {
    pub fn of(u: &Universe) -> Map {
        let place = |i: usize| {
            let (c, position) = (&u.cells[i], u.physics.space.spot(i));
            let stopped = |n: usize| {
                let all = c.cached[n].stopped_by(&u.feedback_for(i, n), &u.physics.constants);
                all.into_iter().map(|c| c.shifted(position)).collect()
            };
            Placed {
                position,
                wall: u.is_wall(i),
                phase: c.phase,
                step: c.step,
                fields: c.fields.iter().map(|f| f.shifted(position)).collect(),
                cached: c.cached.iter().map(|p| p.shifted(position)).collect(),
                stopped: (0..c.cached.len()).map(stopped).collect(),
                feedback: c.feedback.iter().map(|f| f.placed(position)).collect(),
                moved: c.moved.iter().map(|p| p.shifted(position)).collect(),
                ready: u.may_update(i),
            }
        };
        let cells = (0..u.cells.len()).map(place).collect();
        Map { physics: u.physics, cells, solids: u.solids().to_vec(), slate: u.slate().collect() }
    }

    pub fn packets(&self) -> impl Iterator<Item = &Packet> {
        self.cells.iter().flat_map(|c| &c.cached)
    }

    /// The local density `packet` meets at `p`: the others', its own mass left out.
    pub fn density_met(&self, packet: &Packet, p: Pos) -> f32 {
        let home = self.physics.space.region(packet.position);
        let field = |i: usize| {
            let all = *self.cells[i].density();
            if i == home { all.without(packet.mass, packet.position) } else { all }
        };
        self.physics.space.locale(p).into_iter().map(|i| field(i).at(p).max(0.0)).sum::<f32>() / 3.0
    }

    /// The local density at `p`: the average of the density fields of the three cells nearest it,
    /// each counting for nothing where it has fallen to 0.
    pub fn local_density(&self, p: Pos) -> f32 {
        self.physics.space.locale(p).into_iter().map(|i| self.cells[i].density().at(p).max(0.0)).sum::<f32>() / 3.0
    }
}
