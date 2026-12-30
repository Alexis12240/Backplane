//! The planes of `copper`: a net's zone fills, layer by layer, as a triangle mesh with one voltage per corner (linear finite elements for
//! the current in a thin sheet). What feeds a plane (a pad, a via's barrel, the end of a track) is a `Contact`: copper at one voltage, cut
//! out of the sheet, so the sheet's edge along it carries the contact's node. The mesh is made finer where the current bends most,
//! then every side is halved: the answer is the finer one, and how much it moved is the measure of how far it can be trusted.
use super::pcb3d::geom::{self, Pt, Ring};
use i_triangle::float::triangulatable::Triangulatable;
use std::collections::HashMap;

/// The most the answer may move when the mesh is halved, and what is aimed at.
pub const LIMIT: f64 = 0.02;
const AIM: f64 = 0.01;
/// The most triangles a mesh may have before it is halved (each becomes four).
const MOST: usize = 300_000;
/// How near a corner of the mesh is to a contact it lies on, mm (the overlay library's grid is far finer).
const ON: f64 = 1e-5;
/// Corners nearer than this, and splinters thinner, are rounding and not copper, mm: they carry nothing, and conductances without end
/// would drown the rest.
const FINE: f64 = 1e-4;
/// How far an outline may stray when it is thinned, mm: KiCad's own curves stray 5 um.
const SLACK: f64 = 0.003;
/// How well the currents balance while the mesh is still changing, as a share of the total.
const ROUGH: f64 = 1e-6;
pub const FREE: u32 = u32::MAX;

/// Copper of layer `layer` at the voltage of `node`, a convex ring in mm.
pub struct Contact { pub layer: usize, pub node: usize, pub ring: Ring, /** a pad's copper, not a via's or a track's */ pub pad: bool }

/// A circle, an oval or a round-cornered bar as 16 corners, with the area of the true ends (geom's own circles change with its detail).
pub fn oval(c: Pt, w: f64, h: f64, deg: f64) -> Ring {
    const N: usize = 16;
    let step = std::f64::consts::TAU / N as f64;
    let r = w.min(h) / 2.0;
    let (x, y, r2) = (w / 2.0 - r, h / 2.0 - r, r * (step / step.sin()).sqrt());
    let (s, k) = deg.to_radians().sin_cos();
    (0..N).map(|i| {
        let (q, p) = ((i as f64 + 0.5) * step).sin_cos();
        let (u, v) = (x * p.signum() + r2 * p, y * q.signum() + r2 * q);
        [c[0] + u * k + v * s, c[1] - u * s + v * k]
    }).collect()
}

fn seg_gap(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 == 0.0 { 0.0 } else { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) };
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
}
fn on_ring(p: Pt, r: &Ring, by: f64) -> bool { (0..r.len()).any(|i| seg_gap(p, r[i], r[(i + 1) % r.len()]) <= by) }
/// A ring without the corners it can do without: none of them is further than `slack` from what is left (Douglas and Peucker).
pub fn thin(r: &Ring, slack: f64) -> Ring {
    let n = r.len();
    // from the first corner to the one farthest from it and back
    let far = (0..n).max_by(|a, b| (r[*a][0] - r[0][0]).hypot(r[*a][1] - r[0][1]).total_cmp(&(r[*b][0] - r[0][0]).hypot(r[*b][1] - r[0][1]))).unwrap_or(0);
    let mut keep = vec![false; n];
    let mut todo = vec![(0, far), (far, n)];
    while let Some((a, b)) = todo.pop() {
        if a == b { continue }
        keep[a] = true;
        let gap = |i: &usize| seg_gap(r[*i], r[a], r[b % n]);
        if let Some(m) = (a + 1..b).max_by(|i, j| gap(i).total_cmp(&gap(j))).filter(|m| gap(m) > slack) { todo.extend([(a, m), (m, b)]) }
    }
    r.iter().zip(keep).filter(|p| p.1).map(|p| *p.0).collect()
}
type Bounds = (f64, f64, f64, f64);
fn bounds(r: &Ring) -> Bounds { geom::bounds(std::slice::from_ref(r)).unwrap_or((0.0, 0.0, -1.0, -1.0)) }
/// Whether two convex rings share a point: no side of either has the other wholly beyond it.
fn overlap(a: &Ring, b: &Ring) -> bool {
    let apart = |a: &Ring, b: &Ring| {
        let s = geom::area2(a).signum();
        (0..a.len()).any(|i| { let (p, q) = (a[i], a[(i + 1) % a.len()]); b.iter().all(|r| s * ((q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])) < 0.0) })
    };
    !apart(a, b) && !apart(b, a)
}
/// The nodes of contacts of one layer that lie on each other: they are one piece of copper.
pub fn touching(cs: &[Contact]) -> Vec<(usize, usize)> {
    let mut by: Vec<(Bounds, &Contact)> = cs.iter().map(|c| (bounds(&c.ring), c)).collect();
    by.sort_by(|a, b| a.0 .0.total_cmp(&b.0 .0));
    let mut out = vec![];
    for (i, (p, a)) in by.iter().enumerate() { for (q, b) in by[i + 1..].iter().take_while(|o| o.0 .0 <= p.2) {
        if a.layer == b.layer && a.node != b.node && q.1 <= p.3 && p.1 <= q.3 && overlap(&a.ring, &b.ring) { out.push((a.node, b.node)) }
    } }
    out
}

