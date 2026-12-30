use super::super::super::formal::extract;
use super::super::{mapped, ohms, Ask, Outcome};
use super::*;

/// Pads A.1 and B.1 of net P at (0, 0) and (`len`, 0) mm on F.Cu, 1 oz, with `extra` more of the board.
fn board(len: f64, extra: &str) -> extract::Pcb {
    let pad = |r: &str, x: f64| format!("(footprint \"x\" (layer \"F.Cu\") (at {x} 0) (property \"Reference\" \"{r}\") (pad \"1\" smd rect (at 0 0) (size 0.2 0.2) (layers \"F.Cu\") (net \"P\")))");
    extract::pcb(format!("(kicad_pcb (general (thickness 1.6)) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal)) (setup (stackup (layer \"F.Cu\" (type \"copper\") (thickness 0.035)) (layer \"dielectric 1\" (type \"core\") (thickness 1.51)) (layer \"B.Cu\" (type \"copper\") (thickness 0.035)))) {} {} {extra})", pad("A", 0.0), pad("B", len)).as_bytes()).unwrap()
}
fn track(x0: f64, y0: f64, x1: f64, y1: f64, w: f64) -> String { format!("(segment (start {x0} {y0}) (end {x1} {y1}) (width {w}) (layer \"F.Cu\") (net \"P\"))") }
fn pour(pts: &[(f64, f64)]) -> String { format!("(zone (net \"P\") (layer \"F.Cu\") (filled_polygon (layer \"F.Cu\") (pts {})))", pts.iter().map(|(x, y)| format!("(xy {x} {y})")).collect::<String>()) }
fn ask(amps: f64) -> Ask { Ask { net: "P".into(), source: "A.1".into(), loads: vec![("B.1".into(), amps)], copper_c: 20.0, plating_um: 20.0 } }
fn field(b: &extract::Pcb, amps: f64) -> (Vec<f64>, Field) {
    let (a, f) = mapped(b, &ask(amps)).unwrap();
    match a.outcome { Outcome::Solved(s) => (s.drops, f.unwrap()), Outcome::NotComputed(w) => panic!("{w}") }
}
/// The area (mm²) painted on layer `l` by step `k`, holes taken off.
fn painted(m: &Value, l: usize, k: usize) -> f64 {
    m["layers"][l]["steps"].as_array().unwrap().iter().filter(|s| s[0] == k).flat_map(|s| s[1].as_array().unwrap())
        .map(|r| { let n: Vec<f64> = r.as_array().unwrap().iter().map(|v| v.as_f64().unwrap() / 1000.0).collect(); area2(&n.chunks_exact(2).map(|p| [p[0], p[1]]).collect::<Vec<Pt>>()) / 2.0 }).sum()
}

