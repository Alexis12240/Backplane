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