/// One layer's planes as a mesh. `tie` is the contact a corner lies on, by its place in `contacts`.
pub struct Sheet { pub layer: usize, pub siemens: f64, pub pts: Vec<Pt>, pub tris: Vec<[u32; 3]>, pub tie: Vec<u32>, /** the node, the ring, and whether it is a pad */ pub contacts: Vec<(usize, Ring, bool)> }

fn root(up: &mut [u32], mut i: u32) -> u32 { while up[i as usize] != i { up[i as usize] = up[up[i as usize] as usize]; i = up[i as usize] } i }
/// A side of the mesh, and the triangles on it (the second is `FREE` on the sheet's edge).
#[derive(Clone, Copy)]
pub struct Side { a: u32, b: u32, pub t: [u32; 2] }
/// The sides, and for each triangle the side across from each of its corners.
pub fn sides(tris: &[[u32; 3]]) -> (Vec<Side>, Vec<[u32; 3]>) {
    let mut all: Vec<(u32, u32, u32)> = tris.iter().enumerate().flat_map(|(t, v)| (0..3).map(move |k| { let (a, b) = (v[(k + 1) % 3], v[(k + 2) % 3]); (a.min(b), a.max(b), (t * 3 + k) as u32) })).collect();
    all.sort_unstable();
    let (mut out, mut of): (Vec<Side>, _) = (Vec::with_capacity(all.len() / 2), vec![[0u32; 3]; tris.len()]);
    for (a, b, c) in all {
        match out.last_mut() { Some(s) if s.a == a && s.b == b => s.t[1] = c / 3, _ => out.push(Side { a, b, t: [c / 3, FREE] }) }
        of[c as usize / 3][c as usize % 3] = out.len() as u32 - 1;
    }
    (out, of)
}