#[test] fn map_the_legend_has_round_numbers_and_the_peak() {
    let ticks = |k, peak| scale(k, peak).1.into_iter().map(|t| t.0).collect::<Vec<_>>();
    assert_eq!(ticks(Kind::Voltage, 0.13), [0.0, 0.02, 0.04, 0.06, 0.08, 0.1, 0.12]);
    assert_eq!(ticks(Kind::Voltage, 0.115), [0.0, 0.02, 0.04, 0.06, 0.08, 0.1, 0.115]);
    assert_eq!(ticks(Kind::Voltage, 8.0), [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
    assert_eq!(ticks(Kind::Current, 51.0), [1.0, 2.0, 5.0, 10.0, 20.0, 50.0]);
    assert_eq!(ticks(Kind::Current, 99.0), [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 99.0]);
    for k in Kind::ALL {
        assert_eq!(scale(k, 0.0), (vec![0.0], vec![]));
        let (at, ticks) = scale(k, 57.0);
        assert!(at.len() == FINE && at[0] == 0.0 && at.windows(2).all(|w| w[0] < w[1]) && at[FINE - 1] < 57.0);
        // a number stands beside the colour its value has
        for (v, p) in ticks { assert!((step_of(&at, v) as f64 - p * FINE as f64).abs() <= 1.0, "{v} at {p}") }
    }
}
#[test] fn map_magma_goes_from_dark_to_pale() {
    assert_eq!(magma(3, 0.0, 1.0), ["#000004", "#b63679", "#fcfdbf"]);
    let light = |c: &String| { let n = u32::from_str_radix(&c[1..], 16).unwrap(); 0.2126 * (n >> 16) as f64 + 0.7152 * (n >> 8 & 255) as f64 + 0.0722 * (n & 255) as f64 };
    for t in ["dark", "light"] { let c: Vec<String> = serde_json::from_value(colours(FINE)[t].clone()).unwrap(); assert!(c.len() == FINE && c.windows(2).all(|w| light(&w[0]) < light(&w[1])), "{t}") }
}
#[test] fn map_a_track_is_cut_where_its_volts_pass_a_step() {
    let (drops, f) = field(&board(50.0, &track(0.0, 0.0, 50.0, 0.0, 0.5)), 1.0);
    let m = draw(&f, Kind::Voltage);
    // even steps along it, each run on by a tenth of the width under the next
    assert!((m["peak"].as_f64().unwrap() - drops[0]).abs() < 1e-6);
    let one = 50.0 / FINE as f64;
    for k in [1, 20, FINE - 2] { let a = painted(&m, 0, k); assert!((a - (one + 0.05) * 0.5).abs() < 0.002, "step {k}: {a}") }
    let (src, load) = (&m["marks"][0], &m["marks"][1]);
    assert_eq!((src["pad"].as_str(), src["source"].as_bool(), load["pad"].as_str(), load["at"].clone()), (Some("A.1"), Some(true), Some("B.1"), json!([50000, 0])));
    for t in ["dark", "light"] { assert_eq!(m["colors"][t].as_array().unwrap().len(), FINE) }
}
#[test] fn map_current_is_amps_over_the_coppers_section() {
    // 1 A in 0.5 mm, then in 0.25 mm of 35 um
    let (_, f) = field(&board(20.0, &[track(0.0, 0.0, 10.0, 0.0, 0.5), track(10.0, 0.0, 20.0, 0.0, 0.25)].concat()), 1.0);
    let m = draw(&f, Kind::Current);
    let want = 1.0 / (0.25 * 0.035);
    assert!((m["peak"].as_f64().unwrap() / want - 1.0).abs() < 1e-4, "{}", m["peak"]);
    assert_eq!(m["ticks"].as_array().unwrap().last().unwrap()[0], 100.0);
    let at = scale(Kind::Current, want).0;
    assert_eq!(m["layers"][0]["steps"].as_array().unwrap().iter().map(|s| s[0].as_u64().unwrap()).collect::<Vec<_>>(), [step_of(&at, want / 2.0) as u64, FINE as u64 - 1], "57 and 114 A/mm²");
    assert_eq!(m["marks"][2], json!({"at": [15000, 0], "peak": m["peak"], "layer": 12}));
}
#[test] fn map_a_plane_is_painted_whole_and_each_step_runs_on_under_the_next() {
    // a 20 x 4 mm bar of plane with a 2 mm hole in it, fed across its ends
    let hole: Vec<(f64, f64)> = (0..=24).map(|i| { let t = std::f64::consts::TAU * i as f64 / 24.0; (10.0 + t.sin(), t.cos()) }).collect();
    let mut ring = vec![(0.0, -2.0), (20.0, -2.0), (20.0, 2.0), (10.0, 2.0)];
    ring.extend(&hole); ring.extend([(10.0, 2.0), (0.0, 2.0)]);
    let b = board(20.0, &[track(0.0, -2.0, 0.0, 2.0, 0.2), track(20.0, -2.0, 20.0, 2.0, 0.2), pour(&ring)].concat());
    let (drops, f) = field(&b, 2.0);
    let holed = 24.0 / 2.0 * (std::f64::consts::TAU / 24.0).sin();
    let v = draw(&f, Kind::Voltage);
    let steps = v["steps"].as_array().unwrap().len();
    let areas: Vec<f64> = (0..steps).map(|k| painted(&v, 0, k)).collect();
    assert!(areas[0] > 78.0 - holed && areas[0] < 84.0 - holed, "{areas:?}");
    // a step away from the ends and the hole takes in UNDER of the 64 equal parts of the way
    let even = 78.0 / FINE as f64 * UNDER as f64;
    assert!([8, 12, 50, 54].iter().all(|k| areas[*k] > even * 0.5 && areas[*k] < even * 1.5), "each step runs on under the next few, {even} mm²: {areas:?}");
    assert!((1..FINE - UNDER).all(|k| areas[k] > 0.0 && areas[k] < areas[0] / 4.0), "{areas:?}");
    // the current: 2 A over 4 mm of 35 um away from the hole and the ends, more than twice that beside the hole
    let (p, far) = (&f.sheets[0], 2.0 / (4.0 * 0.035));
    let most = |x0: f64, x1: f64| p.sheet.tris.iter().zip(densities(p)).filter(|(t, _)| t.iter().all(|i| { let x = p.sheet.pts[*i as usize][0]; x0 < x && x < x1 })).map(|(_, d)| d.1).fold(0.0, f64::max);
    assert!((most(3.5, 6.0) / far - 1.0).abs() < 0.15, "{} against {far}", most(3.5, 6.0));
    assert!(most(9.0, 11.0) > 2.0 * far && most(9.0, 11.0) < 5.0 * far, "{} against {far}", most(9.0, 11.0));
    let c = draw(&f, Kind::Current);
    let first = painted(&c, 0, c["steps"].as_array().unwrap().iter().position(|s| s.as_f64() >= Some(20.0)).unwrap());
    assert!(first > 1.0 && first < 40.0, "a part of it is over 20 A/mm²: {first}");
    assert!(drops[0] > 2.0 * ohms(20e6, 4e6 * 35e3, 20.0));
}
#[test] fn map_a_band_of_a_plane_is_what_lies_between_its_ends() {
    let b = board(20.0, &[track(0.0, -2.0, 0.0, 2.0, 0.2), track(20.0, -2.0, 20.0, 2.0, 0.2), pour(&[(0.0, -2.0), (20.0, -2.0), (20.0, 2.0), (0.0, 2.0)])].concat());
    let (_, f) = field(&b, 2.0);
    let p = &f.sheets[0];
    let (edges, on) = (sides(&p.sheet.tris), (0..p.sheet.tris.len() as u32).collect::<Vec<_>>());
    let area = |from: f64, to: f64| between(p, &edges, &p.volts, &on, (from, to)).iter().map(|r| area2(r)).sum::<f64>().abs() / 2.0;
    let (all, top) = (area(f64::NEG_INFINITY, f64::INFINITY), p.volts.iter().fold(0.0, |a: f64, b| a.max(*b)));
    // however it is cut, inside one triangle or over many, the parts are the whole
    for n in [2, 7, 64, 5000] {
        let sum: f64 = (0..=n).map(|k| area(if k == 0 { f64::NEG_INFINITY } else { top * k as f64 / n as f64 }, if k == n { f64::INFINITY } else { top * (k + 1) as f64 / n as f64 })).sum();
        assert!((sum / all - 1.0).abs() < 1e-6, "{n}: {sum} of {all}");
    }
}
#[test] fn map_copper_the_source_does_not_reach_is_left_out() {
    let far = [track(0.0, 0.0, 10.0, 0.0, 0.5), track(0.0, 5.0, 10.0, 5.0, 0.5)].concat();
    let (_, f) = field(&board(10.0, &far), 1.0);
    for k in Kind::ALL { for r in draw(&f, k)["layers"][0]["steps"].as_array().unwrap().iter().flat_map(|s| s[1].as_array().unwrap()) { assert!(r.as_array().unwrap().iter().skip(1).step_by(2).all(|y| y.as_i64().unwrap() < 1000)) } }
}
#[test] fn map_of_a_real_ground_plane_is_small_enough_to_send() {
    let b = extract::pcb(&std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../test/files/fixtures/plot/ecc83-pp.kicad_pcb")).unwrap()).unwrap();
    let q = Ask { net: "GND".into(), source: "P1.1".into(), loads: vec![("P3.2".into(), 0.3)], copper_c: 20.0, plating_um: 20.0 };
    let f = mapped(&b, &q).unwrap().1.unwrap();
    for k in Kind::ALL { let m = draw(&f, k); let n = m.to_string().len(); assert!(n > 2_000 && n < 1_500_000, "{n}"); assert!(m["layers"].as_array().unwrap().iter().all(|l| (5..=12).contains(&l["layer"].as_u64().unwrap()))) }
}
