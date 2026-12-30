use super::*;
use super::bodies::{Faces, Kind, Skin, Way};

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Ring { vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]] }
/// A two-layer board of 1 oz copper with the laminate's 1.5 mm between, `w` by `h` mm.
fn plate(w: f64, h: f64, top: Vec<Ring>, bottom: Vec<Ring>) -> Body { Body { edge: vec![rect(0.0, 0.0, w, h)], copper: vec![top, bottom], thick: vec![0.035; 2], gaps: vec![1.5], barrels: vec![], parts: vec![] } }
fn solid(w: f64, h: f64) -> Body { plate(w, h, vec![rect(0.0, 0.0, w, h)], vec![rect(0.0, 0.0, w, h)]) }
fn near(a: f64, b: f64, by: f64, what: &str) { assert!((a - b).abs() <= b.abs() * by, "{what}: {a} is not {b}") }
/// W/K of a square of both layers and the laminate.
const SHEET: f64 = 2.0 * K_CU * 35e-6 + K_ALONG * 1.5e-3;
fn both(f: &Field, p: Pt) -> f64 { let c = f.cell(p).unwrap(); (f.rise[0][c] + f.rise[1][c]) / 2.0 }

#[test] fn thermal_even_heat_leaves_evenly() {
    // 1 W all over the front of 50 x 40 mm: the back is warmed through the laminate only
    let b = solid(50.0, 40.0);
    let spots: Vec<Spot> = spread(&b.edge[0], 0.5).into_iter().map(|at| Spot { layer: 0, at, watts: 1.0 / 8000.0 }).collect();
    let f = solve(&b, &spots, Air::Even(10.0), 0.5).unwrap();
    let (face, through) = (10.0 * 2e-3, K_THROUGH * 2e-3 / 1.5e-3);
    let front = 1.0 / (face + face * through / (face + through));
    near(f.rise[0][300], front, 1e-4, "front"); near(f.rise[1][300], front * through / (face + through), 1e-4, "back");
    near(f.out, 1.0, 1e-5, "what leaves");
}
#[test] fn thermal_a_strip_heated_at_one_end_cools_as_a_fin() {
    let b = solid(100.0, 2.0);
    let spots: Vec<Spot> = (0..2).flat_map(|layer| (0..8).map(move |j| Spot { layer, at: [0.125, 0.125 + j as f64 * 0.25], watts: 0.3 / 16.0 })).collect();
    let f = solve(&b, &spots, Air::Even(10.0), 0.25).unwrap();
    let m = (2.0 * 10.0 / SHEET).sqrt();
    for x in [0.02, 0.05, 0.09] {
        let hand = 0.3 / (SHEET * 2e-3 * m) * (m * (0.1 - x)).cosh() / (m * 0.1).sinh();
        near(both(&f, [x * 1e3 + 0.125, 1.0]), hand, 0.01, &format!("{x} m"));
    }
}
#[test] fn thermal_a_point_in_a_wide_board_follows_the_bessel_function() {
    let b = solid(120.0, 120.0);
    let spots: Vec<Spot> = (0..2).map(|layer| Spot { layer, at: [60.25, 60.25], watts: 1.0 }).collect();
    let f = solve(&b, &spots, Air::Even(200.0), 0.5).unwrap();
    let reach = (SHEET / 400.0).sqrt() * 1e3; // mm
    for (n, k0) in [(1.0, 0.421024), (2.0, 0.113894)] { near(both(&f, [60.25 + n * reach, 60.25]), 2.0 * k0 / (std::f64::consts::TAU * SHEET), 0.03, &format!("{n} lengths away")) }
}
#[test] fn thermal_a_gap_in_the_copper_holds_the_heat_back() {
    // two halves of copper 1 mm apart on the front only; what leaves on the far side came through the gap's laminate
    let b = Body { edge: vec![rect(0.0, 0.0, 20.0, 10.0)], copper: vec![vec![rect(0.0, 0.0, 10.0, 10.0), rect(11.0, 0.0, 20.0, 10.0)]], thick: vec![0.035], gaps: vec![1.5], barrels: vec![], parts: vec![] };
    let f = solve(&b, &[Spot { layer: 0, at: [2.1, 5.1], watts: 0.2 }], Air::Even(10.0), 0.25).unwrap();
    let mean = |x0: f64, x1: f64| { let v: Vec<f64> = (0..f.rise[0].len()).filter(|i| (x0..x1).contains(&f.centre(*i)[0])).map(|i| f.rise[0][i]).collect(); v.iter().sum::<f64>() / v.len() as f64 };
    let crossing = 2.0 * 10.0 * 9.5e-3 * 10e-3 * mean(10.5, 20.0);
    near(mean(9.75, 10.0) - mean(11.0, 11.25), crossing * 1e-3 / (K_ALONG * 0.75e-3 * 10e-3), 0.05, "the step over the gap");
}
#[test] fn thermal_vias_carry_heat_to_the_back() {
    let far = |n: usize| {
        let mut b = solid(30.0, 30.0);
        b.barrels = (0..n).map(|i| Barrel { at: [14.0 + (i % 3) as f64, 14.0 + (i / 3) as f64], area: 0.02, l0: 0, l1: 1 }).collect();
        let f = solve(&b, &[Spot { layer: 0, at: [15.0, 15.0], watts: 1.0 }], Air::Even(10.0), 0.5).unwrap();
        let c = f.cell([15.0, 15.0]).unwrap(); (f.rise[0][c], f.rise[1][c])
    };
    let (bare, sewn) = (far(0), far(9));
    assert!(sewn.0 < bare.0 && sewn.1 > bare.1, "{bare:?} {sewn:?}");
}
/// Even heat warms the board as one lump: ΔT(1 - e^(-t/τ)), τ what it holds over what its faces give.
#[test] fn thermal_a_board_warms_with_its_own_time() {
    let b = solid(20.0, 20.0);
    let spots: Vec<Spot> = (0..400).map(|i| Spot { layer: i % 2, at: [(i % 20) as f64 + 0.5, (i / 20) as f64 + 0.5], watts: 0.4 / 400.0 }).collect();
    let (rise, tau) = (0.4 / (2.0 * 10.0 * 4e-4), (C_LAMINATE * 1.5e-3 + C_CU * 70e-6) / 20.0);
    let at: Vec<f64> = (0..48).map(|i| 0.5 * 1.2f64.powi(i)).collect();
    let film = march(&b, &spots, Air::Even(10.0), 1.0, &at).unwrap();
    for (f, t) in film.iter().zip(&at) { near(both(f, [10.0, 10.0]), rise * (1.0 - (-t / tau).exp()), 0.01, &format!("at {t} s")) }
    near(film.last().unwrap().hottest().0, solve(&b, &spots, Air::Even(10.0), 1.0).unwrap().hottest().0, 0.005, "and ends where the steady state is");
}
/// The place that is heated warms first; a far one later, and never more.
#[test] fn thermal_the_heat_takes_its_time_to_arrive() {
    let b = solid(60.0, 10.0);
    let film = march(&b, &[Spot { layer: 0, at: [2.0, 5.0], watts: 1.0 }], Air::Even(10.0), 1.0, &[0.0, 1.0, 10.0, 100.0, 1000.0]).unwrap();
    let (here, there) = (film.iter().map(|f| both(f, [2.0, 5.0])).collect::<Vec<_>>(), film.iter().map(|f| both(f, [55.0, 5.0])).collect::<Vec<_>>());
    assert!(here[0] == 0.0 && here.windows(2).all(|w| w[0] < w[1]) && here.iter().zip(&there).skip(1).all(|(a, b)| a > b), "{here:?} {there:?}");
    assert!(there[1] / there[4] < 0.01 && here[1] / here[4] > 0.1, "{here:?} {there:?}");
}
#[test] fn thermal_there_is_no_temperature_off_the_board_and_no_heat_is_lost_there() {
    let mut b = solid(20.0, 20.0);
    b.edge.push(rect(5.0, 5.0, 15.0, 15.0));
    let f = solve(&b, &[Spot { layer: 0, at: [10.0, 6.0], watts: 0.5 }], Air::Even(10.0), 0.5).unwrap();
    assert!(f.cell([10.0, 10.0]).is_none() && f.cell([-1.0, 2.0]).is_none() && f.cell([2.0, 2.0]).is_some());
    near(f.out, 0.5, 1e-5, "what leaves");
    assert!(solve(&b, &[], Air::Even(10.0), 0.5).unwrap().hottest().0 == 0.0, "no heat, no rise");
}