impl Sheet {
    /// `fills` as KiCad writes them (holes on seams), `siemens` from side to side of a square of the layer's copper.
    pub fn new(layer: usize, siemens: f64, fills: &[Ring], contacts: &[Contact]) -> Sheet {
        let whole: Vec<Ring> = fills.iter().flat_map(|f| geom::flat(&geom::even_odd(std::slice::from_ref(f)))).collect();
        let contacts: Vec<(usize, Ring, bool)> = contacts.iter().filter(|c| c.layer == layer).map(|c| (c.node, c.ring.clone(), c.pad)).collect();
        let cut: Vec<Ring> = contacts.iter().map(|c| geom::norm(c.1.clone())).collect();
        let whole: Vec<Ring> = geom::flat(&geom::union(&whole)).iter().map(|r| thin(r, SLACK)).filter(|r| r.len() > 2).collect();
        let open = geom::difference(&whole, &cut);
        let t = open.triangulate().into_delaunay().to_triangulation::<u32>();
        let area2 = |v: &[u32]| { let (a, b, c) = (t.points[v[0] as usize], t.points[v[1] as usize], t.points[v[2] as usize]); (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]) };
        let tris: Vec<[u32; 3]> = t.indices.chunks_exact(3).filter(|v| area2(v) != 0.0).map(|v| [v[0], v[1], v[2]]).collect();
        let mut s = Sheet { layer, siemens, tie: vec![FREE; t.points.len()], pts: t.points, tris, contacts };
        let boxes: Vec<Bounds> = s.contacts.iter().map(|c| bounds(&c.1)).collect();
        for e in sides(&s.tris).0.iter().filter(|e| e.t[1] == FREE) { for v in [e.a as usize, e.b as usize] {
            if s.tie[v] != FREE { continue }
            let p = s.pts[v];
            let hit = (0..boxes.len()).find(|i| { let b = boxes[*i]; p[0] >= b.0 - ON && p[1] >= b.1 - ON && p[0] <= b.2 + ON && p[1] <= b.3 + ON && on_ring(p, &s.contacts[*i].1, ON) });
            if let Some(i) = hit { s.tie[v] = i as u32 }
        } }
        s.weld();
        s.even();
        s.trim();
        s.foot(&mut vec![0.0; s.pts.len()]);
        s
    }
    /// Make one of the corners that lie on each other, but never of two contacts.
    fn weld(&mut self) {
        let mut to: Vec<u32> = (0..self.pts.len() as u32).collect();
        for e in sides(&self.tris).0 {
            let (a, b) = (self.pts[e.a as usize], self.pts[e.b as usize]);
            if (a[0] - b[0]).hypot(a[1] - b[1]) >= FINE { continue }
            let (a, b) = (root(&mut to, e.a), root(&mut to, e.b));
            let (s, t) = (self.tie[a as usize], self.tie[b as usize]);
            if a == b || s != t && s != FREE && t != FREE { continue }
            if s == FREE { to[a as usize] = b } else { to[b as usize] = a }
        }
        for t in &mut self.tris { *t = t.map(|i| root(&mut to, i)) }
        self.tris.retain(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0]);
    }
    /// Drop the splinters on the sheet's edge: corners that rounding left a hair off a straight side.
    fn trim(&mut self) {
        loop {
            let of = sides(&self.tris);
            let was = self.tris.len();
            let pts = &self.pts;
            let mut k = 0;
            self.tris.retain(|t| {
                let p = t.map(|i| pts[i as usize]);
                let area2 = ((p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1])).abs();
                let long = |c: usize| { let (a, b) = (p[(c + 1) % 3], p[(c + 2) % 3]); (a[0] - b[0]).hypot(a[1] - b[1]) };
                let c = (0..3).max_by(|a, b| long(*a).total_cmp(&long(*b))).unwrap_or(0);
                k += 1;
                !(of.0[of.1[k - 1][c] as usize].t[1] == FREE && area2 < FINE * long(c))
            });
            if self.tris.len() == was { return }
        }
    }
    /// Turn sides until no two triangles on one have more than half a turn across from it (Delaunay): no corner is needlessly flat, and no
    /// conductance is negative.
    fn even(&mut self) {
        let (mut es, mut of) = sides(&self.tris);
        // a turned side asks for a look at the four round it
        let (mut todo, mut on): (Vec<u32>, _) = ((0..es.len() as u32).collect(), vec![true; es.len()]);
        // (turning always ends; the count is against rounding that goes round in a ring)
        let mut left = es.len() * 20;
        while let Some(e) = todo.pop() {
            on[e as usize] = false;
            let Side { a, b, t: [s, t] } = es[e as usize];
            if t == FREE { continue }
            let (s, t) = (s as usize, t as usize);
            let across = |t: usize| self.tris[t][(0..3).find(|k| of[t][*k] == e).unwrap_or(0)];
            let (c, d) = (across(s), across(t));
            let p = [a, b, c, d].map(|i| self.pts[i as usize]);
            // the cotangents at c and d, over one denominator
            let angle = |o: Pt| { let (u, v) = ([p[0][0] - o[0], p[0][1] - o[1]], [p[1][0] - o[0], p[1][1] - o[1]]); (u[0] * v[0] + u[1] * v[1], (u[0] * v[1] - u[1] * v[0]).abs()) };
            let ((cc, cs), (dc, ds)) = (angle(p[2]), angle(p[3]));
            if cc * ds + dc * cs >= -1e-9 * (cc.abs() * ds + dc.abs() * cs) || cs * ds == 0.0 { continue }
            if left == 0 { break }
            left -= 1;
            let side = |t: usize, v: u32| of[t][(0..3).find(|k| self.tris[t][*k] == v).unwrap_or(0)];
            let (ca, cb, da, db) = (side(s, b), side(s, a), side(t, b), side(t, a));
            self.tris[s] = [c, d, a]; of[s] = [da, ca, e];
            self.tris[t] = [c, d, b]; of[t] = [db, cb, e];
            es[e as usize] = Side { a: c.min(d), b: c.max(d), t: [s as u32, t as u32] };
            for (side, was, now) in [(da, t, s), (cb, s, t)] { for x in &mut es[side as usize].t { if *x == was as u32 { *x = now as u32 } } }
            for side in [ca, cb, da, db] { if !std::mem::replace(&mut on[side as usize], true) { todo.push(side) } }
        }
    }
    /// Give each corner that sees a side of the sheet's edge under more than a right angle its foot on that side. Without it the conductance along the
    /// side is negative, which holds the three together as no smaller network does, and the search for the volts takes ten times the steps. `v` is
    /// carried over to the new corners.
    fn foot(&mut self, v: &mut Vec<f64>) {
        for _ in 0..20 {
            let (es, of) = sides(&self.tris);
            let mut out = Vec::with_capacity(self.tris.len());
            for (c, of) in self.tris.iter().zip(&of) {
                let foot = (0..3).find_map(|k| {
                    if es[of[k] as usize].t[1] != FREE { return None }
                    let [o, a, b] = [c[k], c[(k + 1) % 3], c[(k + 2) % 3]].map(|i| self.pts[i as usize]);
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    let (cos, sin) = ((a[0] - o[0]) * (b[0] - o[0]) + (a[1] - o[1]) * (b[1] - o[1]), (dx * (o[1] - a[1]) - dy * (o[0] - a[0])).abs());
                    let long = dx.hypot(dy);
                    let s = ((o[0] - a[0]) * dx + (o[1] - a[1]) * dy) / (long * long);
                    (cos < -0.05 * sin && s.min(1.0 - s) * long > FINE).then_some((k, s, [a[0] + s * dx, a[1] + s * dy]))
                });
                let Some((k, s, p)) = foot else { out.push(*c); continue };
                let (o, a, b, new) = (c[k], c[(k + 1) % 3], c[(k + 2) % 3], self.pts.len() as u32);
                self.tie.push(self.tie_between(a as usize, b as usize, p));
                self.pts.push(p);
                v.push(v[a as usize] + s * (v[b as usize] - v[a as usize]));
                out.extend([[o, a, new], [o, new, b]]);
            }
            if out.len() == self.tris.len() { return }
            self.tris = out;
            self.even();
        }
    }
    /// The contact that a point `p` between two corners of the sheet's edge lies on: along a contact, it is on it too.
    fn tie_between(&self, a: usize, b: usize, p: Pt) -> u32 {
        let (a, b) = (self.tie[a], self.tie[b]);
        if a == FREE || b == FREE { return FREE }
        [a, b].into_iter().find(|t| on_ring(p, &self.contacts[*t as usize].1, 2.0 * FINE)).unwrap_or(FREE)
    }
    /// The nodes that each connected piece of the sheet joins.
    pub fn parts(&self) -> Vec<Vec<usize>> {
        let mut up: Vec<u32> = (0..self.pts.len() as u32).collect();
        for t in &self.tris { for k in 1..3 { let (a, b) = (root(&mut up, t[0]), root(&mut up, t[k])); up[a.max(b) as usize] = a.min(b) } }
        let mut out: HashMap<u32, Vec<usize>> = HashMap::new();
        for (i, t) in self.tie.iter().enumerate() { if *t != FREE { out.entry(root(&mut up, i as u32)).or_default().push(self.contacts[*t as usize].0) } }
        out.into_values().collect()
    }
    /// Each corner's place among all unknowns: its contact's, else its own from `next` on.
    pub fn places(&self, at: &[usize], next: &mut usize) -> Vec<usize> {
        self.tie.iter().map(|t| if *t == FREE { *next += 1; *next - 1 } else { at[self.contacts[*t as usize].0] }).collect()
    }
    /// The sheet as conductances between corners: half the cotangent of the angle across from a side, per triangle.
    fn conductances(&self) -> impl Iterator<Item = (u32, u32, f64)> + '_ {
        self.tris.iter().flat_map(move |v| {
            let p = v.map(|i| self.pts[i as usize]);
            let area2 = ((p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1])).abs();
            (0..3).map(move |k| {
                let (o, a, b) = (p[k], p[(k + 1) % 3], p[(k + 2) % 3]);
                (v[(k + 1) % 3], v[(k + 2) % 3], self.siemens * ((a[0] - o[0]) * (b[0] - o[0]) + (a[1] - o[1]) * (b[1] - o[1])) / (2.0 * area2))
            })
        })
    }
    /// The watts lost in each triangle with these volts at the corners.
    pub fn losses(&self, v: &[f64]) -> Vec<f64> {
        let all: Vec<_> = self.conductances().map(|(a, b, g)| g * (v[a as usize] - v[b as usize]).powi(2)).collect();
        all.chunks_exact(3).map(|w| w.iter().sum()).collect()
    }
    /// How much each triangle has wrong, squared: the current that does not go on across its sides (nor stop at the sheet's edge).
    fn error(&self, v: &[f64]) -> Vec<f64> {
        let grad: Vec<Pt> = self.tris.iter().map(|t| {
            let (p, u) = (t.map(|i| self.pts[i as usize]), t.map(|i| v[i as usize]));
            let (ax, ay, bx, by) = (p[1][0] - p[0][0], p[1][1] - p[0][1], p[2][0] - p[0][0], p[2][1] - p[0][1]);
            let (d, s, q) = (ax * by - bx * ay, u[1] - u[0], u[2] - u[0]);
            [(s * by - q * ay) / d, (q * ax - s * bx) / d]
        }).collect();
        let mut out = vec![0.0; self.tris.len()];
        for e in sides(&self.tris).0 {
            let (a, b) = (self.pts[e.a as usize], self.pts[e.b as usize]);
            let along = |t: u32| { let g = grad[t as usize]; g[0] * (b[1] - a[1]) - g[1] * (b[0] - a[0]) }; // the slope across the side, times its length
            if e.t[1] != FREE { let j = (along(e.t[0]) - along(e.t[1])).powi(2) * self.siemens; out[e.t[0] as usize] += j / 2.0; out[e.t[1] as usize] += j / 2.0 }
            else if self.tie[e.a as usize] == FREE || self.tie[e.b as usize] == FREE { out[e.t[0] as usize] += along(e.t[0]).powi(2) * self.siemens }
        }
        out
    }
    /// Cut the marked triangles in four, and their neighbours as far as it takes for sides to meet: always the longest side first,
    /// which keeps the angles. `v` is carried over to the new corners.
    fn refine(&mut self, marked: &[bool], v: &mut Vec<f64>) {
        let (es, of) = sides(&self.tris);
        let long = |e: u32| { let s = &es[e as usize]; let (a, b) = (self.pts[s.a as usize], self.pts[s.b as usize]); (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) };
        let longest: Vec<usize> = of.iter().map(|o| (0..3).max_by(|x, y| long(o[*x]).total_cmp(&long(o[*y])).then(o[*x].cmp(&o[*y]))).unwrap_or(0)).collect();
        let mut mid = vec![FREE; es.len()];
        let mut todo: Vec<u32> = (0..of.len()).filter(|t| marked[*t]).flat_map(|t| of[t]).collect();
        while let Some(e) = todo.pop() {
            if mid[e as usize] != FREE { continue }
            let s = &es[e as usize];
            let (a, b) = (s.a as usize, s.b as usize);
            let p = [(self.pts[a][0] + self.pts[b][0]) / 2.0, (self.pts[a][1] + self.pts[b][1]) / 2.0];
            let tie = if s.t[1] == FREE { self.tie_between(a, b, p) } else { FREE };
            mid[e as usize] = self.pts.len() as u32;
            self.pts.push(p); self.tie.push(tie); v.push((v[a] + v[b]) / 2.0);
            for t in s.t { if t != FREE { todo.push(of[t as usize][longest[t as usize]]) } }
        }
        let mut out = Vec::with_capacity(self.tris.len() * 4);
        for (t, c) in self.tris.iter().enumerate() {
            let k = longest[t];
            let (a, b, d) = (c[k], c[(k + 1) % 3], c[(k + 2) % 3]);
            let (m, ab, ad) = (mid[of[t][k] as usize], mid[of[t][(k + 2) % 3] as usize], mid[of[t][(k + 1) % 3] as usize]);
            if m == FREE { out.push(*c); continue }
            if ab == FREE { out.push([a, b, m]) } else { out.extend([[a, ab, m], [ab, b, m]]) }
            if ad == FREE { out.push([a, m, d]) } else { out.extend([[a, m, ad], [ad, m, d]]) }
        }
        self.tris = out;
    }
}

