use super::super::cases::tests as shared;
use super::*;

/// The healthy board of the cases' tests, its 10 V coming up and going again; R1 and C1's leakage make a lamp of C1.
fn ran() -> Value {
    let at = [0.0, 0.1, 0.2];
    let amps = [0.0, 0.5, 0.25];
    let pads: Vec<Value> = [("R1.1", "IN", 1.0), ("R1.2", "OUT", -1.0), ("C1.1", "OUT", 1.0), ("C1.2", "GND", -1.0), ("J1.1", "IN", -1.0), ("J1.2", "GND", 1.0)].iter().map(|(p, n, s)| json!([p, n, amps.map(|a| a * s)])).collect();
    json!({"case": "Power-up", "fault": [], "limits": [{"part": "R1", "amps": 0.4, "source": "a drawing"}], "nets": {"IN": 10.0, "OUT": 5.0, "GND": 0.0}, "pads": [["R1.1", "IN", 0.5]], "lamps": [{"ref": "C1", "amps": 0.5}],
        "run": {"at": at, "still": ["U9"], "nets": {"IN": [0.0, 10.0, 5.0], "OUT": [0.0, 5.0, 2.5], "GND": [0.0, 0.0, 0.0]}, "pads": pads}})
}
fn cells(f: &Value, k: usize) -> Vec<u8> {
    use base64::Engine;
    let b = base64::engine::general_purpose::STANDARD.decode(f["frames"][k].as_str().unwrap()).unwrap();
    b.chunks_exact(2).flat_map(|r| std::iter::repeat_n(r[0], r[1] as usize + 1)).collect()
}

#[test] fn cases_run_keeps_the_instants_a_line_cannot_stand_for() {
    let t: Vec<f64> = (0..=1000).map(|i| i as f64).collect();
    // still, then a step, then still
    let step: Vec<f64> = t.iter().map(|x| if *x < 400.0 { 0.0 } else { 1.0 }).collect();
    let (at, stray) = instants(&t, &[step], INSTANTS);
    assert_eq!((at, stray), (vec![0, 399, 400, 1000], 0.0));
    // far more goes on than can be shown, and it says so
    let busy: Vec<f64> = t.iter().map(|x| (x * 0.9).sin()).collect();
    let (at, stray) = instants(&t, &[busy], INSTANTS);
    assert!(at.len() <= INSTANTS && stray > STRAY, "{stray}");
    assert_eq!(spanned(&[vec![0.0, 5.0], vec![-5.0, 0.0]]), [vec![0.0, 0.5], vec![-0.5, 0.0]]);
}
#[test] fn cases_run_a_lamp_is_as_bright_as_its_current() {
    let c = ran();
    assert_eq!([0, 1, 2].map(|k| lit(&at(&c, k))["C1"]), [0.0, 1.0, 0.5]);
    let has = BTreeSet::from(["D1".to_string(), "D2".to_string()]);
    let l = lamps(&json!({"lamps": [{"part": "D1", "amps": 0.01, "source": "a datasheet"}]}), &["D1".into(), "D2".into(), "D3".into()], &has).unwrap();
    assert_eq!(l, [json!({"ref": "D1", "amps": 0.01, "source": "a datasheet"}), json!({"ref": "D2", "amps": LAMP_A})], "one without a model has no light");
    assert!(lamps(&json!({"lamps": [{"part": "D1", "amps": 0.01}]}), &[], &has).is_err(), "no source");
    let shines = |nm: f64| lamps(&json!({"lamps": [{"part": "D1", "amps": 0.02, "mcd": 720, "deg": 20, "nm": nm, "source": "a datasheet"}]}), &[], &has);
    assert_eq!((&shines(590.0).unwrap()[0]["mcd"], &shines(590.0).unwrap()[0]["nm"]), (&json!(720.0), &json!(590.0)));
    assert!(shines(59.0).unwrap_err().contains("nm"));
    assert!(lamps(&json!({"lamps": [{"part": "D9", "amps": 0.01, "source": "x"}]}), &[], &has).unwrap_err().contains("no model"));
}
#[test] fn cases_run_plays_the_volts_over_the_copper() {
    let (b, c) = (shared::board(), ran());
    let f = film(&b, &c, Kind::Voltage).unwrap();
    let (nx, ny, p) = (f["nx"].as_u64().unwrap() as usize, f["ny"].as_u64().unwrap() as usize, f["pitch"].as_f64().unwrap());
    assert_eq!(f["frames"].as_array().unwrap().len(), 3);
    let all: Vec<Vec<u8>> = (0..3).map(|k| cells(&f, k)).collect();
    assert!(all.iter().all(|c| c.len() == nx * ny * 2 && c[nx * ny..].iter().all(|v| *v == 0)), "nothing on the back");
    let on = |k: usize, x: f64, y: f64| all[k][((y - f["y0"].as_f64().unwrap()) / p) as usize * nx + ((x - f["x0"].as_f64().unwrap()) / p) as usize];
    // IN runs along y = 0 from 0 to 10: dark, then the top of the scale, then half of it; between the tracks there is nothing
    assert_eq!([0, 1, 2].map(|k| on(k, 5.0, 0.0)), [1, 64, 33]);
    assert_eq!((on(1, 5.0, 3.0), on(1, 10.0, 9.0)), (0, 1), "and ground stays at the foot");
    assert_eq!((&f["lights"]["C1"], &f["still"], &f["parts"]["R1"]), (&json!([0.0, 1.0, 0.5]), &json!(["U9"]), &json!([0.0, 0.5, 0.25])));
    assert!(f["marks"].as_array().unwrap().iter().any(|m| m["pad"] == "R1" && m["over"] == 0.5), "its worst instant is judged");
    assert!(film(&b, &at(&c, 0), Kind::Voltage).unwrap_err().contains("steady"));
}

