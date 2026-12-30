use super::*;

/// Two pads A.1 and B.1 on net P, `len` mm apart on F.Cu, on a two-layer 1.6 mm board with the given copper; `extra` is more of the board.
fn board(len: f64, cu_mm: &str, extra: &str) -> Pcb {
    let pad = |r: &str, x: f64, net: &str| format!("(footprint \"x\" (layer \"F.Cu\") (at {x} 0) (property \"Reference\" \"{r}\") (pad \"1\" smd rect (at 0 0) (size 0.2 0.2) (layers \"F.Cu\") (net \"{net}\")))");
    let t = format!("(kicad_pcb (general (thickness 1.6)) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal)) (setup (stackup (layer \"F.Cu\" (type \"copper\") {cu_mm}) (layer \"dielectric 1\" (type \"core\") (thickness 1.51)) (layer \"B.Cu\" (type \"copper\") {cu_mm}))) {} {} {} {extra})",
        pad("A", 0.0, "P"), pad("B", len, "P"), pad("Q", 0.0 - 5.0, "OTHER"));
    extract::pcb(t.as_bytes()).unwrap()
}
const OZ: &str = "(thickness 0.035)";
fn track(x0: f64, y0: f64, x1: f64, y1: f64, w: f64, layer: &str) -> String { format!("(segment (start {x0} {y0}) (end {x1} {y1}) (width {w}) (layer \"{layer}\") (net \"P\"))") }
fn via(x: f64, y: f64) -> String { format!("(via (at {x} {y}) (size 0.6) (drill 0.3) (layers \"F.Cu\" \"B.Cu\") (net \"P\"))") }
fn fill(layer: &str, extra: &str, pts: &[(f64, f64)]) -> String {
    format!("(zone (net \"P\") (layer \"{layer}\") {extra} (filled_polygon (layer \"{layer}\") (pts {})))", pts.iter().map(|(x, y)| format!("(xy {x} {y})")).collect::<String>())
}
fn q(loads: &[(&str, f64)]) -> Ask { Ask { net: "P".into(), source: "A.1".into(), loads: loads.iter().map(|l| (l.0.into(), l.1)).collect(), copper_c: 20.0, plating_um: 20.0 } }
fn solved(b: &Pcb, a: &Ask) -> Solved { match drop(b, a).unwrap().outcome { Outcome::Solved(s) => s, Outcome::NotComputed(w) => panic!("not computed: {w}") } }
fn skipped(b: &Pcb, a: &Ask) -> String { match drop(b, a).unwrap().outcome { Outcome::NotComputed(w) => w, Outcome::Solved(s) => panic!("computed: {s:?}") } }
fn close(a: f64, b: f64) { assert!((a - b).abs() <= b.abs() * 1e-6, "{a} is not {b}") }
/// Ohms of a 1 oz track, mm, by hand.
fn r(len: f64, w: f64) -> f64 { 1.724e-8 * len * 1e-3 / (w * 1e-3 * 35e-6) }

/// Worked out apart from this code: width mm, amps, ohms, mV, W of 50 mm of 35 um copper.
const CASES: [(f64, f64, f64, f64, f64); 12] = [
    (0.25, 1.0, 0.098514286, 98.51429, 0.098514), (0.25, 3.0, 0.098514286, 295.54286, 0.886629), (0.25, 5.0, 0.098514286, 492.57143, 2.462857),
    (0.5, 1.0, 0.049257143, 49.25714, 0.049257), (0.5, 3.0, 0.049257143, 147.77143, 0.443314), (0.5, 5.0, 0.049257143, 246.28571, 1.231429),
    (1.0, 1.0, 0.024628571, 24.62857, 0.024629), (1.0, 3.0, 0.024628571, 73.88571, 0.221657), (1.0, 5.0, 0.024628571, 123.14286, 0.615714),
    (2.0, 1.0, 0.012314286, 12.31429, 0.012314), (2.0, 3.0, 0.012314286, 36.94286, 0.110829), (2.0, 5.0, 0.012314286, 61.57143, 0.307857)];