/// The net with its planes: `res` are conductances between nodes below `n`, `at` a node's place among them.
pub struct Whole<'a> { pub n: usize, pub at: &'a [usize], pub res: &'a [(usize, usize, f64)], pub src: usize, pub draw: &'a HashMap<usize, f64>, /** the share of the farthest load's volts that is the least a load's own are held against */ pub floor: f64 }
/// The volts below the source at each node, every conductance they were found with, each sheet's loss, and how much halving the mesh moved a load.
pub struct Found { pub v: Vec<f64>, pub all: Vec<(usize, usize, f64)>, pub loss: Vec<f64>, pub moved: f64, /** the volts at each sheet's corners */ pub vs: Vec<Vec<f64>> }

impl Whole<'_> {
    /// Solve with the sheets as they are, from `vs` on; `vs` becomes each sheet's corners' volts.
    fn pass(&self, sheets: &[Sheet], done: f64, net: &mut Vec<f64>, vs: &mut [Vec<f64>]) -> Result<(Vec<(usize, usize, f64)>, Vec<f64>), String> {
        let mut all = self.res.to_vec();
        let mut n = self.n;
        let mut x = std::mem::take(net);
        x.resize(n, 0.0);
        let places: Vec<Vec<usize>> = sheets.iter().map(|s| s.places(self.at, &mut n)).collect();
        x.resize(n, 0.0);
        for ((s, p), v) in sheets.iter().zip(&places).zip(vs.iter()) {
            all.extend(s.conductances().map(|(a, b, g)| (p[a as usize], p[b as usize], g)).filter(|e| e.0 != e.1));
            for (i, (at, t)) in p.iter().zip(&s.tie).enumerate() { if *t == FREE { x[*at] = v[i] } }
        }
        conjugate(n, &all, self.src, self.draw, done, &mut x)?;
        for (p, v) in places.iter().zip(vs.iter_mut()) { *v = p.iter().map(|i| x[*i]).collect() }
        let loss = sheets.iter().zip(vs.iter()).map(|(s, v)| s.conductances().map(|(a, b, g)| g * (v[a as usize] - v[b as usize]).powi(2)).sum()).collect();
        *net = x;
        Ok((all, loss))
    }
    pub fn settle(&self, sheets: &mut [Sheet], loads: &[usize]) -> Result<Found, String> {
        let size = |s: &[Sheet]| s.iter().map(|s| s.tris.len()).sum::<usize>();
        if size(sheets) > MOST { return Err(format!("the planes are too detailed to mesh ({} triangles)", size(sheets))) }
        let (mut net, mut vs) = (vec![], sheets.iter().map(|s| vec![0.0; s.pts.len()]).collect::<Vec<_>>());
        self.pass(sheets, ROUGH, &mut net, &mut vs)?;
        // (a load that is all but at the source's volts, among others that are not, is held to a share of the farthest one's)
        let moved = |a: &[f64], b: &[f64]| { let far = loads.iter().map(|l| b[*l].abs()).fold(0.0, f64::max) * self.floor; loads.iter().map(|l| (b[*l] - a[*l]).abs() / b[*l].abs().max(far)).fold(0.0, f64::max) };
        loop {
            // finer where the most is wrong: the worst triangles that make up four fifths of it, until a round changes little
            let mut calm = false;
            while !calm && size(sheets) < MOST / 2 {
                let wrong: Vec<Vec<f64>> = sheets.iter().zip(&vs).map(|(s, v)| s.error(v)).collect();
                let mut worst: Vec<f64> = wrong.iter().flatten().copied().collect();
                worst.sort_unstable_by(|a, b| b.total_cmp(a));
                let (most, mut sum) = (worst.iter().sum::<f64>() * 0.8, 0.0);
                let least = worst.iter().find(|w| { sum += **w; sum >= most }).copied().unwrap_or(0.0);
                if least <= 0.0 { break }
                for ((s, v), w) in sheets.iter_mut().zip(vs.iter_mut()).zip(&wrong) { s.refine(&w.iter().map(|w| *w >= least).collect::<Vec<_>>(), v); s.even(); s.foot(v) }
                let was = net.clone();
                self.pass(sheets, ROUGH, &mut net, &mut vs)?;
                calm = moved(&was, &net) < AIM / 2.0;
            }
            // then every side in two
            let whole = size(sheets) <= MOST;
            if !whole { return Err("the planes are too detailed to mesh as finely as the answer needs".into()) }
            for (s, v) in sheets.iter_mut().zip(vs.iter_mut()) { let all = vec![true; s.tris.len()]; s.refine(&all, v); s.even(); s.foot(v) }
            let was = net.clone();
            let (all, loss) = self.pass(sheets, 1e-8, &mut net, &mut vs)?;
            let moved = moved(&was, &net);
            if moved <= AIM || moved <= LIMIT && size(sheets) >= MOST / 2 { return Ok(Found { v: net, all, loss, moved, vs }) }
            if size(sheets) >= MOST / 2 { return Err(format!("the answer still moves {:.1} % when the mesh is halved", moved * 100.0)) }
        }
    }
}