#[test] fn a_worked_circuits_ground_keeps_the_boards_own_colour() {
    let (b, mut c) = (shared::board(), at(&ran(), 1));
    c["live"] = json!({"nets": [["IN", 0], ["OUT", 1], ["GND", null]]});
    let painted = |c: &Value| {
        let f = live(&b, c, &cases::solve(&b, c)).unwrap();
        let names: Vec<String> = serde_json::from_value(f["nets"].clone()).unwrap();
        let seen: BTreeSet<u8> = cells(&f, 0).into_iter().collect();
        names.iter().enumerate().filter(|(i, _)| seen.contains(&(*i as u8 + 1))).map(|(_, n)| n.clone()).collect::<Vec<_>>()
    };
    assert_eq!(painted(&c), ["IN", "OUT"]);
    // so the picture is the same when its copper was never worked out
    assert_eq!(live(&b, &c, &cases::solve_but(&b, &c, &ground(&c))).unwrap(), live(&b, &c, &cases::solve(&b, &c)).unwrap());
    // (a circuit kept without that word is painted whole)
    c["live"] = Value::Null;
    assert_eq!(painted(&c), ["GND", "IN", "OUT"]);
}

#[test] fn a_part_that_turns_on_and_off_warms_by_its_mean() {
    // (half the time at 2 W, points where they fall)
    assert!((mean(&[0.0, 0.1, 0.5, 0.5, 1.0], &[2.0, 2.0, 2.0, 0.0, 0.0]) - 1.0).abs() < 1e-9);
    assert_eq!((mean(&[0.0], &[3.0]), mean(&[], &[])), (3.0, 0.0));
    let case = json!({"nets": {"A": 5.0, "G": 0.0}, "pads": [["R1.1", "A", 1.0], ["R1.2", "G", -1.0]], "run": {"at": [0.0, 1.0], "watts": {"R1": 0.5}, "nets": {"A": [5.0, -70.0], "G": [0.0, 0.0]}}});
    assert_eq!(cases::heat(&case, &cases::Solved::default()).0, vec![("R1".to_string(), 0.5)]);
    // a hand meets the most it comes to, not what it is at the instant shown
    let t = cases::touch(&case, json!({}), &json!({"parts": {"R1": [30.0]}}));
    assert_eq!((t["marks"][0]["touch"].as_str(), t["marks"][0]["volts_at"].as_f64()), (Some("volts"), Some(70.0)));
}

#[test] fn copper_solved_once_and_added_up_is_what_each_instant_solved_by_itself_is() {
    let (b, c) = (shared::board(), ran());
    let states = [at(&c, 1), at(&c, 2)];
    let peak = |f: &[&super::super::copper::Field], kind| map::draw_circuit(f, kind, Range::of(f.iter().copied()))["peak"].as_f64().unwrap();
    for (state, sum) in states.iter().zip(cases::solve_run(&b, &states)) {
        let alone = cases::solve(&b, state);
        for kind in Kind::ALL {
            let (a, z) = (peak(&alone.fields().collect::<Vec<_>>(), kind), peak(&sum.iter().collect::<Vec<_>>(), kind));
            assert!((a - z).abs() < 0.02 * a, "{} {a} {z}", kind.name());
        }
    }
}
