use super::*;

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Ring { vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]] }
/// A two-layer board of 1 oz copper with the laminate's 1.5 mm between, `w` by `h` mm.
fn plate(w: f64, h: f64, top: Vec<Ring>, bottom: Vec<Ring>) -> Body { Body { edge: vec![rect(0.0, 0.0, w, h)], copper: vec![top, bottom], thick: vec![0.035; 2], gaps: vec![1.5], barrels: vec![] } }
fn solid(w: f64, h: f64) -> Body { plate(w, h, vec![rect(0.0, 0.0, w, h)], vec![rect(0.0, 0.0, w, h)]) }
fn near(a: f64, b: f64, by: f64, what: &str) { assert!((a - b).abs() <= b.abs() * by, "{what}: {a} is not {b}") }
/// W/K of a square of both layers and the laminate.
const SHEET: f64 = 2.0 * K_CU * 35e-6 + K_ALONG * 1.5e-3;
fn both(f: &Field, p: Pt) -> f64 { let c = f.cell(p).unwrap(); (f.rise[0][c] + f.rise[1][c]) / 2.0 }

#[test] fn thermal_even_heat_leaves_evenly() {
    // 1 W all over the front of 50 x 40 mm: the back is warmed through the laminate only
    let b = solid(50.0, 40.0);
    let spots: Vec<Spot> = spread(&b.edge[0], 0.5).into_iter().map(|at| Spot { layer: 0, at, watts: 1.0 / 8000.0 }).collect();
    let f = solve(&b, &spots, 10.0, 0.5).unwrap();
    let (face, through) = (10.0 * 2e-3, K_THROUGH * 2e-3 / 1.5e-3);
    let front = 1.0 / (face + face * through / (face + through));
    near(f.rise[0][300], front, 1e-4, "front"); near(f.rise[1][300], front * through / (face + through), 1e-4, "back");
    near(f.out, 1.0, 1e-5, "what leaves");
}
#[test] fn thermal_a_strip_heated_at_one_end_cools_as_a_fin() {
    let b = solid(100.0, 2.0);
    let spots: Vec<Spot> = (0..2).flat_map(|layer| (0..8).map(move |j| Spot { layer, at: [0.125, 0.125 + j as f64 * 0.25], watts: 0.3 / 16.0 })).collect();
    let f = solve(&b, &spots, 10.0, 0.25).unwrap();
    let m = (2.0 * 10.0 / SHEET).sqrt();
    for x in [0.02, 0.05, 0.09] {
        let hand = 0.3 / (SHEET * 2e-3 * m) * (m * (0.1 - x)).cosh() / (m * 0.1).sinh();
        near(both(&f, [x * 1e3 + 0.125, 1.0]), hand, 0.01, &format!("{x} m"));
    }
}
#[test] fn thermal_a_point_in_a_wide_board_follows_the_bessel_function() {
    let b = solid(120.0, 120.0);
    let spots: Vec<Spot> = (0..2).map(|layer| Spot { layer, at: [60.25, 60.25], watts: 1.0 }).collect();
    let f = solve(&b, &spots, 200.0, 0.5).unwrap();
    let reach = (SHEET / 400.0).sqrt() * 1e3; // mm
    for (n, k0) in [(1.0, 0.421024), (2.0, 0.113894)] { near(both(&f, [60.25 + n * reach, 60.25]), 2.0 * k0 / (std::f64::consts::TAU * SHEET), 0.03, &format!("{n} lengths away")) }
}
#[test] fn thermal_a_gap_in_the_copper_holds_the_heat_back() {
    // two halves of copper 1 mm apart on the front only; what leaves on the far side came through the gap's laminate
    let b = Body { edge: vec![rect(0.0, 0.0, 20.0, 10.0)], copper: vec![vec![rect(0.0, 0.0, 10.0, 10.0), rect(11.0, 0.0, 20.0, 10.0)]], thick: vec![0.035], gaps: vec![1.5], barrels: vec![] };
    let f = solve(&b, &[Spot { layer: 0, at: [2.1, 5.1], watts: 0.2 }], 10.0, 0.25).unwrap();
    let mean = |x0: f64, x1: f64| { let v: Vec<f64> = (0..f.rise[0].len()).filter(|i| (x0..x1).contains(&f.centre(*i)[0])).map(|i| f.rise[0][i]).collect(); v.iter().sum::<f64>() / v.len() as f64 };
    let crossing = 2.0 * 10.0 * 9.5e-3 * 10e-3 * mean(10.5, 20.0);
    near(mean(9.75, 10.0) - mean(11.0, 11.25), crossing * 1e-3 / (K_ALONG * 0.75e-3 * 10e-3), 0.05, "the step over the gap");
}
#[test] fn thermal_vias_carry_heat_to_the_back() {
    let far = |n: usize| {
        let mut b = solid(30.0, 30.0);
        b.barrels = (0..n).map(|i| Barrel { at: [14.0 + (i % 3) as f64, 14.0 + (i / 3) as f64], area: 0.02, l0: 0, l1: 1 }).collect();
        let f = solve(&b, &[Spot { layer: 0, at: [15.0, 15.0], watts: 1.0 }], 10.0, 0.5).unwrap();
        let c = f.cell([15.0, 15.0]).unwrap(); (f.rise[0][c], f.rise[1][c])
    };
    let (bare, sewn) = (far(0), far(9));
    assert!(sewn.0 < bare.0 && sewn.1 > bare.1, "{bare:?} {sewn:?}");
}
#[test] fn thermal_there_is_no_temperature_off_the_board_and_no_heat_is_lost_there() {
    let mut b = solid(20.0, 20.0);
    b.edge.push(rect(5.0, 5.0, 15.0, 15.0));
    let f = solve(&b, &[Spot { layer: 0, at: [10.0, 6.0], watts: 0.5 }], 10.0, 0.5).unwrap();
    assert!(f.cell([10.0, 10.0]).is_none() && f.cell([-1.0, 2.0]).is_none() && f.cell([2.0, 2.0]).is_some());
    near(f.out, 0.5, 1e-5, "what leaves");
    assert!(solve(&b, &[], 10.0, 0.5).unwrap().hottest().0 == 0.0, "no heat, no rise");
}