/// A network of conductances, each node's to its neighbours and one to the source's own voltage; and the smaller network its nodes are
/// gathered into, whose solution steers this one's (algebraic multigrid by aggregation).
#[derive(Clone)]
struct Level { diag: Vec<f64>, row: Vec<usize>, col: Vec<u32>, val: Vec<f64>, to: Vec<u32> }

impl Level {
    fn new(ground: &[f64], g: &[(u32, u32, f64)]) -> Level {
        let n = ground.len();
        let mut row = vec![0usize; n + 1];
        for e in g { row[e.0 as usize + 1] += 1; row[e.1 as usize + 1] += 1 }
        for i in 0..n { row[i + 1] += row[i] }
        let (mut at, mut diag, mut col, mut val) = (row.clone(), ground.to_vec(), vec![0u32; row[n]], vec![0.0; row[n]]);
        for &(a, b, s) in g { for (i, j) in [(a, b), (b, a)] { let i = i as usize; diag[i] += s; col[at[i]] = j; val[at[i]] = s; at[i] += 1 } }
        Level { diag, row, col, val, to: vec![] }
    }
    fn near(&self, i: usize) -> impl Iterator<Item = (usize, f64)> + '_ { (self.row[i]..self.row[i + 1]).map(|k| (self.col[k] as usize, self.val[k])) }
    fn times(&self, v: &[f64], out: &mut [f64]) { for (i, o) in out.iter_mut().enumerate() { *o = self.diag[i] * v[i] - self.near(i).map(|(j, s)| s * v[j]).sum::<f64>() } }
    /// One round of setting each node by its neighbours.
    fn smooth(&self, r: &[f64], x: &mut [f64], back: bool) {
        let mut set = |i: usize| if self.diag[i] > 0.0 { x[i] = (r[i] + self.near(i).map(|(j, s)| s * x[j]).sum::<f64>()) / self.diag[i] };
        if back { (0..r.len()).rev().for_each(&mut set) } else { (0..r.len()).for_each(&mut set) }
    }
    /// Each node with the free neighbour it is tied to the most, or into the group of the one it is tied to the most when no free one comes near that; a node without neighbours in none.
    fn pairs(&self) -> (Vec<u32>, usize) {
        let (mut to, mut n) = (vec![FREE; self.diag.len()], 0);
        for i in 0..to.len() {
            if to[i] != FREE { continue }
            let Some((top, best)) = self.near(i).max_by(|a, b| a.1.total_cmp(&b.1)) else { continue };
            // (one that is tied far more to a group than to any free one goes with the group: with the other, two that move together would be held apart)
            match self.near(i).filter(|(j, s)| to[*j] == FREE && *s >= best * 0.25).max_by(|a, b| a.1.total_cmp(&b.1)) {
                Some((j, _)) => { to[i] = n; to[j] = n; n += 1 }
                None => to[i] = to[top],
            }
        }
        (to, n as usize)
    }
}
/// The conductances `g` between groups instead of nodes.
fn gather(ground: &[f64], g: &[(u32, u32, f64)], to: &[u32], n: usize) -> (Vec<f64>, Vec<(u32, u32, f64)>) {
    let mut sum = vec![0.0; n];
    for (s, t) in ground.iter().zip(to) { if *t != FREE { sum[*t as usize] += s } }
    let mut out: Vec<(u32, u32, f64)> = g.iter().map(|e| (to[e.0 as usize], to[e.1 as usize], e.2)).filter(|e| e.0 != e.1).map(|e| (e.0.min(e.1), e.0.max(e.1), e.2)).collect();
    merge(&mut out);
    (sum, out)
}
fn merge(g: &mut Vec<(u32, u32, f64)>) {
    g.sort_unstable_by_key(|e| (e.0, e.1));
    g.dedup_by(|b, a| (a.0, a.1) == (b.0, b.1) && { a.2 += b.2; true });
}
fn dot(a: &[f64], b: &[f64]) -> f64 { a.iter().zip(b).map(|(a, b)| a * b).sum() }

