//! The shadows of a board's parts: how high the parts stand over each place of its two faces, and how much light gets there, worked out once when a
//! part arrives and read by solid.wgsl (`standing`) and raster.rs alike. The web's relief.ts is the same.
use super::solid::Mesh;
use std::sync::{Arc, Mutex, Weak};

#[derive(Clone, Debug, PartialEq)]
pub struct Relief {
    pub size: (usize, usize), /** left and bottom, mm */ pub corner: [f32; 2], /** a cell's side, mm */ pub cell: f32, /** the height between the two faces */ pub mid: f32, /** and from it to each */ pub half: f32,
    /** four numbers a cell: how far what stands on the front is over it (mm) and the light on it, and the back's */ pub cells: Vec<[f32; 4]>,
}
const LONG: f32 = 256.0;
const MARGIN: f32 = 2.0;
const REACH: [f32; 4] = [0.8, 2.0, 4.5, 9.0];
const LAMP: [f32; 3] = [-0.42, 0.34, 0.84];
const STEPS: usize = 9;
impl Relief {
    /// The board's own, with no part on it yet.
    pub fn of(board: &Mesh) -> Option<Relief> {
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for t in &board.tris { for p in t.chunks_exact(3) { for a in 0..3 { lo[a] = lo[a].min(p[a]); hi[a] = hi[a].max(p[a]); } } }
        let (w, h) = (hi[0] - lo[0] + 2.0 * MARGIN, hi[1] - lo[1] + 2.0 * MARGIN);
        if !(w.is_finite() && h.is_finite() && hi[0] > lo[0]) { return None }
        let cell = (w.max(h) / LONG).max(0.05);
        let size = ((w / cell).ceil() as usize, (h / cell).ceil() as usize);
        Some(Relief { size, corner: [lo[0] - MARGIN, lo[1] - MARGIN], cell, mid: (lo[2] + hi[2]) / 2.0, half: (hi[2] - lo[2]) / 2.0, cells: vec![[0.0, 1.0, 0.0, 1.0]; size.0 * size.1] })
    }
    /// A part's triangles on it: each cell keeps the highest there is.
    pub fn stand(&mut self, part: &Mesh) {
        let (nx, ny) = self.size;
        for t in &part.tris {
            let u: [f32; 3] = std::array::from_fn(|k| (t[k * 3] - self.corner[0]) / self.cell - 0.5);
            let v: [f32; 3] = std::array::from_fn(|k| (t[k * 3 + 1] - self.corner[1]) / self.cell - 0.5);
            let area = (u[1] - u[0]) * (v[2] - v[0]) - (u[2] - u[0]) * (v[1] - v[0]);
            let ends = |x: &[f32; 3]| (x[0].min(x[1]).min(x[2]), x[0].max(x[1]).max(x[2]));
            let ((u0, u1), (v0, v1)) = (ends(&u), ends(&v));
            for side in 0..2 {
                let over: [f32; 3] = std::array::from_fn(|k| { let h = t[k * 3 + 2] - self.mid; (if side == 1 { -h } else { h }) - self.half });
                if !(ends(&over).1 > 0.0) { continue }
                let cells = &mut self.cells;
                let mut put = |i: f32, j: f32, h: f32| if i >= 0.0 && j >= 0.0 && i < nx as f32 && j < ny as f32 { let c = &mut cells[j as usize * nx + i as usize][side * 2]; *c = c.max(h); };
                for k in 0..3 { put(u[k].round(), v[k].round(), over[k]) }
                if area.abs() < 1e-6 { continue }
                for j in v0.ceil().max(0.0) as usize..=v1.min(ny as f32 - 1.0).max(0.0) as usize { for i in u0.ceil().max(0.0) as usize..=u1.min(nx as f32 - 1.0).max(0.0) as usize {
                    let (x, y) = (i as f32, j as f32);
                    let a = ((u[1] - x) * (v[2] - y) - (u[2] - x) * (v[1] - y)) / area;
                    let b = ((u[2] - x) * (v[0] - y) - (u[0] - x) * (v[2] - y)) / area;
                    let c = 1.0 - a - b;
                    if a >= -1e-4 && b >= -1e-4 && c >= -1e-4 { put(x, y, a * over[0] + b * over[1] + c * over[2]) }
                } }
            }
        }
    }
    /// How much light gets to the top of whatever stands at each cell, 0 to 1: less beside what is higher, and less behind it from the lamp.
    fn light(&mut self) {
        let ((nx, ny), cell) = (self.size, self.cell);
        let ways: [[f32; 2]; 8] = std::array::from_fn(|k| { let a = k as f32 * std::f32::consts::FRAC_PI_4; [a.cos(), a.sin()] });
        for side in 0..2 {
            let map: Vec<f32> = self.cells.iter().map(|c| c[side * 2]).collect();
            if !map.iter().any(|h| *h > 0.0) { for c in &mut self.cells { c[side * 2 + 1] = 1.0 } continue }
            let at = |i: f32, j: f32| map[(j.round().max(0.0) as usize).min(ny - 1) * nx + (i.round().max(0.0) as usize).min(nx - 1)];
            let rows = ny.div_ceil(std::thread::available_parallelism().map_or(4, |t| t.get()).min(8));
            std::thread::scope(|sc| for (n, band) in self.cells.chunks_mut(rows * nx).enumerate() {
                let (at, map, ways) = (&at, &map, &ways);
                sc.spawn(move || for (k, c) in band.iter_mut().enumerate() {
                    let (i, j) = ((k % nx) as f32, (n * rows + k / nx) as f32);
                    let z = map[(n * rows + k / nx) * nx + k % nx] + cell * 0.5;
                    let shut: f32 = ways.iter().map(|[x, y]| REACH.iter().map(|d| { let up = (at(i + x * d / cell, j + y * d / cell) - z).max(0.0); up * up / (up * up + d * d) }).fold(0.0, f32::max) / 8.0).sum();
                    let (mut dark, mut d) = (0f32, 0.4);
                    for _ in 0..STEPS { dark = dark.max(((at(i + LAMP[0] * d / cell, j + LAMP[1] * d / cell) - z - LAMP[2] * d) / (0.2 + 0.25 * d)).min(1.0)); d *= 1.6; }
                    c[side * 2 + 1] = (1.0 - 0.85 * shut) * (1.0 - 0.6 * dark);
                });
            });
        }
    }
    fn at(&self, x: f32, y: f32) -> [f32; 4] {
        let (nx, ny) = self.size;
        let u = ((x - self.corner[0]) / self.cell - 0.5).clamp(0.0, (nx - 1) as f32);
        let v = ((y - self.corner[1]) / self.cell - 0.5).clamp(0.0, (ny - 1) as f32);
        let (i, j) = (u as usize, v as usize);
        let (i1, j1, s, t) = ((i + 1).min(nx - 1), (j + 1).min(ny - 1), u - i as f32, v - j as f32);
        let c = &self.cells;
        std::array::from_fn(|k| (c[j * nx + i][k] * (1.0 - s) + c[j * nx + i1][k] * s) * (1.0 - t) + (c[j1 * nx + i][k] * (1.0 - s) + c[j1 * nx + i1][k] * s) * t)
    }
    /// How much light gets to a point among the parts, `n` its unit normal: a wall reads the ground beside its foot, and more light the higher it is.
    pub fn standing(&self, p: [f32; 3], n: [f32; 3]) -> f32 {
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let (side, k) = if p[2] > self.mid { (1.0, 0) } else { (-1.0, 2) };
        let z = side * (p[2] - self.mid) - self.half;
        let far = self.cell * 1.5;
        let (o, i) = (self.at(p[0] + n[0] * far, p[1] + n[1] * far), self.at(p[0] - n[0] * far, p[1] - n[1] * far));
        let up = (z / i[k].max(0.5)).clamp(0.0, 1.0);
        let under = ((o[k] - z - self.cell) / (self.cell * 3.0 + 1.0)).clamp(0.0, 1.0);
        // a part's own top: the grid is too coarse for the pins that stand on it, so they shade it less than they do the board
        let own = ((z - 0.3) / 1.2).clamp(0.0, 1.0) * n[2].abs();
        let (light, under) = (mix(o[k + 1], 1.0, 0.65 * own), under * (1.0 - 0.8 * own));
        mix(light, mix(light, 1.0, up) * mix(0.8, 1.0, up), 1.0 - n[2].abs()) * (1.0 - 0.55 * under)
    }
    /// What the shader reads: columns, rows, left, bottom, a cell's side, the height between the faces, from it to each, nothing; then the cells.
    pub fn pack(&self) -> Vec<f32> {
        let mut v = vec![self.size.0 as f32, self.size.1 as f32, self.corner[0], self.corner[1], self.cell, self.mid, self.half, 0.0];
        v.extend(self.cells.iter().flatten());
        v
    }
}
/// The relief of the board drawn last, with the parts it stands for (Weak: no later mesh can take their addresses). None without a board or parts.
pub fn of(board: Option<&Arc<Mesh>>, parts: &[Arc<Mesh>]) -> Option<Arc<Relief>> {
    static LAST: Mutex<Option<(Vec<Weak<Mesh>>, Arc<Relief>)>> = Mutex::new(None);
    let board = board.filter(|_| !parts.is_empty())?;
    let all: Vec<&Arc<Mesh>> = std::iter::once(board).chain(parts).collect();
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let had = last.take().filter(|(of, _)| of.len() <= all.len() && of.iter().zip(&all).all(|(w, m)| w.as_ptr() == Arc::as_ptr(m)));
    let (n, r) = match had { Some((of, r)) => (of.len(), r), None => (1, Arc::new(Relief::of(board)?)) };
    // a part that arrives is added to what stands already
    let r = if n == all.len() { r } else { let mut r = Arc::unwrap_or_clone(r); for p in &all[n..] { r.stand(p) } r.light(); Arc::new(r) };
    *last = Some((all.iter().map(|m| Arc::downgrade(m)).collect(), r.clone()));
    Some(r)
}

