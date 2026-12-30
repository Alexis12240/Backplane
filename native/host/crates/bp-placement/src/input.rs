//! Read-only adapter for saved boards. No live IPC or board writer in this crate.
use super::*;
use bp_kicad_core::{
    board::prop,
    sexpr::{forms, parse, Sx},
};
use std::f64::consts::TAU;

fn num(x: &Sx, i: usize) -> Result<f64, String> {
    x.arg(i)
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("invalid {} argument {i}", x.name()))
}
fn point(x: &Sx) -> Result<P, String> {
    Ok(P(num(x, 0)?, num(x, 1)?))
}
fn polygon(x: &Sx) -> Result<Vec<P>, String> {
    let pts = x
        .get("pts")
        .args()
        .iter()
        .map(|p| {
            if p.name() == "xy" {
                point(p)
            } else {
                Err("unsupported polygon segment".into())
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    if pts.len() < 3 {
        return Err("short polygon".into());
    }
    Ok(pts)
}
// Chord error <= 0.005 mm. Reserve that distance on both convex and concave arcs.
fn curve(c: P, a: P, sweep: f64) -> Vec<P> {
    let n = (sweep.abs() * (a.dist(c) / 0.04).sqrt()).ceil().max(4.) as usize;
    (0..=n)
        .map(|i| c + (a - c).rotate((-sweep * i as f64 / n as f64).to_degrees()))
        .collect()
}
fn shape(x: &Sx) -> Result<(Vec<P>, bool), String> {
    match x.name().split_once('_').map(|t| t.1) {
        Some("poly") => Ok((polygon(x)?, true)),
        Some("circle") => Ok((
            curve(point(x.get("center"))?, point(x.get("end"))?, TAU),
            false,
        )),
        Some("rect") => Ok((
            Rect::new(point(x.get("start"))?, point(x.get("end"))?)
                .corners()
                .to_vec(),
            true,
        )),
        Some("line") => Ok((vec![point(x.get("start"))?, point(x.get("end"))?], false)),
        Some("arc") => {
            let a = point(x.get("start"))?;
            let u = point(x.get("mid"))? - a;
            let v = point(x.get("end"))? - a;
            let det = 2. * (u.0 * v.1 - u.1 * v.0);
            if det.abs() < 1e-12 {
                return Err("degenerate arc".into());
            }
            let c = a + P(u.sq() * v.1 - v.sq() * u.1, v.sq() * u.0 - u.sq() * v.0) * (1. / det);
            let angle = |p: P| (p.1 - c.1).atan2(p.0 - c.0);
            let delta = (angle(a + v) - angle(a)).rem_euclid(TAU);
            Ok((
                curve(c, a, if det > 0. { delta } else { delta - TAU }),
                false,
            ))
        }
        _ => Err(format!("unsupported geometry {}", x.name())),
    }
}
fn keepouts(f: &Sx, angle: f64) -> Result<Vec<Obstacle>, String> {
    let mut out = vec![];
    for z in f.all("zone") {
        let k = z.get("keepout");
        if k.attr("footprints") != "not_allowed" && k.attr("pads") != "not_allowed" {
            continue;
        }
        let mut mask = 0;
        for layer in z
            .get("layers")
            .args()
            .iter()
            .map(Sx::text)
            .chain([z.attr("layer")])
        {
            mask |= match layer {
                "F.Cu" => 1,
                "B.Cu" => 2,
                "*.Cu" | "F&B.Cu" => 3,
                _ => 0,
            };
        }
        for poly in z.all("polygon") {
            let r = Rect::bounds(polygon(poly)?.into_iter().map(|p| p.rotate(angle))).unwrap();
            out.push(Obstacle { mask, r });
        }
    }
    Ok(out)
}

/// Splits a courtyard of right angles into the largest rectangle that holds
/// `pads` and the rectangles left around it. None when it is one rectangle, is
/// not made of right angles, is open, or no rectangle inside it holds the pads:
/// the caller then uses the bounding box, which is never smaller.
fn split(lines: &[Line], pads: Rect) -> Option<(Rect, Vec<Rect>)> {
    const NEAR: f64 = 1e-4;
    let axis = |get: fn(P) -> f64| {
        let mut v: Vec<f64> = lines.iter().flat_map(|l| [get(l.0), get(l.1)]).collect();
        v.sort_by(f64::total_cmp);
        v.dedup_by(|a, b| *a - *b < NEAR);
        v
    };
    let (xs, ys) = (axis(|p| p.0), axis(|p| p.1));
    if xs.len() < 2 || ys.len() < 2 || xs.len() * ys.len() > 400 {
        return None;
    }
    if lines
        .iter()
        .any(|l| (l.0 .0 - l.1 .0).abs() >= NEAR && (l.0 .1 - l.1 .1).abs() >= NEAR)
    {
        return None;
    }
    let (w, h) = (xs.len() - 1, ys.len() - 1);
    let cell =
        |x0: usize, y0: usize, x1: usize, y1: usize| Rect(P(xs[x0], ys[y0]), P(xs[x1], ys[y1]));
    // Even-odd along each row, and again along each column: an open outline
    // disagrees with itself.
    let mut inside = vec![false; w * h];
    for y in 0..h {
        let at = (ys[y] + ys[y + 1]) / 2.;
        let mut on = false;
        for x in 0..=w {
            on ^= lines
                .iter()
                .filter(|l| {
                    (l.0 .0 - xs[x]).abs() < NEAR
                        && (l.1 .0 - xs[x]).abs() < NEAR
                        && (l.0 .1 > at) != (l.1 .1 > at)
                })
                .count()
                % 2
                == 1;
            if x < w {
                inside[y * w + x] = on
            }
        }
        if on {
            return None;
        }
    }
    for x in 0..w {
        let at = (xs[x] + xs[x + 1]) / 2.;
        let mut on = false;
        for y in 0..=h {
            on ^= lines
                .iter()
                .filter(|l| {
                    (l.0 .1 - ys[y]).abs() < NEAR
                        && (l.1 .1 - ys[y]).abs() < NEAR
                        && (l.0 .0 > at) != (l.1 .0 > at)
                })
                .count()
                % 2
                == 1;
            if on != (y < h && inside[y * w + x]) {
                return None;
            }
        }
    }
    if inside.iter().all(|&c| c) {
        return None;
    }
    // Largest rectangle of the cells still in `left`, holding `must`.
    let largest = |left: &[bool], must: Option<Rect>| {
        let mut best: Option<(f64, [usize; 4])> = None;
        for y0 in 0..h {
            for x0 in 0..w {
                let mut wide = w;
                for y1 in y0..h {
                    wide = (x0..wide).find(|x| !left[y1 * w + x]).unwrap_or(wide);
                    if wide <= x0 {
                        break;
                    }
                    let r = cell(x0, y0, wide, y1 + 1);
                    let area = r.size().0 * r.size().1;
                    if must.is_none_or(|m| r.grow(NEAR).union(m) == r.grow(NEAR))
                        && best.is_none_or(|b| area > b.0 + 1e-9)
                    {
                        best = Some((area, [x0, y0, wide, y1 + 1]))
                    }
                }
            }
        }
        best.map(|b| b.1)
    };
    let mut left = inside;
    let mut out = vec![];
    let mut must = Some(pads);
    while left.iter().any(|&c| c) {
        let [x0, y0, x1, y1] = largest(&left, must.take())?;
        for y in y0..y1 {
            left[y * w + x0..y * w + x1].fill(false);
        }
        out.push(cell(x0, y0, x1, y1));
    }
    let main = out.remove(0);
    Some((main, out))
}

/// Where a part goes before the solve: [x, y] or [x, y, degrees].
type Anchors = Map<String, Vec<f64>>;

fn footprint(f: &Sx, anchors: &Anchors) -> Result<Part, String> {
    let name = prop(f, "Reference").to_owned();
    let t = f.get("transform");
    let (xy, angle) = if t.name() == "transform" {
        if t.get("scale").name() == "scale" && point(t.get("scale"))? != P(1., 1.) {
            return Err(format!("scaled {name}"));
        }
        (point(t.get("translate"))?, num(t.get("rotate"), 0)?)
    } else {
        let a = f.get("at");
        (point(a)?, if a.arg(2).is_empty() { 0. } else { num(a, 2)? })
    };
    let to = anchors.get(&name);
    let (xy, angle, turned) = match to {
        Some(v) => {
            let to = v.get(2).copied().unwrap_or(angle);
            (P(v[0], v[1]), to, to - angle)
        }
        None => (xy, angle, 0.),
    };
    let side = match f.attr("layer") {
        "F.Cu" => 1,
        "B.Cu" => 2,
        _ => return Err(format!("invalid side {name}")),
    };
    let mut mask = side;
    let mut points = vec![];
    let mut round = false;
    let mut yards = 0;
    let mut lines = vec![];
    for g in f.args() {
        if g.attr("layer") == "Edge.Cuts" {
            return Err(format!("footprint edge on {name}"));
        }
        if !g.attr("layer").ends_with(".CrtYd") {
            continue;
        }
        mask |= if g.attr("layer") == "B.CrtYd" { 2 } else { 1 };
        round |= matches!(g.name(), "fp_arc" | "fp_circle");
        yards |= if g.attr("layer") == "B.CrtYd" { 2 } else { 1 };
        let (pts, closed) = shape(g)?;
        let from = points.len();
        points.extend(pts.into_iter().map(|p| p.rotate(angle)));
        let pts = &points[from..];
        lines.extend(pts.windows(2).map(|w| Line(w[0], w[1])));
        if closed {
            lines.push(Line(pts[pts.len() - 1], pts[0]))
        }
    }
    let fallback = points.is_empty();
    let mut pads = vec![];
    let drawn = points.len();
    let mut keepouts = keepouts(f, angle)?;
    for p in f.all("pad") {
        let at = p.get("at");
        let offset = point(at)?.rotate(angle);
        let deg = if at.arg(2).is_empty() {
            0.
        } else {
            num(at, 2)?
        } + turned;
        let half = point(p.get("size"))? * 0.5;
        let center = offset
            + if p.get("offset").name() == "offset" {
                point(p.get("offset"))?.rotate(deg)
            } else {
                P::default()
            };
        let corners = Rect(half * (-1.), half)
            .corners()
            .map(|p| center + p.rotate(deg));
        points.extend(corners);
        if p.arg(1).contains("thru_hole") && mask != 3 {
            keepouts.push(Obstacle {
                mask: 3 - side,
                r: Rect::bounds(corners.into_iter()).unwrap().grow(0.1),
            });
        }
        let net = p.get("net");
        pads.push(Pad {
            id: p.arg(0).to_owned(),
            net: if net.arg(1).is_empty() {
                net.arg(0)
            } else {
                net.arg(1)
            }
            .to_owned(),
            offset,
        });
    }
    let shaped = if round || yards == 3 {
        None
    } else {
        Rect::bounds(points[drawn..].iter().copied()).and_then(|pads| split(&lines, pads))
    };
    let whole = Rect::bounds(points.into_iter())
        .ok_or_else(|| format!("no pad or courtyard for {name}"))?
        .grow(if fallback {
            0.15
        } else if round {
            0.005
        } else {
            0.
        });
    let (rect, wings) = shaped.unwrap_or((whole, vec![]));
    keepouts.extend(wings.iter().map(|&r| Obstacle { mask, r }));
    let fixed = to.is_some()
        || f.attr("locked") == "yes" || f.args().iter().any(|v| v.text() == "locked");
    Ok(Part {
        uuid: f.attr("uuid").to_owned(),
        name,
        side,
        mask,
        rect,
        xy,
        angle,
        pads,
        fallback,
        fixed,
        keepouts,
        wings,
        power: false,
        zone: None,
        anchor: None,
        nets: vec![],
        rules: vec![],
    })
}

pub fn read(bytes: &[u8], spec: Spec) -> Result<Board, String> {
    read_at(bytes, spec, &Map::new())
}

/// Reads the board as if the parts in `anchors` already stood there, fixed.
pub fn read_at(bytes: &[u8], spec: Spec, anchors: &Anchors) -> Result<Board, String> {
    if let Some((name, _)) = anchors
        .iter()
        .find(|(_, v)| !(2..=3).contains(&v.len()) || v.iter().any(|n| !n.is_finite()))
    {
        return Err(format!("{name} goes at [x, y] or [x, y, degrees]"));
    }
    let mut edges = vec![];
    let mut margin = 0.;
    let mut parts = vec![];
    let mut obstacles = vec![];
    let mut copper = Map::new();
    for form in forms(bytes).ok_or("incomplete file")? {
        // Track artwork too. Net-assigned polygons can short new placements
        // even after the usual track and via rip-up.
        for kind in ["segment", "via", "arc"] {
            if form
                .strip_prefix(b"(")
                .and_then(|t| t.strip_prefix(kind.as_bytes()))
                .and_then(|t| t.first())
                .is_some_and(u8::is_ascii_whitespace)
            {
                *copper.entry(kind.to_owned()).or_default() += 1;
            }
        }
        if ![b"(footprint" as &[u8], b"(gr_", b"(zone"]
            .iter()
            .any(|prefix| form.starts_with(prefix))
        {
            continue;
        }
        let x = parse(form);
        if x.name().starts_with("gr_") && x.attr("layer").ends_with(".Cu") {
            *copper.entry(x.name().to_owned()).or_default() += 1;
        }
        match x.name() {
            "footprint" => parts.push(footprint(&x, anchors)?),
            "zone" => {
                if x.get("keepout").name() != "keepout" {
                    *copper.entry("zone".to_owned()).or_default() += 1;
                }
                obstacles.extend(keepouts(&x, 0.)?)
            }
            "gr_text" | "gr_text_box" => (),
            _ if x.attr("layer") == "Edge.Cuts" => {
                let (mut pts, closed) = shape(&x)?;
                if matches!(x.name(), "gr_arc" | "gr_circle") {
                    margin = 0.005
                }
                if closed {
                    pts.push(pts[0])
                }
                edges.extend(pts.windows(2).map(|w| Line(w[0], w[1])));
            }
            _ => (),
        }
    }
    if let Some(name) = anchors.keys().find(|n| parts.iter().all(|p| p.name != **n)) {
        return Err(format!("no footprint {name} on the board"));
    }
    parts.sort_by(|a, b| a.name.cmp(&b.name));
    let mut board = Board::compile(parts, Outline::new(edges, margin)?, obstacles, spec)?;
    board.ignored_copper = copper;
    Ok(board)
}