/// A guess at the volts for currents `r`: smooth, two steps of conjugate gradients on the smaller network, smooth back.
fn guess(ls: &[Level], r: &[f64]) -> Vec<f64> {
    let (l, n) = (&ls[0], r.len());
    let mut x = vec![0.0; n];
    l.smooth(r, &mut x, false);
    if ls.len() == 1 { for _ in 0..8 { l.smooth(r, &mut x, true); l.smooth(r, &mut x, false) } l.smooth(r, &mut x, true); return x }
    let mut left = vec![0.0; n];
    l.times(&x, &mut left);
    let m = ls[1].diag.len();
    let mut rc = vec![0.0; m];
    for i in 0..n { if l.to[i] != FREE { rc[l.to[i] as usize] += r[i] - left[i] } }
    let mut xc = vec![0.0; m];
    let (mut p, mut ap, mut was): (Vec<f64>, Vec<f64>, f64) = (vec![], vec![0.0; m], 0.0);
    for step in 0..2 {
        let z = guess(&ls[1..], &rc);
        // made square to the first direction, whatever `guess` did (it is not the same map twice)
        p = if step == 0 { z } else { let b = dot(&z, &ap) / was; z.iter().zip(&p).map(|(z, p)| z - b * p).collect() };
        ls[1].times(&p, &mut ap);
        was = dot(&p, &ap);
        if was <= 0.0 { break }
        let a = dot(&p, &rc) / was;
        for i in 0..m { xc[i] += a * p[i]; rc[i] -= a * ap[i] }
    }
    for i in 0..n { if l.to[i] != FREE { x[i] += xc[l.to[i] as usize] } }
    l.smooth(r, &mut x, true);
    x
}