#[cfg(test)]
mod tests {
    use super::{super::solid::{LeftOut, Mesh}, of, Relief};
    use std::sync::Arc;
    fn slab(x0: f32, y0: f32, x1: f32, y1: f32, z0: f32, z1: f32) -> Mesh {
        let mut tris = vec![];
        for z in [z0, z1] { tris.push([x0, y0, z, x1, y0, z, x1, y1, z]); tris.push([x0, y0, z, x1, y1, z, x0, y1, z]); }
        let n = tris.len();
        Mesh { tris, normals: vec![[0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0]; n], colors: vec![0x808080; n], center: [0.0; 3], radius: 1.0, groups: vec![], refs: vec![], looks: vec![], without: LeftOut::Nothing }
    }
    #[test] fn relief_darkens_the_board_beside_a_part_and_not_far_from_it() {
        let (board, part) = (Arc::new(slab(0.0, 0.0, 60.0, 40.0, 0.0, 1.6)), Arc::new(slab(25.0, 15.0, 35.0, 25.0, 1.6, 9.6)));
        assert!(of(Some(&board), &[]).is_none() && of(None, &[part.clone()]).is_none());
        let r = of(Some(&board), &[part]).unwrap();
        let up = [0.0, 0.0, 1.0];
        let (beside, behind, far, top) = (r.standing([30.0, 26.0, 1.6], up), r.standing([30.0, 14.0, 1.6], up), r.standing([5.0, 35.0, 1.6], up), r.standing([30.0, 20.0, 9.6], up));
        assert!(beside < 0.85 && behind < beside && far > 0.99 && top > 0.99, "{beside} {behind} {far} {top}");
        let wall = |z: f32| r.standing([35.0, 20.0, z], [1.0, 0.0, 0.0]);
        assert!(wall(2.0) < wall(9.0) && wall(9.0) > 0.9, "a wall is darker at its foot: {} {}", wall(2.0), wall(9.0));
        assert!((r.standing([30.0, 14.0, 0.0], [0.0, 0.0, -1.0]) - 1.0).abs() < 1e-3, "the other face has nothing on it");
    }
    #[test] fn relief_adds_a_part_that_arrives_to_what_stands() {
        let board = Arc::new(slab(0.0, 0.0, 60.0, 40.0, 0.0, 1.6));
        let (a, b) = (Arc::new(slab(10.0, 10.0, 15.0, 15.0, 1.6, 5.0)), Arc::new(slab(40.0, 20.0, 50.0, 30.0, 1.6, 8.0)));
        of(Some(&board), &[a.clone()]);
        let grown = of(Some(&board), &[a.clone(), b.clone()]).unwrap();
        let mut whole = Relief::of(&board).unwrap(); whole.stand(&a); whole.stand(&b); whole.light();
        assert_eq!(*grown, whole);
    }
}