const ECC83: &[u8] = include_bytes!("../../../../test/files/fixtures/plot/ecc83-pp.kicad_pcb");
fn ask(ambient_c: Option<f64>, parts: &[(&str, f64)], copper: Vec<Spot>) -> Ask { Ask { ambient_c, parts: parts.iter().map(|p| (p.0.into(), p.1)).collect(), copper, left_out: vec!["R1".into()], limits: vec![("U1".into(), 40.0), ("R4".into(), 500.0)], sizes: HashMap::new() } }
fn said(a: &Ask) -> (Value, Option<Value>) { answer(ECC83, &super::super::formal::extract::pcb(ECC83).unwrap(), a) }

#[test] fn thermal_a_real_board_gives_off_the_heat_it_is_given() {
    let b = super::super::formal::extract::pcb(ECC83).unwrap();
    let q = json!({"net": "GND", "source": "C1.2", "loads": [{"pad": "P3.2", "amps": 5.0}]});
    let (r, field) = copper::mapped(&b, &copper::ask(&q).unwrap()).unwrap();
    let copper::Outcome::Solved(net) = r.outcome else { panic!("not computed") };
    let spots = field.unwrap().spots(FINEST);
    near(spots.iter().map(|s| s.watts).sum(), net.watts, 1e-9, "the copper's loss, point by point");
    let (v, map) = said(&ask(Some(30.0), &[("U1", 1.5), ("R4", 0.25), ("X9", 1.0)], spots));
    assert_eq!(v["status"], "estimated", "{v}");
    assert!(v["balance_pct"].as_f64().unwrap() < LEAK * 100.0, "{v}");
    near(v["in_w"].as_f64().unwrap(), 1.75 + net.watts, 1e-3, "every watt is counted once");
    assert_eq!(v["left_out"], json!(["R1", "X9"]), "a part without watts, and one that is not on the board");
    let (lo, hot, hi) = (v["range_c"][0].as_f64().unwrap(), v["hottest_c"].as_f64().unwrap(), v["range_c"][1].as_f64().unwrap());
    assert!(30.0 < lo && lo < hot && hot < hi, "{v}");
    let m = map.unwrap();
    assert_eq!((m["steps"].as_array().unwrap().len(), m["layers"].as_array().unwrap().len()), (m["colors"]["dark"].as_array().unwrap().len(), 2));
    assert_eq!(m["marks"].as_array().unwrap().iter().filter_map(|k| k["pad"].as_str()).collect::<Vec<_>>(), ["R4", "U1"]);
    let ticks = m["ticks"].as_array().unwrap();
    assert!((3..=8).contains(&ticks.len()) && ticks.windows(2).all(|t| t[0][0].as_f64() < t[1][0].as_f64() && t[0][1].as_f64() < t[1][1].as_f64()) && ticks.iter().all(|t| (0.0..=1.0).contains(&t[1].as_f64().unwrap())), "{ticks:?}");
    // each face is a picture as large as the board, solid where the board is, and lightest at the hottest point
    let edge = geom::area(&mesh::outline(&parse::board(ECC83).unwrap()).0);
    for l in m["layers"].as_array().unwrap() {
        use base64::Engine;
        let bytes = base64::engine::general_purpose::STANDARD.decode(l["png"].as_str().unwrap()).unwrap();
        let mut r = png::Decoder::new(&bytes[..]).read_info().unwrap();
        let mut px = vec![0; r.output_buffer_size()];
        r.next_frame(&mut px).unwrap();
        let (w, b) = (r.info().width as usize, l["box"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap() / 1e3).collect::<Vec<_>>());
        let mm = (b[2] - b[0]) / w as f64;
        near(px.chunks(4).map(|p| p[3] as f64 / 255.0).sum::<f64>() * mm * mm, edge, 0.002, "the picture's area");
        if l["name"] == v["layer"] {
            let at = [v["at"][0].as_f64().unwrap() - b[0], v["at"][1].as_f64().unwrap() - b[1]].map(|v| (v / mm) as usize);
            let light = |p: &[u8]| p[0] as u32 * 2 + p[1] as u32 * 7 + p[2] as u32;
            assert!(light(&px[(at[1] * w + at[0]) * 4..][..4]) * 100 > px.chunks(4).map(light).max().unwrap() * 85, "the hottest point is among the lightest");
        }
    }
}
#[test] fn thermal_nothing_is_filled_in() {
    for (a, missing) in [(ask(None, &[("U1", 1.0)], vec![]), json!(["ambient"])), (ask(Some(25.0), &[], vec![]), json!(["power"])), (ask(None, &[], vec![]), json!(["ambient", "power"]))] {
        let (v, m) = said(&a);
        assert_eq!(v, json!({"status": "missing_data", "missing": missing})); assert!(m.is_none());
    }
    assert_eq!(said(&ask(Some(25.0), &[("X9", 1.0)], vec![])).0["status"], "error", "no such part");
}