/// Volts below `src`, in `x` (where the search starts too), with `draw` amps taken out.
pub(super) fn conjugate(n: usize, g: &[(usize, usize, f64)], src: usize, draw: &HashMap<usize, f64>, done: f64, x: &mut [f64]) -> Result<(), String> { let mut all = vec![0.0; n]; for (i, a) in draw { all[*i] += a } Net::new(n, g, src).solve(&[], &all, done, x) }

/// A network ready to be solved: gathering its nodes takes as long as an answer or two, and rests on nothing but the conductances between
/// them, so what only the way to the source changes in (the heat a board gives to the air, or holds) is asked of the same one.
#[derive(Clone)]
pub(super) struct Net { src: usize, /** each node's own conductance to the source */ ground: Vec<f64>, whole: Level, ls: Vec<Level>, /** each level's `diag` without the ways to the source: the whole one's, then those that steer */ own: Vec<Vec<f64>> }
impl Net {
    pub fn new(n: usize, g: &[(usize, usize, f64)], src: usize) -> Net {
        let (mut ground, mut all, none) = (vec![0.0; n], Vec::with_capacity(g.len()), vec![0.0; n]);
        for &(a, b, s) in g { if a == src { ground[b] += s } else if b == src { ground[a] += s } else { all.push((a.min(b) as u32, a.max(b) as u32, s)) } }
        merge(&mut all);
        let whole = Level::new(&none, &all);
        // the few negative conductances (a flat corner on the sheet's edge) are left out of what steers
        all.iter_mut().for_each(|e| e.2 = e.2.max(0.0));
        let mut ls = vec![Level::new(&none, &all)];
        while let Some(l) = ls.last_mut().filter(|l| l.diag.len() > 30) {
            let (one, m) = l.pairs();
            let (sum, some) = gather(&vec![0.0; l.diag.len()], &all, &one, m);
            let (two, k) = Level::new(&sum, &some).pairs();
            // a group that has no neighbour left stands by itself
            let (mut two, mut k) = (two, k);
            for t in &mut two { if *t == FREE { *t = k as u32; k += 1 } }
            if k == 0 || k >= l.diag.len() { break }
            let none;
            (none, all) = gather(&sum, &some, &two, k);
            l.to = one.iter().map(|t| if *t == FREE { FREE } else { two[*t as usize] }).collect();
            ls.push(Level::new(&none, &all));
        }
        let own = std::iter::once(&whole).chain(&ls).map(|l| l.diag.clone()).collect();
        Net { src, ground, whole, ls, own }
    }
    /// The volts below the source, in `x`, with `more` conductance from nodes to the source besides the network's own: conjugate gradients, steered by ever
    /// smaller networks. Stops when no node is out of balance by more than `done` of the current.
    pub fn solve(&mut self, more: &[(usize, f64)], draw: &[f64], done: f64, x: &mut [f64]) -> Result<(), String> {
        let (n, src) = (self.ground.len(), self.src);
        x[src] = 0.0;
        let mut ground = self.ground.clone();
        for (i, s) in more { ground[*i] += s }
        let with = |l: &mut Level, own: &[f64], ground: &[f64]| for (d, (o, g)) in l.diag.iter_mut().zip(own.iter().zip(ground)) { *d = o + g };
        with(&mut self.whole, &self.own[0], &ground);
        ground.iter_mut().for_each(|s| *s = s.max(0.0));
        for i in 0..self.ls.len() {
            with(&mut self.ls[i], &self.own[i + 1], &ground);
            let Some(next) = self.ls.get(i + 1) else { break };
            let mut sum = vec![0.0; next.diag.len()];
            for (s, t) in ground.iter().zip(&self.ls[i].to) { if *t != FREE { sum[*t as usize] += s } }
            ground = sum;
        }
        let (whole, ls) = (&self.whole, &self.ls);
        // (loads may give as well as take: the current is what moves, not what is left of it)
        let done = draw.iter().map(|a| a.abs()).sum::<f64>() * done;
        let (mut r, mut ap) = (vec![0.0; n], vec![0.0; n]);
        whole.times(x, &mut ap);
        for i in 0..n { r[i] = if i == src { 0.0 } else { draw[i] - ap[i] } }
        let mut p = vec![0.0; n];
        let mut was = 0.0;
        for _ in 0..500 {
            if r.iter().all(|r| r.abs() <= done) { return Ok(()) }
            let z = guess(ls, &r);
            let b = if was > 0.0 { dot(&z, &ap) / was } else { 0.0 };
            for i in 0..n { p[i] = z[i] - b * p[i] }
            whole.times(&p, &mut ap);
            was = dot(&p, &ap);
            let a = dot(&p, &r) / was;
            for i in 0..n { x[i] += a * p[i]; r[i] -= a * ap[i] }
        }
        Err("the planes' currents did not settle".into())
    }
}