#[test] fn a_straight_track_has_the_resistance_drop_and_loss_worked_out_by_hand() {
    for (w, amps, ohm, mv, watts) in CASES {
        let s = solved(&board(50.0, OZ, &track(0.0, 0.0, 50.0, 0.0, w, "F.Cu")), &q(&[("B.1", amps)]));
        let near = |a: f64, b: f64| assert!((a - b).abs() < b * 1e-3, "{w} mm, {amps} A: {a} is not {b}");
        near(s.drops[0] / amps, ohm); near(s.drops[0] * 1000.0, mv); near(s.watts, watts);
    }
}
#[test] fn an_overloaded_track_is_named() {
    let (b, a) = (board(50.0, OZ, &track(0.0, 0.0, 50.0, 0.0, 0.5, "F.Cu")), q(&[("B.1", 5.0)]));
    let v = answer(&a, &drop(&b, &a).unwrap());
    assert_eq!((v["status"].as_str(), v["over_limit"].as_i64(), v["most_loaded"]["limit_amps"].as_f64()), (Some("computed"), Some(1), Some(1.40354)), "{v}");
    assert!(v["most_loaded"]["what"].as_str().unwrap().contains("track [P] on F.Cu"), "{v}");
    let a = q(&[("B.1", 1.0)]); assert_eq!(answer(&a, &drop(&b, &a).unwrap())["over_limit"], 0);
}
/// Amps for 10 °C in 1 oz copper, mm wide, worked out apart from this code: outer (IPC-2221 for the first two, IPC-2152 after), inner.
#[test] fn a_limit_is_never_over_ipc_2221_or_ipc_2152() {
    for (w, outer, inner) in [(0.1, 0.450, 0.225), (0.254, 0.885, 0.443), (0.8, 1.839, 1.017), (2.54, 3.574, 2.350), (10.16, 7.930, 6.422)] {
        let near = |a: f64, b: f64| assert!((a - b).abs() < 0.002, "{w} mm: {a} is not {b}");
        near(limit(w * 1e6, OZ_NM, false), outer); near(limit(w * 1e6, OZ_NM, true), inner);
    }
}
#[test] fn parallel_ways_share_the_current_by_their_resistance() {
    // 10 mm straight, and 20 mm round it at the same width
    let ring = [track(0.0, 0.0, 10.0, 0.0, 0.5, "F.Cu"), track(0.0, 0.0, 0.0, 5.0, 0.5, "F.Cu"), track(0.0, 5.0, 10.0, 5.0, 0.5, "F.Cu"), track(10.0, 5.0, 10.0, 0.0, 0.5, "F.Cu")].concat();
    let s = solved(&board(10.0, OZ, &ring), &q(&[("B.1", 3.0)]));
    let (r1, r2) = (r(10.0, 0.5), r(20.0, 0.5));
    close(s.drops[0], 3.0 * r1 * r2 / (r1 + r2));
    close(s.items[0].amps, 2.0); close(s.items[1].amps, 1.0);
}
#[test] fn a_cut_net_is_an_error_not_a_number() {
    let e = drop(&board(10.0, OZ, &[track(0.0, 0.0, 4.0, 0.0, 0.5, "F.Cu"), track(6.0, 0.0, 10.0, 0.0, 0.5, "F.Cu")].concat()), &q(&[("B.1", 1.0)])).unwrap_err();
    assert_eq!(e, "A.1 and B.1 are not joined by copper on P");
    // nor do two layers meet without a via
    assert!(drop(&board(10.0, OZ, &[track(0.0, 0.0, 5.0, 0.0, 0.5, "F.Cu"), track(5.0, 0.0, 10.0, 0.0, 0.5, "B.Cu")].concat()), &q(&[("B.1", 1.0)])).is_err());
}
#[test] fn currents_balance_at_every_node_and_the_loss_is_what_the_loads_lose() {
    let extra = [track(0.0, 0.0, 10.0, 0.0, 0.3, "F.Cu"), track(4.0, 0.0, 4.0, 6.0, 0.2, "F.Cu"), track(4.0, 6.0, 10.0, 6.0, 0.2, "F.Cu"), track(10.0, 6.0, 10.0, 0.0, 0.4, "F.Cu"),
        "(footprint \"x\" (layer \"F.Cu\") (at 4 6) (property \"Reference\" \"C\") (pad \"1\" smd rect (at 0 0) (size 0.2 0.2) (layers \"F.Cu\") (net \"P\")))".into()].concat();
    let s = solved(&board(10.0, OZ, &extra), &q(&[("B.1", 1.5), ("C.1", 0.7)]));
    assert!(s.imbalance < 1e-9, "{}", s.imbalance);
    close(s.watts, 1.5 * s.drops[0] + 0.7 * s.drops[1]);
    // by hand: 4 mm of 0.3 shared, then a loop of B's 6 mm of 0.3 against C's 6 mm of 0.2, C to B 6 mm of 0.2 and 6 mm of 0.4
    let (rs, rb, rc, rcb) = (r(4.0, 0.3), r(6.0, 0.3), r(6.0, 0.2), r(6.0, 0.2) + r(6.0, 0.4));
    let sum = rb + rc + rcb;
    let (db, dc) = ((1.5 * rb * (rc + rcb) + 0.7 * rb * rc) / sum, (0.7 * rc * (rb + rcb) + 1.5 * rb * rc) / sum);
    close(s.drops[0], 2.2 * rs + db); close(s.drops[1], 2.2 * rs + dc);
}
#[test] fn a_via_adds_its_barrel_and_layers_use_their_own_copper() {
    let extra = [track(0.0, 0.0, 5.0, 0.0, 0.5, "F.Cu"), via(5.0, 0.0), track(5.0, 0.0, 9.0, 0.0, 0.5, "B.Cu"), via(9.0, 0.0), track(9.0, 0.0, 10.0, 0.0, 0.5, "F.Cu")].concat();
    let barrel = 1.724e-8 * 1.545e-3 / (std::f64::consts::PI * 0.32e-3 * 0.02e-3);
    close(solved(&board(10.0, OZ, &extra), &q(&[("B.1", 1.0)])).drops[0], r(10.0, 0.5) + 2.0 * barrel);
    // 2 oz halves the tracks (and a barrel is measured between the middles of thicker layers)
    let two = solved(&board(10.0, "(thickness 0.07)", &extra), &q(&[("B.1", 1.0)])).drops[0];
    close(two, r(10.0, 0.5) / 2.0 + 2.0 * barrel * 1.58 / 1.545);
}
#[test] fn a_board_without_copper_thickness_says_so() {
    let b = board(50.0, "", &track(0.0, 0.0, 50.0, 0.0, 1.0, "F.Cu"));
    let a = drop(&b, &q(&[("B.1", 1.0)])).unwrap();
    assert!(a.warnings[0].contains("F.Cu, B.Cu: 35 um"), "{:?}", a.warnings);
    close(solved(&b, &q(&[("B.1", 1.0)])).drops[0], r(50.0, 1.0));
}
#[test] fn inner_copper_that_carries_current_may_be_thinner() {
    let four = |extra: &str| {
        let t = format!("(kicad_pcb (general (thickness 1.6)) (layers (0 \"F.Cu\" signal) (4 \"In1.Cu\" signal) (6 \"In2.Cu\" signal) (2 \"B.Cu\" signal)) (setup (stackup (layer \"F.Cu\" (type \"copper\") {OZ}) (layer \"In1.Cu\" (type \"copper\") {OZ}) (layer \"In2.Cu\" (type \"copper\") {OZ}) (layer \"B.Cu\" (type \"copper\") {OZ}))) {} {} {extra})", pad("A", 0.0, 0.0, 0.2, 0.2), pad("B", 10.0, 0.0, 0.2, 0.2));
        drop(&extract::pcb(t.as_bytes()).unwrap(), &q(&[("B.1", 1.0)])).unwrap().warnings
    };
    let ends = |mid: &str| [track(0.0, 0.0, 2.0, 0.0, 0.5, "F.Cu"), via(2.0, 0.0), mid.to_string(), via(8.0, 0.0), track(8.0, 0.0, 10.0, 0.0, 0.5, "F.Cu")].concat();
    for mid in [track(2.0, 0.0, 8.0, 0.0, 0.5, "In1.Cu"), plate("In1.Cu", 1.0, -2.0, 9.0, 2.0)] {
        let w = four(&ends(&mid)); assert!(w.len() == 1 && w[0].contains("In1.Cu") && w[0].contains("24.9 um") && w[0].contains("41 %"), "{w:?}");
    }
    assert!(four(&track(0.0, 0.0, 10.0, 0.0, 0.5, "F.Cu")).is_empty());
    assert!(four(&ends(&track(2.0, 0.0, 8.0, 0.0, 0.5, "B.Cu"))).is_empty());
}
#[test] fn hot_copper_loses_more() {
    let b = board(50.0, OZ, &track(0.0, 0.0, 50.0, 0.0, 1.0, "F.Cu"));
    close(solved(&b, &Ask { copper_c: 70.0, ..q(&[("B.1", 1.0)]) }).drops[0], r(50.0, 1.0) * (1.0 + 0.00393 * 50.0));
}
#[test] fn an_answer_for_cool_copper_also_has_the_drop_when_it_is_hot() {
    let b = board(50.0, OZ, &track(0.0, 0.0, 50.0, 0.0, 1.0, "F.Cu"));
    let at = |c: f64| { let a = Ask { copper_c: c, ..q(&[("B.1", 1.0)]) }; answer(&a, &drop(&b, &a).unwrap()) };
    let (cool, hot) = (at(20.0), at(60.0));
    assert_eq!((&cool["hot"]["drop_mv"], &cool["hot"]["loss_w"]), (&hot["loads"][0]["drop_mv"], &hot["loss_w"])); assert!(hot["hot"].is_null());
}
#[test] fn an_arc_is_as_long_as_it_is_drawn() {
    let s = std::f64::consts::FRAC_1_SQRT_2 * 5.0;
    let b = board(10.0, OZ, "(arc (start 0 0) (mid 5 5) (end 10 0) (width 0.5) (layer \"F.Cu\") (net \"P\"))");
    close(solved(&b, &q(&[("B.1", 1.0)])).drops[0], r(std::f64::consts::PI * 5.0, 0.5));
    // a quarter turn, then straight on
    let b = board(10.0, OZ, &[format!("(arc (start 0 0) (mid {:.6} {:.6}) (end 5 5) (width 0.5) (layer \"F.Cu\") (net \"P\"))", 5.0 - s, s), track(5.0, 5.0, 10.0, 5.0, 0.5, "F.Cu"), track(10.0, 5.0, 10.0, 0.0, 0.5, "F.Cu")].concat());
    close(solved(&b, &q(&[("B.1", 1.0)])).drops[0], r(std::f64::consts::PI * 2.5 + 10.0, 0.5));
}
#[test] fn a_track_ending_inside_another_joins_it_there() {
    // the branch stops 0.1 mm short of the centre line of a 0.5 mm track, in its copper
    let b = board(10.0, OZ, &[track(0.0, 0.0, 6.0, 0.0, 0.5, "F.Cu"), track(4.0, 0.1, 4.0, 5.0, 0.5, "F.Cu"), track(4.0, 5.0, 10.0, 5.0, 0.5, "F.Cu"), track(10.0, 5.0, 10.0, 0.0, 0.5, "F.Cu")].concat());
    close(solved(&b, &q(&[("B.1", 1.0)])).drops[0], r(4.0 + 4.9 + 6.0 + 5.0, 0.5));
}
#[test] fn copper_that_only_overlaps_by_its_width_is_joined() {
    let a = q(&[("B.1", 1.0)]);
    // the round end of the track reaches the pad (edge at 9.9), its centre line stops at 9.8
    close(solved(&board(10.0, OZ, &track(0.0, 0.0, 9.8, 0.0, 0.5, "F.Cu")), &a).drops[0], r(9.8, 0.5));
    // the side of a track that goes by the pad, 0.3 mm off its middle
    close(solved(&board(10.0, OZ, &[track(0.0, 0.0, 0.0, 0.3, 0.5, "F.Cu"), track(0.0, 0.3, 14.0, 0.3, 0.5, "F.Cu")].concat()), &a).drops[0], r(10.3, 0.5));
    // and out of reach of both
    assert!(drop(&board(10.0, OZ, &track(0.0, 0.0, 9.6, 0.0, 0.5, "F.Cu")), &a).is_err());
}
#[test] fn a_curve_of_short_pieces_keeps_its_length() {
    // 100 pieces of 0.1 mm in a track 1 mm wide: each end is inside its neighbours' copper
    let s: String = (0..100).map(|i| track(i as f64 / 10.0, 0.0, (i + 1) as f64 / 10.0, 0.0, 1.0, "F.Cu")).collect();
    // what lies in the two pads (0.1 mm each way) is theirs
    close(solved(&board(10.0, OZ, &s), &q(&[("B.1", 1.0)])).drops[0], r(9.8, 1.0));
}
/// Ohms from side to side of a square of 1 oz copper.
const SQUARE: f64 = 1.724e-8 / 35e-6;
fn about(a: f64, b: f64, share: f64) { assert!((a - b).abs() <= b.abs() * share, "{a} is not {b} within {share}") }
/// A pad of any size on net P.
fn pad(name: &str, x: f64, y: f64, w: f64, h: f64) -> String { format!("(footprint \"x\" (layer \"F.Cu\") (at {x} {y}) (property \"Reference\" \"{name}\") (pad \"1\" smd rect (at 0 0) (size {w} {h}) (layers \"F.Cu\") (net \"P\")))") }
fn from(source: &str, loads: &[(&str, f64)]) -> Ask { Ask { source: source.into(), ..q(loads) } }
fn plate(layer: &str, x0: f64, y0: f64, x1: f64, y1: f64) -> String { fill(layer, "", &[(x0, y0), (x1, y0), (x1, y1), (x0, y1)]) }
/// Solved with a mesh, which moved the answer by less than the 2 % allowed when it was halved.
fn meshed(b: &Pcb, a: &Ask) -> Solved { let s = solved(b, a); assert!(s.moved.is_some_and(|m| m <= plane::LIMIT), "{:?}", s.moved); s }

