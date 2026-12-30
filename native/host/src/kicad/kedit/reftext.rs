//! Reference texts after an automatic placement. A library puts "C5" above its
//! capacitor, which on a packed board is on the next part's pads: dozens of
//! silkscreen warnings an agent then clears edit by edit. Each reference goes to
//! a free place beside its own part. One with no free place stays as it is.
use super::*;

/// x0, y0, x1, y1 in mm.
type Box4 = [f64; 4];

const GAP: f64 = 0.15;
/// Smallest text a common board house prints.
const SMALL: f64 = 0.8;

fn cover(points: impl IntoIterator<Item = (f64, f64)>) -> Option<Box4> {
    points.into_iter().fold(None, |b: Option<Box4>, (x, y)| {
        let b = b.unwrap_or([x, y, x, y]);
        Some([b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)])
    })
}
fn hits(a: &Box4, b: &Box4) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}
fn grown(b: Box4, d: f64) -> Box4 {
    [b[0] - d, b[1] - d, b[2] + d, b[3] + d]
}

/// Every point KiCad gives in a shape, an arc's or a circle's box included roughly.
fn points(v: &Value, out: &mut Vec<(f64, f64)>) {
    match v {
        Value::Object(o) if o.contains_key("x_nm") || o.contains_key("y_nm") => {
            out.push((mm(&v["x_nm"]), mm(&v["y_nm"])))
        }
        Value::Object(o) => o
            .iter()
            .filter(|(k, _)| k.as_str() != "attributes" && k.as_str() != "corner_radius")
            .for_each(|(_, v)| points(v, out)),
        Value::Array(a) => a.iter().for_each(|v| points(v, out)),
        _ => {}
    }
}

/// What stands on one side of the board around one footprint, where it is going.
pub(super) struct Part {
    raw: Value,
    back: bool,
    /// Its reference reads upwards once moved: KiCad turns the text with the part
    /// and takes no other angle in the same update.
    upright: bool,
    /// Pads and printed lines, which a text must not cross.
    solid: Vec<Box4>,
    /// Pads, print and body together.
    body: Box4,
}

/// `raw` as KiCad has it now, to be moved to `to` and turned to `rot` degrees.
pub(super) fn part(raw: &Value, to: (f64, f64), rot: f64) -> Option<Part> {
    let from = (mm(&raw["position"]["x_nm"]), mm(&raw["position"]["y_nm"]));
    let turn = rot - raw["orientation"]["value_degrees"].as_f64().unwrap_or(0.);
    let (s, c) = turn.to_radians().sin_cos();
    let moved = |(x, y): (f64, f64)| {
        let (x, y) = (x - from.0, y - from.1);
        (to.0 + x * c + y * s, to.1 - x * s + y * c)
    };
    let back = raw["layer"] == "BL_B_Cu";
    let side = if back { "BL_B_" } else { "BL_F_" };
    let (mut solid, mut body) = (vec![], vec![]);
    for item in raw["definition"]["items"].as_array()? {
        let ty = item["@type"].as_str().unwrap_or("");
        if ty.ends_with(".Pad") {
            let st = &item["pad_stack"];
            let through = item["type"] == "PT_PTH" || item["type"] == "PT_NPTH";
            if !through
                && !st["layers"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|l| l.as_str().is_some_and(|l| l.starts_with(side)))
            {
                continue;
            }
            let size = &st["copper_layers"][0]["size"];
            let hole = mm(&st["drill"]["diameter"]["x_nm"]);
            let half = (
                mm(&size["x_nm"]).max(hole) / 2.,
                mm(&size["y_nm"]).max(hole) / 2.,
            );
            let (ps, pc) = st["angle"]["value_degrees"]
                .as_f64()
                .unwrap_or(0.)
                .to_radians()
                .sin_cos();
            let at = (mm(&item["position"]["x_nm"]), mm(&item["position"]["y_nm"]));
            let corners = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(a, b)| {
                let (x, y) = (half.0 * a, half.1 * b);
                moved((at.0 + x * pc + y * ps, at.1 - x * ps + y * pc))
            });
            body.extend(corners);
            solid.extend(cover(corners));
        } else if ty.ends_with(".BoardGraphicShape") {
            let layer = item["layer"].as_str().unwrap_or("");
            let silk = layer.strip_prefix(side) == Some("SilkS");
            if !silk && layer.strip_prefix(side) != Some("Fab") {
                continue;
            }
            let mut p = vec![];
            points(&item["shape"], &mut p);
            let Some(mut b) = cover(p.into_iter().map(moved)) else {
                continue;
            };
            let circle = &item["shape"]["circle"];
            if circle.is_object() {
                // centre and a point on it
                let r = (b[2] - b[0]).hypot(b[3] - b[1]);
                b = grown(b, r)
            }
            body.extend([(b[0], b[1]), (b[2], b[3])]);
            if silk {
                let w = mm(&item["shape"]["attributes"]["stroke"]["width"]["value_nm"]);
                solid.push(grown(b, w / 2.))
            }
        }
    }
    let angle = &raw["reference_field"]["text"]["text"]["attributes"]["angle"]["value_degrees"];
    let angle = (angle.as_f64().unwrap_or(0.) + turn).rem_euclid(180.);
    Some(Part {
        raw: raw.clone(),
        back,
        upright: (45. ..135.).contains(&angle),
        body: cover(body)?,
        solid,
    })
}