#[test] fn thermal_the_film_ends_where_the_solder_melts() {
    let mut a = ask(Some(25.0), &[("U1", 8.0)], vec![]);
    a.sizes = HashMap::from([("U1".to_string(), Size { sides: (22.0, 22.0), high: 40.0, volume: 14_000.0 })]);
    let v = film(ECC83, &super::super::formal::extract::pcb(ECC83).unwrap(), &a).unwrap();
    let last = |v: &Value| v.as_array().unwrap().last().unwrap().clone();
    near(last(&v["hottest"]).as_f64().unwrap(), MELTS, 0.02, "no hotter than that");
    let e = last(&v["events"]);
    assert_eq!((&e["kind"], &e["ref"], &e["limit_c"], &e["at"]), (&json!("melts"), &json!("U1"), &json!(MELTS), &last(&v["at"])), "{e}");
}
#[test] fn thermal_the_film_starts_at_the_air_and_ends_where_the_map_is() {
    use base64::Engine;
    let mut a = ask(Some(25.0), &[("U1", 0.8), ("R4", 0.05)], vec![]);
    a.sizes = HashMap::from([("U1".to_string(), Size { sides: (22.0, 22.0), high: 40.0, volume: 14_000.0 })]);
    let (a, b) = (a, super::super::formal::extract::pcb(ECC83).unwrap());
    let v = film(ECC83, &b, &a).unwrap();
    let n = |v: &Value| v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect::<Vec<_>>();
    let (at, hot, u1) = (n(&v["at"]), n(&v["hottest"]), n(&v["parts"]["U1"]));
    assert!(at.windows(2).all(|w| w[0] < w[1]) && hot.windows(2).all(|w| w[0] <= w[1]) && (at[0], hot[0], u1[0]) == (0.0, 25.0, 25.0), "{at:?} {hot:?} {u1:?}");
    let map = answer(ECC83, &b, &a).0;
    let map = map["hottest_c"].as_f64().unwrap().max(map["hottest_part"]["celsius"].as_f64().unwrap());
    near(hot[FRAMES - 1] - 25.0, map - 25.0, 0.1, "the film's cells are coarser than the map's");
    let faces = base64::engine::general_purpose::STANDARD.decode(v["faces"].as_str().unwrap()).unwrap();
    assert_eq!(faces.len(), FRAMES * 2 * 2 * (v["nx"].as_u64().unwrap() * v["ny"].as_u64().unwrap()) as usize);
    let most = faces.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).max().unwrap() as f64 * v["scale"].as_f64().unwrap();
    assert!(most <= hot[FRAMES - 1] - 24.9 && most > (hot[FRAMES - 1] - 25.0) * 0.5, "the faces and the numbers are the same film");
    let (ticks, colors) = (n(&v["ticks"]), v["colors"].as_array().unwrap());
    assert!(ticks[0] == 25.0 && ticks.windows(2).all(|w| w[0] < w[1]) && v["high"].as_f64().unwrap() >= hot[FRAMES - 1] && (4..=9).contains(&ticks.len()), "{ticks:?}");
    let light = |i: usize| { let c = u32::from_str_radix(&colors[i].as_str().unwrap()[1..], 16).unwrap(); (c >> 16) * 2 + (c >> 8 & 255) * 7 + (c & 255) };
    assert!((1..colors.len()).all(|i| light(i) > light(i - 1)), "the hotter the lighter: {colors:?}");
    // the part with the watts warms first, its limit is passed while the other's is not, and the one whose size is not known is named
    let e = v["events"].as_array().unwrap();
    assert_eq!(e.iter().map(|e| (e["kind"].as_str().unwrap(), e["ref"].as_str().unwrap())).collect::<Vec<_>>(), [("warms", "U1"), ("limit", "U1")], "{e:?}");
    assert_eq!(v["no_mass"], json!(["R4"]));
    let u1 = &v["bodies"]["U1"];
    assert_eq!((u1["high"].as_f64(), u1["t"].as_array().unwrap().len(), u1["t"][3].as_array().unwrap().len()), (Some(40.0), FRAMES, TALL));
    // its cells are on the faces' scale, and the hottest of them is the number beside it
    let cells = base64::engine::general_purpose::STANDARD.decode(u1["cells"].as_str().unwrap()).unwrap();
    let each = (u1["nx"].as_u64().unwrap() * u1["ny"].as_u64().unwrap()) as usize * TALL;
    assert!(each > TALL && cells.len() == FRAMES * each * 2 && u1["box"].as_array().unwrap().len() == 4, "{each}");
    let last = cells[(FRAMES - 1) * each * 2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).max().unwrap() as f64 * v["scale"].as_f64().unwrap();
    near(last, n(&v["parts"]["U1"])[FRAMES - 1] - 25.0, 0.01, "the part's own cells");
}