#[test] fn a_plane_between_two_bars_is_its_length_over_its_width() {
    // 20 mm between the bars, 5 mm wide: four squares
    let b = board(50.0, OZ, &[pad("C", 20.0, 20.0, 1.0, 5.0), pad("D", 41.0, 20.0, 1.0, 5.0), plate("F.Cu", 19.5, 17.5, 41.5, 22.5)].concat());
    let s = meshed(&b, &from("C.1", &[("D.1", 2.0)]));
    about(s.drops[0], 2.0 * 4.0 * SQUARE, 1e-6);
    about(s.watts, 4.0 * 4.0 * SQUARE, 1e-6);
    assert!(s.items.is_empty() && s.planes.len() == 1 && s.planes[0].0 == "zone fill [P] on F.Cu", "{:?}", s.planes);
    // hot, and twice as thick
    about(meshed(&b, &Ask { copper_c: 70.0, ..from("C.1", &[("D.1", 2.0)]) }).drops[0], 8.0 * SQUARE * (1.0 + 0.00393 * 50.0), 1e-6);
}
#[test] fn a_plane_carries_what_the_loads_give_back() {
    // the same plate with the current the other way: the loads' sum is below zero, and the volts turn over with it
    let b = board(50.0, OZ, &[pad("C", 20.0, 20.0, 1.0, 5.0), pad("D", 41.0, 20.0, 1.0, 5.0), plate("F.Cu", 19.5, 17.5, 41.5, 22.5)].concat());
    let (a, field) = mapped_signed(&b, &from("C.1", &[("D.1", -2.0)]), 0.05).unwrap();
    let Outcome::Solved(s) = a.outcome else { panic!("not solved") };
    about(s.drops[0], -2.0 * 4.0 * SQUARE, 1e-6);
    assert!(field.is_some());
}
#[test] fn a_corner_counts_for_0_559_squares() {
    // an L of 4 mm copper: two arms of 10 mm, and the square where they meet
    let l = fill("F.Cu", "", &[(20.0, 20.0), (35.0, 20.0), (35.0, 24.0), (24.0, 24.0), (24.0, 35.0), (20.0, 35.0)]);
    let b = board(50.0, OZ, &[pad("C", 34.5, 22.0, 1.0, 4.0), pad("D", 22.0, 34.5, 4.0, 1.0), l].concat());
    about(meshed(&b, &from("C.1", &[("D.1", 1.0)])).drops[0], (20.0 / 4.0 + 0.5589) * SQUARE, 0.01);
}
#[test] fn two_vias_in_a_wide_plane_follow_the_logarithm() {
    // barrels of 0.17 mm radius, 6 mm apart, in a plane that is wide beside that
    let b = board(6.0, OZ, &[via(0.0, 0.0), via(6.0, 0.0), plate("B.Cu", -37.0, -40.0, 43.0, 40.0)].concat());
    let barrel = 1.724e-8 * 1.545e-3 / (std::f64::consts::PI * 0.32e-3 * 0.02e-3);
    let s = meshed(&b, &q(&[("B.1", 1.0)]));
    let sheet = SQUARE / std::f64::consts::PI * (3.0f64 / 0.17).acosh();
    about(s.drops[0], sheet + 2.0 * barrel, 0.01);
    about(s.planes[0].1, sheet, 0.015);
    about(s.items[0].amps, 1.0, 1e-6);
}
#[test] fn halving_the_mesh_moves_the_answer_less_than_two_percent() {
    // a pad on thermal spokes, a neck between two halves, a via down to a second plane and back up: checked against a mesh of its own
    let gap = |x: f64, y: f64| [(x - 0.8, y - 0.8), (x + 0.8, y + 0.8)];
    let [(gx, gy), (hx, hy)] = gap(4.0, 0.0);
    // the gap round C.1 is cut in from the left on a seam; a spoke 0.3 wide comes in from the right
    let top = fill("F.Cu", "", &[(-3.0, -5.0), (9.0, -5.0), (9.0, 5.0), (-3.0, 5.0), (-3.0, 0.0), (gx, 0.0), (gx, hy), (hx, hy), (hx, 0.15), (4.2, 0.15), (4.2, -0.15), (hx, -0.15), (hx, gy), (gx, gy), (gx, 0.0), (-3.0, 0.0)]);
    let b = board(20.0, OZ, &[pad("C", 4.0, 0.0, 1.0, 1.0), top, via(8.0, 3.0), via(8.0, -3.0), plate("B.Cu", 6.0, -5.0, 16.0, 5.0), via(15.0, 0.0), track(15.0, 0.0, 20.0, 0.0, 0.5, "F.Cu")].concat());
    let a = from("C.1", &[("B.1", 1.0), ("A.1", 0.5)]);
    let s = meshed(&b, &a);
    assert!(s.imbalance < 1e-7, "{}", s.imbalance);
    about(s.watts, s.drops[0] + 0.5 * s.drops[1], 1e-6);
    assert_eq!(s.planes.len(), 2);
}
#[test] fn a_track_in_a_plane_is_the_planes_copper() {
    // a plate 10 mm wide between two bars; a track of the same net along it, and one that hangs in it, change nothing
    let bare = [pad("C", 20.0, 20.0, 1.0, 10.0), pad("D", 41.0, 20.0, 1.0, 10.0), plate("F.Cu", 19.5, 15.0, 41.5, 25.0)].concat();
    let a = from("C.1", &[("D.1", 1.0)]);
    let with = bare.clone() + &track(20.0, 20.0, 41.0, 20.0, 2.0, "F.Cu") + &track(30.0, 17.0, 33.0, 23.0, 0.5, "F.Cu");
    about(meshed(&board(50.0, OZ, &with), &a).drops[0], 2.0 * SQUARE, 1e-6);
    // the seam of a hole is no cut: a hole as wide as nothing
    let seam = [pad("C", 20.0, 20.0, 1.0, 10.0), pad("D", 41.0, 20.0, 1.0, 10.0), fill("F.Cu", "", &[(19.5, 15.0), (30.0, 15.0), (30.0, 24.0), (30.0, 15.0), (41.5, 15.0), (41.5, 25.0), (19.5, 25.0)])].concat();
    about(meshed(&board(50.0, OZ, &seam), &a).drops[0], 2.0 * SQUARE, 1e-6);
}
#[test] fn a_track_into_a_plane_counts_to_its_edge() {
    let a = q(&[("B.1", 1.0)]);
    let ends = [track(0.0, 0.0, 3.0, 0.0, 0.5, "F.Cu"), track(7.0, 0.0, 10.0, 0.0, 0.5, "F.Cu")].concat();
    let pour = plate("F.Cu", 2.0, -2.0, 8.0, 2.0);
    let s = meshed(&board(10.0, OZ, &[ends, pour.clone()].concat()), &a);
    // two tracks of 2 mm; a sheet of 6 x 4 fed over 0.5 mm of its ends, worked out by the series for a strip
    let (w, half): (f64, f64) = (4.0, 0.25);
    let pi = std::f64::consts::PI;
    let spread: f64 = (1..2000).map(|k| { let n = k as f64 * 2.0 * pi / w; let f = (n * half).sin() / (n * half); f * f / n * 2.0 }).sum::<f64>() / w;
    let plain = 2.0 * r(2.0, 0.5) + SQUARE * 6.0 / 4.0;
    assert!(s.drops[0] > plain && s.drops[0] < plain + 2.0 * SQUARE * spread * 1.05, "{} {} {}", s.drops[0], plain, plain + 2.0 * SQUARE * spread);
    // beside a track that goes all the way, all of its copper in the middle is the plane's
    let through = meshed(&board(10.0, OZ, &[track(0.0, 0.0, 10.0, 0.0, 0.5, "F.Cu"), pour].concat()), &a);
    about(through.drops[0], s.drops[0], 1e-3);
}
#[test] fn planes_on_two_layers_share_the_current() {
    // two plates, one over the other, sewn at both ends by a row of vias: the front one alone, or half of it and a little more
    let row = |x: f64| (0..9).map(|i| via(x, 16.0 + i as f64)).collect::<String>();
    let one = [pad("C", 20.0, 20.0, 1.0, 10.0), pad("D", 81.0, 20.0, 1.0, 10.0), plate("F.Cu", 19.5, 15.0, 81.5, 25.0)].concat();
    let a = from("C.1", &[("D.1", 1.0)]);
    let alone = meshed(&board(90.0, OZ, &one), &a).drops[0];
    let both = meshed(&board(90.0, OZ, &[one, row(21.5), row(79.5), plate("B.Cu", 19.5, 15.0, 81.5, 25.0)].concat()), &a);
    assert!(both.drops[0] > alone / 2.0 && both.drops[0] < alone * 0.6, "{} of {alone}", both.drops[0]);
    assert!(both.planes.len() == 2 && both.items.len() == 18, "{:?}", both.planes);
    about(both.watts, both.drops[0], 1e-6);
}
#[test] fn zones_that_meet_are_one_plane() {
    let bars = [pad("C", 20.0, 20.0, 1.0, 5.0), pad("D", 41.0, 20.0, 1.0, 5.0)].concat();
    let a = from("C.1", &[("D.1", 1.0)]);
    // side by side with a corner of one on a side of the other, and over each other
    let abut = [plate("F.Cu", 19.5, 17.5, 30.0, 22.5), fill("F.Cu", "", &[(30.0, 17.5), (41.5, 17.5), (41.5, 22.5), (30.0, 22.5), (30.0, 20.0)])].concat();
    let over = [plate("F.Cu", 19.5, 17.5, 32.0, 22.5), plate("F.Cu", 28.0, 17.5, 41.5, 22.5)].concat();
    for zones in [abut, over] { about(meshed(&board(50.0, OZ, &(bars.clone() + &zones)), &a).drops[0], 4.0 * SQUARE, 1e-6) }
    // but not with a gap between them
    let apart = [plate("F.Cu", 19.5, 17.5, 30.0, 22.5), plate("F.Cu", 30.2, 17.5, 41.5, 22.5)].concat();
    assert!(drop(&board(50.0, OZ, &(bars + &apart)), &a).unwrap_err().contains("not joined by copper"));
}
#[test] fn a_plane_that_only_the_side_of_a_track_reaches_carries_its_share() {
    // the plane's edge is 0.2 mm off the centre line of a track 0.5 mm wide: they lie on each other over 6 mm
    let line = track(0.0, 0.0, 10.0, 0.0, 0.5, "F.Cu");
    let s = meshed(&board(10.0, OZ, &(line + &plate("F.Cu", 2.0, 0.2, 8.0, 6.0))), &q(&[("B.1", 1.0)])).drops[0];
    assert!(s < r(10.0, 0.5) * 0.65 && s > r(4.0, 0.5), "{s} of {}", r(10.0, 0.5));
}
#[test] fn the_answer_tells_the_planes_apart() {
    let b = board(50.0, OZ, &[pad("C", 20.0, 20.0, 1.0, 5.0), pad("D", 41.0, 20.0, 1.0, 5.0), plate("F.Cu", 19.5, 17.5, 41.5, 22.5)].concat());
    let a = from("C.1", &[("D.1", 1.0)]);
    let v = answer(&a, &drop(&b, &a).unwrap());
    assert_eq!((v["status"].as_str(), v["planes"][0]["what"].as_str(), v["most_loaded"].is_null()), (Some("computed"), Some("zone fill [P] on F.Cu"), true), "{v}");
    assert!(v["mesh_change_pct"].as_f64().is_some_and(|m| m < 2.0), "{v}");
}
#[test] fn copper_that_carries_nothing_does_not_stop_the_answer() {
    let line = track(0.0, 0.0, 10.0, 0.0, 0.5, "F.Cu");
    // a plane at the end of a branch without a load; a teardrop on the pad; another net's plane over it all
    let stub = [line.clone(), track(5.0, 0.0, 5.0, 5.0, 0.5, "F.Cu"), via(5.0, 5.0), fill("B.Cu", "", &[(2.0, 4.0), (8.0, 4.0), (8.0, 8.0), (2.0, 8.0)])].concat();
    let drop_shape = fill("F.Cu", "(attr (teardrop (type padvia)))", &[(0.0, -0.4), (1.0, 0.0), (0.0, 0.4)]);
    let other = fill("F.Cu", "", &[(-2.0, -2.0), (12.0, -2.0), (12.0, 2.0), (-2.0, 2.0)]).replace("\"P\"", "\"OTHER\"");
    for extra in [stub, line.clone() + &drop_shape, line + &other] { close(solved(&board(10.0, OZ, &extra), &q(&[("B.1", 1.0)])).drops[0], r(10.0, 0.5)) }
}
#[test] fn drawn_copper_and_empty_zones_are_told() {
    let line = track(0.0, 0.0, 10.0, 0.0, 0.5, "F.Cu");
    let drawn = line.clone() + "(gr_line (start 0 1) (end 10 1) (stroke (width 1) (type solid)) (layer \"F.Cu\") (net \"P\"))";
    assert!(skipped(&board(10.0, OZ, &drawn), &q(&[("B.1", 1.0)])).contains("gr_line"));
    let empty = "(zone (net \"P\") (layers \"F.Cu\" \"B.Cu\") (polygon (pts (xy 0 0) (xy 9 0) (xy 9 9))))";
    assert!(drop(&board(10.0, OZ, &(line + empty)), &q(&[("B.1", 1.0)])).unwrap().warnings[0].contains("on F.Cu, B.Cu has no fill"));
    assert!(drop(&board(10.0, OZ, empty), &q(&[("B.1", 1.0)])).unwrap_err().contains("fill zones and save"));
}
#[test] fn a_question_the_board_cannot_answer_says_why() {
    let b = board(10.0, OZ, &track(0.0, 0.0, 10.0, 0.0, 0.5, "F.Cu"));
    let e = |a: Ask| drop(&b, &a).unwrap_err();
    assert!(e(q(&[("Z.9", 1.0)])).contains("no pad Z.9"));
    assert!(e(q(&[("Q.1", 1.0)])).contains("on net OTHER, not P"));
    assert!(e(q(&[("A.1", 1.0)])).contains("both the source and a load"));
    assert!(e(q(&[("B.1", 0.0)])).contains("not a current above zero"));
    assert!(e(q(&[])).contains("no loads"));
    assert!(e(Ask { net: "V".into(), ..q(&[("B.1", 1.0)]) }).contains("no net V"));
    assert!(ask(&json!({"net": "P", "source": "A.1", "loads": [{"pad": "B.1"}]})).unwrap_err().contains("no amps"));
    assert!(ask(&json!({"net": "P", "source": "A.1", "loads": [{"pad": "B.1", "amps": 1}], "copper_c": "hot"})).unwrap_err().contains("not a number"));
}
#[test] fn a_turned_pad_is_joined_only_where_its_copper_is() {
    let p = PadRef { name: "U.1".into(), pad: 0, centre: Pt { x: 0, y: 0 }, size: (2_000_000, 400_000), deg: 45.0, shape: "rect".into() };
    let at = |x: i128, y: i128| hits(&p, Pt { x, y }, Pt { x, y });
    // y runs down, a positive angle turns counter-clockwise: the pad's long axis goes up to the right
    assert!(at(600_000, -600_000) && at(-600_000, 600_000) && !at(600_000, 600_000));
    let round = PadRef { size: (1_000_000, 1_000_000), shape: "circle".into(), ..p };
    assert!(hits(&round, Pt { x: -900_000, y: 0 }, Pt { x: 900_000, y: 0 }) && !hits(&round, Pt { x: 400_000, y: 400_000 }, Pt { x: 400_000, y: 400_000 }));
}
#[test] fn elimination_agrees_with_plain_gauss_on_meshes() {
    let mut seed = 7u64;
    let mut rnd = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % 10_000) as f64 / 10_000.0 };
    for n in [2usize, 5, 17, 40] {
        let mut res: Vec<(usize, usize, f64)> = (1..n).map(|k| (k, (rnd() * k as f64) as usize, 0.001 + rnd())).collect();
        for _ in 0..n { let (a, b) = ((rnd() * n as f64) as usize, (rnd() * n as f64) as usize); if a != b { res.push((a, b, 0.001 + rnd())) } }
        let draw: HashMap<usize, f64> = (1..n).map(|k| (k, rnd())).collect();
        let v = solve(n, &res, 0, &draw);
        // node 0 fixed at zero; rows 1.. of the conductance matrix, with the currents as the last column
        let mut m = vec![vec![0.0; n]; n - 1];
        for &(a, b, r) in &res { for (x, y) in [(a, b), (b, a)] { if x > 0 { m[x - 1][x - 1] += 1.0 / r; if y > 0 { m[x - 1][y - 1] -= 1.0 / r } } } }
        for k in 1..n { m[k - 1][n - 1] = draw[&k] }
        for c in 0..n - 1 { for x in 0..n - 1 { if x != c { let f = m[x][c] / m[c][c]; for y in c..n { m[x][y] -= f * m[c][y] } } } }
        for k in 1..n { assert!((v[k] - m[k - 1][n - 1] / m[k - 1][k - 1]).abs() < 1e-9, "{n} nodes, node {k}") }
    }
}
/// A real board: every net's tracks, from its first pad to each other one, and its one plane. Every way is a number or a cut, and each balances.
#[test] fn a_real_board_balances_on_every_net() {
    let b = extract::pcb(&std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/files/fixtures/plot/ecc83-pp.kicad_pcb")).unwrap()).unwrap();
    let mut numbers = 0;
    let way = |net: usize, from: &str, to: &str| {
        let a = Ask { net: b.nets[net].clone(), source: from.into(), loads: vec![(to.to_string(), 0.5)], copper_c: 20.0, plating_um: 20.0 };
        let s = solved(&b, &a);
        assert!(s.drops[0] > 0.0 && s.imbalance < 1e-7);
        about(s.watts, 0.5 * s.drops[0], 1e-5);
        s
    };
    for net in (1..b.nets.len()).filter(|n| b.nets[*n] != "GND") {
        let names: Vec<&str> = b.pads.iter().filter(|p| b.model.board.pads[p.pad].net == net && !p.name.ends_with('.')).map(|p| p.name.as_str()).collect();
        for to in names.iter().skip(1).filter(|n| **n != names[0]) { way(net, names[0], to); numbers += 1 }
    }
    assert!(numbers > 10, "{numbers} ways computed");
    // the ground plane with its thermal spokes: 2.84 mV an amp, and 2.87 by a square grid of 0.025 mm worked out apart from this code
    let s = way(b.net("GND").unwrap(), "C1.2", "P3.2");
    assert!(s.moved.is_some_and(|m| m < plane::LIMIT), "{:?}", s.moved);
    about(s.drops[0], 0.5 * 2.84e-3, 0.01);
}