/// Puts the reference of each part in `updates` (its new raw item by id) beside
/// the part, clear of pads, print, bodies and other references, inside `edge`.
/// Returns how many had no such place.
pub(super) fn tidy(parts: &[Part], updates: &mut [Value], edge: Box4) -> usize {
    let shown = |raw: &Value| {
        let f = &raw["reference_field"];
        let silk = f["text"]["layer"].as_str().is_some_and(|l| l.ends_with("SilkS"));
        silk && f["visible"] != false && f["text"]["text"]["attributes"]["visible"] != false
    };
    let id = |raw: &Value| raw["id"]["value"].as_str().unwrap_or("").to_string();
    let index: std::collections::HashMap<String, usize> =
        updates.iter().enumerate().map(|(i, u)| (id(u), i)).collect();
    let mut todo: Vec<(&Part, usize)> = parts
        .iter()
        .filter(|p| shown(&p.raw))
        .filter_map(|p| Some((p, *index.get(&id(&p.raw))?)))
        .collect();
    // Small parts have the fewest places near them, so they choose first.
    let area = |b: &Box4| (b[2] - b[0]) * (b[3] - b[1]);
    todo.sort_by(|a, b| {
        area(&a.0.body)
            .total_cmp(&area(&b.0.body))
            .then_with(|| text3(&a.0.raw["reference_field"]).cmp(text3(&b.0.raw["reference_field"])))
    });
    // A reference that stays where it is, on a part that does not move, is in the way.
    let mut texts: Vec<(bool, Box4)> = parts
        .iter()
        .filter(|p| shown(&p.raw) && !index.contains_key(&id(&p.raw)))
        .map(|p| {
            let t = &p.raw["reference_field"]["text"]["text"];
            let s = mm(&t["attributes"]["size"]["y_nm"]);
            let w = t["text"].as_str().unwrap_or("").chars().count() as f64 * s;
            let (x, y) = (mm(&t["position"]["x_nm"]), mm(&t["position"]["y_nm"]));
            let (w, h) = if p.upright { (s, w) } else { (w, s) };
            (p.back, [x - w / 2., y - h / 2., x + w / 2., y + h / 2.])
        })
        .collect();
    let mut left = 0;
    for (p, at) in todo {
        let t = &p.raw["reference_field"]["text"]["text"];
        let size = mm(&t["attributes"]["size"]["y_nm"]);
        let count = t["text"].as_str().unwrap_or("").chars().count() as f64;
        let reach = grown(p.body, 6.);
        let near: Vec<Box4> = parts
            .iter()
            .filter(|o| o.back == p.back && hits(&o.body, &reach))
            .flat_map(|o| o.solid.iter().copied().chain([o.body]))
            .map(|b| grown(b, GAP))
            .chain(texts.iter().filter(|t| t.0 == p.back).map(|t| grown(t.1, GAP)))
            .collect();
        let found = [size, SMALL]
            .into_iter()
            .filter(|&s| s > 0. && s <= size)
            .find_map(|s| {
                let (w, h) = (count * s + 0.1, s * 1.25);
                let room = if p.upright { (h, w) } else { (w, h) };
                place(&p.body, room, &near, &edge).map(|b| (s, b))
            });
        let Some((s, b)) = found else {
            left += 1;
            continue;
        };
        texts.push((p.back, b));
        let t = &mut updates[at]["reference_field"]["text"]["text"];
        t["position"] = to_xy((b[0] + b[2]) / 2., (b[1] + b[3]) / 2.);
        t["attributes"]["horizontal_alignment"] = json!("HA_CENTER");
        t["attributes"]["vertical_alignment"] = json!("VA_CENTER");
        if s < size {
            t["attributes"]["size"] = json!({"x_nm": nm(s), "y_nm": nm(s)});
            t["attributes"]["stroke_width"] = json!({"value_nm": nm(0.12)});
        }
    }
    left
}