// ---- the parts

fn part(kind: Kind, watts: f64) -> Part {
    let at = [10.0, 10.0];
    Part { name: kind.id().into(), kind, back: false, base: rect(5.0, 5.0, 15.0, 15.0), area: 100.0, round: 40.0, high: 10.0, sized: true, cells: (1, 1), k: [kind.stuff().side, kind.stuff().side, kind.stuff().up], watts, ways: vec![Way { from: 0, layer: 0, at, wk: 0.1 }] }
}
fn with(parts: Vec<Part>) -> Body { Body { parts, ..solid(20.0, 20.0) } }
/// Heat put into a body leaves by the body and by the board, all of it; and what is in the way of the board's face gives nothing twice.
#[test] fn thermal_a_part_gives_its_heat_to_the_air_and_to_the_board() {
    let f = solve(&with(vec![part(Kind::Power, 1.0)]), &[], Air::Even(10.0), 1.0).unwrap();
    near(f.out, 1.0, 1e-5, "what leaves");
    assert!(f.part(0) > f.hottest().0 && f.hottest().0 > 1.0, "the part is hotter than its board: {} {}", f.part(0), f.hottest().0);
    // 0.1 W/K of way: what goes to the board is what the two are apart by, and the board gives it off
    let to = (f.parts[0][0] - f.rise[0][f.cell([10.0, 10.0]).unwrap()]) * 0.1;
    let board: f64 = (0..2).flat_map(|l| f.rise[l].iter().enumerate().map(move |(c, t)| (l, c, t))).filter(|(l, c, _)| { let p = f.centre(*c); *l == 1 || !((5.0..15.0).contains(&p[0]) && (5.0..15.0).contains(&p[1])) }).map(|(_, _, t)| t * 10.0 * 1e-6).sum();
    near(to, board, 0.01, "through the board");
}
/// Metal is as warm at its top as at its foot; plastic warmed from below stays behind, and catches up only in part.
#[test] fn thermal_metal_warms_through_at_once_and_plastic_stays_behind() {
    let warm = |k: Kind| { let mut p = part(k, 0.0); p.ways[0].wk = 1.0; march(&with(vec![p]), &[Spot { layer: 0, at: [10.0, 10.0], watts: 1.0 }], Air::Even(10.0), 1.0, &[0.0, 30.0, 5000.0]).unwrap().iter().map(|f| f.layers(0)).collect::<Vec<_>>() };
    let (metal, plastic) = (warm(Kind::Power), warm(Kind::Plastic));
    let even = |t: &[f64; TALL]| t[TALL - 1] / t[0];
    assert!(even(&metal[1]) > 0.95 && even(&plastic[1]) < 0.35, "after 30 s: {metal:?} {plastic:?}");
    assert!(even(&metal[2]) > 0.99 && (0.35..0.9).contains(&even(&plastic[2])), "at last: {metal:?} {plastic:?}");
}
#[test] fn thermal_a_part_is_known_by_its_footprint_and_else_by_its_letters() {
    for (n, r, k) in [("Capacitor_THT:CP_Radial_D10.0mm_P5.00mm", "C1", Kind::Electrolytic), ("Capacitor_Tantalum_SMD:CP_EIA-3216-18_Kemet-A", "C2", Kind::Tantalum), ("Capacitor_SMD:C_0603_1608Metric", "C3", Kind::Ceramic),
        ("Capacitor_THT:C_Rect_L7.0mm_W2.5mm_P5.00mm", "C4", Kind::Film), ("Resistor_SMD:R_0402_1005Metric", "R1", Kind::Resistor), ("Inductor_SMD:L_1210_3225Metric", "L1", Kind::Magnetic), ("Connector_USB:USB_C", "J1", Kind::Plastic),
        ("Package_TO_SOT_THT:TO-220-3_Vertical", "U1", Kind::Power), ("Package_SO:SOIC-8_3.9x4.9mm_P1.27mm", "U2", Kind::Chip), ("Crystal:Crystal_HC49-U_Vertical", "Y1", Kind::Crystal), ("mine:thing", "R12", Kind::Resistor), ("mine:thing", "Q3", Kind::Chip),
        // (a TO-39 is a small can, and "shielded" has no LED in it)
        ("Package_TO_SOT_THT:TO-3", "Q1", Kind::Power), ("Package_TO_SOT_THT:TO-3P-3_Vertical", "Q2", Kind::Power), ("Package_TO_SOT_THT:TO-39-3", "Q4", Kind::Chip), ("mine:USB_A_Shielded", "J2", Kind::Plastic), ("LED_THT:LED_D5.0mm", "D4", Kind::Chip)] {
        assert_eq!(Kind::of(n, r), k, "{n} {r}");
    }
}
/// An 8-pin SOIC on JEDEC's board with two planes (76 x 114 mm): TI gives the LM358 124.7 K/W from its inside to the air there (RθJA, D package).
#[test] fn thermal_a_small_package_is_as_hot_as_its_datasheet_says() {
    let pad = |i: usize| [38.0 - 2.7 + 5.4 * (i / 4) as f64, 57.0 - 1.905 + 1.27 * (i % 4) as f64];
    let mut p = Part { name: "U1".into(), kind: Kind::Chip, back: false, base: rect(36.05, 54.55, 39.95, 59.45), area: 19.1, round: 17.6, high: 1.6, sized: true, cells: (5, 7), k: [0.9; 3], watts: 0.5, ways: vec![Way { from: 0, layer: 0, at: [38.0, 57.0], wk: 0.0023 }] };
    p.ways.extend((0..8).map(|i| Way { from: TALL / 2, layer: 0, at: pad(i), wk: bodies::through_mould(0.5 * K_CU * 0.6 * 0.15e-3 / 1.5, 0.6) }));
    let traces: Vec<Ring> = (0..8).map(|i| { let [x, y] = pad(i); if i < 4 { rect(x - 25.0, y - 0.125, x, y + 0.125) } else { rect(x, y - 0.125, x + 25.0, y + 0.125) } }).chain((0..8).map(|i| { let [x, y] = pad(i); rect(x - 0.75, y - 0.3, x + 0.75, y + 0.3) })).collect();
    let plane = vec![rect(1.0, 1.0, 75.0, 113.0)];
    let b = Body { edge: vec![rect(0.0, 0.0, 76.0, 114.0)], copper: vec![traces, plane.clone(), plane, vec![]], thick: vec![0.07, 0.035, 0.035, 0.07], gaps: vec![0.3, 0.8, 0.3], barrels: vec![], parts: vec![p] };
    near(solve(&b, &[], Air::Still { c: 25.0, times: 1.0 }, 0.5).unwrap().part(0) / 0.5, 124.7, 0.15, "K/W");
}