/// The free box of this size nearest the part's edge, beside its middle first.
fn place(body: &Box4, (w, h): (f64, f64), near: &[Box4], edge: &Box4) -> Option<Box4> {
    let mid = ((body[0] + body[2]) / 2., (body[1] + body[3]) / 2.);
    let mut sites = vec![];
    for out in [0.2, 0.5, 0.9] {
        for k in -6..=6 {
            let slide = k as f64 / 6.;
            let along_x = mid.0 + slide * (body[2] - body[0] + w) / 2.;
            let along_y = mid.1 + slide * (body[3] - body[1] + h) / 2.;
            let cost = out * 2. + slide.abs();
            for (x, y, side) in [
                (along_x, body[1] - out - h / 2., 0.),
                (along_x, body[3] + out + h / 2., 0.05),
                (body[2] + out + w / 2., along_y, 0.1),
                (body[0] - out - w / 2., along_y, 0.1),
            ] {
                sites.push((cost + side, [x - w / 2., y - h / 2., x + w / 2., y + h / 2.]))
            }
        }
    }
    sites.sort_by(|a, b| a.0.total_cmp(&b.0));
    sites.into_iter().map(|s| s.1).find(|b| {
        b[0] > edge[0] && b[1] > edge[1] && b[2] < edge[2] && b[3] < edge[3]
            && !near.iter().any(|o| hits(o, b))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cap(name: &str, x: f64) -> Value {
        let pad = |dx: f64| {
            json!({"@type": format!("{BT}Pad"), "position": to_xy(x + dx, 10.),
                "pad_stack": {"layers": ["BL_F_Cu"], "copper_layers": [{"size": to_xy(0.6, 0.6)}]}})
        };
        json!({"id": {"value": name}, "layer": "BL_F_Cu", "position": to_xy(x, 10.),
            "reference_field": {"visible": true, "text": {"layer": "BL_F_SilkS", "text": {"text": name,
                "position": to_xy(x, 8.6), "attributes": {"size": to_xy(1., 1.)}}}},
            "definition": {"items": [pad(-0.5), pad(0.5)]}})
    }

    #[test]
    fn references_go_beside_their_own_part_and_clear_of_the_rest() {
        // Four capacitors in a row, turned upright: 0.6 mm wide, 1.6 mm tall, 1.2 mm apart.
        let raws: Vec<Value> = (0..4).map(|i| cap(&format!("C{i}"), 40.)).collect();
        let to = |i: usize| (10. + 1.2 * i as f64, 10.);
        let parts: Vec<Part> = (0..4).map(|i| part(&raws[i], to(i), 90.).unwrap()).collect();
        for (i, p) in parts.iter().enumerate() {
            let want = [to(i).0 - 0.3, 9.2, to(i).0 + 0.3, 10.8];
            assert!(p.body.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-6), "{:?}", p.body);
        }
        let mut updates = raws.clone();
        assert_eq!(tidy(&parts, &mut updates, [0., 0., 30., 20.]), 0);
        let boxes: Vec<Box4> = updates
            .iter()
            .map(|u| {
                let t = &u["reference_field"]["text"]["text"];
                let s = mm(&t["attributes"]["size"]["y_nm"]);
                assert!((SMALL..=1.).contains(&s));
                let (x, y) = (mm(&t["position"]["x_nm"]), mm(&t["position"]["y_nm"]));
                // upright: KiCad turns it with the part
                [x - s / 2., y - s, x + s / 2., y + s]
            })
            .collect();
        for (i, b) in boxes.iter().enumerate() {
            assert!(parts.iter().all(|p| !hits(b, &p.body)), "{b:?}");
            assert!(boxes.iter().enumerate().all(|(j, o)| i == j || !hits(b, o)), "{boxes:?}");
        }
        // No room at all: the text stays where the library put it.
        let mut updates = raws.clone();
        assert_eq!(tidy(&parts, &mut updates, [9., 9., 15., 11.]), 4);
        assert_eq!(updates, raws);
    }
}