/// What still air takes: by hand from the same correlations, for a 100 mm square face and an upright one of 10 mm, 50 K over 25 °C. The
/// radiation of a painted surface alone is 7 W/m²K there.
#[test] fn thermal_the_air_takes_more_from_what_is_warmer() {
    let (still, skin) = (Air::Still { c: 25.0, times: 1.0 }, |faces, long| Skin { node: 0, area: 1.0, behind: f64::INFINITY, faces, long });
    for (s, h) in [(skin(Faces::Up, 0.025), 7.0 + 9.0), (skin(Faces::Down, 0.025), 7.0 + 4.5), (skin(Faces::Side, 0.01), 7.0 + 13.0)] {
        near(still.takes(&s, 50.0), h, 0.08, &format!("{s:?}"));
        assert!(still.takes(&s, 100.0) > still.takes(&s, 50.0) && still.takes(&s, 0.0) > 5.0);
    }
    let rise = |w: f64| solve(&with(vec![part(Kind::Power, w)]), &[], still, 1.0).unwrap().part(0);
    let (one, four) = (rise(1.0), rise(4.0));
    assert!(four > 2.5 * one && four < 3.6 * one, "four times the watts, less than four times the rise: {one} {four}");
}
/// A resistor's leads are at its two ends and its heat all along it: the middle is the hottest, as on any of them.
#[test] fn thermal_a_resistor_is_hottest_in_its_middle_and_a_chip_over_its_die() {
    let long = |kind: Kind, cells| { let mut p = part(kind, 0.5);
        (p.base, p.area, p.round, p.high, p.cells) = (rect(6.0, 9.0, 14.0, 11.0), 12.0, 17.0, 2.0, cells);
        p.ways = [[5.0, 10.0], [15.0, 10.0]].map(|at| Way { from: TALL / 2, layer: 0, at, wk: 0.03 }).to_vec();
        let f = solve(&with(vec![p.clone()]), &[], Air::Still { c: 25.0, times: 1.0 }, 0.5).unwrap();
        near(f.out, 0.5, 0.01, "what leaves");
        (0..7).map(|x| f.parts[0][p.cell(x, 0, TALL - 1)]).collect::<Vec<_>>() };
    for k in [Kind::Resistor, Kind::Chip] {
        let t = long(k, (7, 1));
        assert!(t[3] > t[1] && t[1] > t[0] && (t[0] - t[6]).abs() < 0.05 * t[3], "{k:?}: {t:?}");
    }
}
/// A film that ends where the solder melts is worked out once: its last instant is that one, its instants are spread over the time up to it, and each
/// is what the board is then. One that never comes to that goes on to the end.
#[test] fn thermal_a_film_ends_where_it_melts_and_is_the_board_as_it_warms() {
    let (still, body) = (Air::Still { c: 25.0, times: 1.0 }, with(vec![part(Kind::Power, 4.0)]));
    let last = solve(&body, &[], still, 1.0).unwrap().top();
    let (at, frames, melted) = instants(&body, &[], still, 1.0, last * 0.6).unwrap();
    assert!(melted && at.len() == frames.len() && (FRAMES - 3..FRAMES + 4).contains(&at.len()), "{at:?}");
    assert!(at.windows(2).all(|t| t[0] < t[1]) && frames.windows(2).all(|f| f[0].top() < f[1].top()), "{at:?}");
    near(frames.last().unwrap().top(), last * 0.6, 0.01, "where it ends");
    for (a, b) in frames.iter().zip(&march(&body, &[], still, 1.0, &at).unwrap()) { assert!((a.top() - b.top()).abs() < 0.02 * last, "{} {}", a.top(), b.top()) }
    let (at, frames, melted) = instants(&body, &[], still, 1.0, last * 2.0).unwrap();
    assert!(!melted && at.len() == FRAMES);
    near(frames.last().unwrap().top(), last, 0.02, "steady");
}
/// A regulator on a bare board, a capacitor and a sensor beside it: each is told what helps, and the board worked out again says that it does.
#[test] fn thermal_advice_is_worth_what_it_says() {
    let at = |kind: Kind, name: &str, x: f64, watts: f64| { let mut p = part(kind, watts); p.name = name.into(); let d = [x - 10.0, 10.0]; for q in &mut p.base { q[0] += d[0]; q[1] += d[1] } p.ways[0].at = [x, 20.0]; p.ways[0].wk = 0.2; p };
    let bare = |parts: Vec<Part>| { let mut b = solid(100.0, 40.0); for c in &mut b.copper { *c = vec![] } b.parts = parts; b };
    let ask = Ask { ambient_c: Some(25.0), parts: vec![("U1".into(), 1.5)], ..Default::default() };
    let said = |b: Body, ask: &Ask, sensors: &[String]| advice::advise_for_test(b, ask, sensors);
    let all = said(bare(vec![at(Kind::Power, "U1", 40.0, 1.5), at(Kind::Electrolytic, "C1", 29.0, 0.0), at(Kind::Chip, "U2", 51.0, 0.0)]), &Ask { limits: vec![("U1".into(), 60.0)], ..ask }, &["U2".to_string()]);
    let of = |k: &str| all.iter().find(|a| a["kind"] == k).unwrap_or_else(|| panic!("no {k}: {all:?}"));
    assert!(of("cool")["say"].as_str().unwrap().ends_with("its limit is 60 °C"), "{all:?}");
    assert!(of("sense")["say"].as_str().unwrap().contains("because of U1, 11 mm away"), "{all:?}");
    assert!(of("sense")["do"].as_str().unwrap().starts_with("Move it"), "{all:?}");
    // nothing warm, nothing to say
    assert!(said(bare(vec![at(Kind::Power, "U1", 20.0, 0.01), at(Kind::Electrolytic, "C1", 32.0, 0.0)]), &Ask { ambient_c: Some(25.0), parts: vec![("U1".into(), 0.01)], ..Default::default() }, &[]).is_empty());
    assert!(advice::senses("SHT40-AD1B", "") && advice::senses("x", "Sensor_Humidity:Sensirion_DFN-4") && !advice::senses("LM358", "Package_SO:SOIC-8"));
}
