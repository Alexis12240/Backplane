use super::*;

/// The plan's sweep (calor.csv): °C of the air, watts, K/W, °C at the junction.
const SWEEP: [(f64, f64, f64, f64); 27] = [
    (25., 0.15, 35., 30.25), (25., 0.15, 45., 31.75), (25., 0.15, 55., 33.25), (25., 0.8, 35., 53.), (25., 0.8, 45., 61.), (25., 0.8, 55., 69.), (25., 1.2, 35., 67.), (25., 1.2, 45., 79.), (25., 1.2, 55., 91.),
    (30., 0.15, 35., 35.25), (30., 0.15, 45., 36.75), (30., 0.15, 55., 38.25), (30., 0.8, 35., 58.), (30., 0.8, 45., 66.), (30., 0.8, 55., 74.), (30., 1.2, 35., 72.), (30., 1.2, 45., 84.), (30., 1.2, 55., 96.),
    (45., 0.15, 35., 50.25), (45., 0.15, 45., 51.75), (45., 0.15, 55., 53.25), (45., 0.8, 35., 73.), (45., 0.8, 45., 81.), (45., 0.8, 55., 89.), (45., 1.2, 35., 87.), (45., 1.2, 45., 99.), (45., 1.2, 55., 111.),
];
fn board() -> Pcb { extract::pcb(b"(kicad_pcb (general (thickness 1.6)) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal)) (footprint \"x\" (layer \"F.Cu\") (at 0 0) (property \"Reference\" \"U1\")))").unwrap() }
fn q(ta: f64, p: f64, r: f64) -> Value { json!({"ref": "U1", "ambient_c": ta, "watts": p, "rth_k_w": r}) }
fn said(a: &Value) -> Result<Value, String> { answer(&board(), &ask(a)?) }

#[test] fn heat_the_27_cases_of_the_plan() {
    for (ta, p, r, tj) in SWEEP {
        let v = said(&q(ta, p, r)).unwrap();
        assert_eq!((v["status"].as_str(), v["junction_c"].as_f64()), (Some("estimated"), Some(tj)), "{ta} °C, {p} W, {r} K/W");
    }
}
#[test] fn heat_names_what_is_missing_and_gives_no_temperature() {
    for gone in 1..8usize {
        let (mut a, mut want) = (q(30.0, 0.8, 45.0), vec![]);
        for (i, (id, arg, _)) in NEEDS.iter().enumerate() { if gone & (1 << i) != 0 { a.as_object_mut().unwrap().remove(*arg); want.push(*id) } }
        let v = said(&a).unwrap();
        assert_eq!(v["status"], "missing_data");
        assert_eq!(v["missing"].as_array().unwrap().iter().map(|m| m["id"].as_str().unwrap()).collect::<Vec<_>>(), want);
        for k in ["junction_c", "junction_range_c", "over_limit"] { assert!(v[k].is_null(), "{k} with {want:?} missing") }
    }
    assert_eq!(said(&q(30.0, 0.0, 45.0)).unwrap()["junction_c"], 30.0, "no watts is a number, not a gap");
}
#[test] fn heat_a_range_and_a_limit() {
    let mut a = q(30.0, 0.8, 45.0); a["rth_range"] = json!([35, 55]);
    let at = |a: &Value, l: f64| { let mut a = a.clone(); a["limit_c"] = json!(l); said(&a).unwrap()["over_limit"].as_str().unwrap().to_string() };
    let v = said(&a).unwrap();
    assert_eq!((&v["junction_range_c"], &v["over_limit"]), (&json!([58.0, 74.0]), &json!("unknown")));
    assert_eq!([74.0, 70.0, 66.0, 65.0].map(|l| at(&a, l)), ["no", "maybe", "maybe", "yes"]);
    assert_eq!(at(&q(30.0, 0.8, 45.0), 70.0), "no");
}
#[test] fn heat_without_a_range_says_what_half_as_much_again_would_be() {
    // the TLV755P in SOT-23-5 (its datasheet, 5.4): 100.8 K/W on TI's own board, 231.1 on the JEDEC one
    let mut a = q(30.0, 0.5, 100.8); a["limit_c"] = json!(100);
    let v = said(&a).unwrap();
    assert_eq!((&v["junction_c"], &v["over_limit"], &v["no_range"]["junction_c"], &v["no_range"]["over_limit"]), (&json!(80.4), &json!("no"), &json!(105.6), &json!(true)));
    a["rth_range"] = json!([100.8, 231.1]);
    let v = said(&a).unwrap();
    assert_eq!((&v["junction_range_c"][1], &v["over_limit"]), (&json!(145.55), &json!("maybe"))); assert!(v["no_range"].is_null());
}
#[test] fn heat_says_when_a_number_has_no_source() {
    let n = |v: Value| v["assumed"].as_array().unwrap().iter().filter(|s| s.as_str().unwrap().contains("source was not given")).count();
    let mut a = q(30.0, 0.8, 45.0); assert_eq!(n(said(&a).unwrap()), 2);
    a["watts_from"] = json!("measured"); a["rth_from"] = json!("datasheet"); assert_eq!(n(said(&a).unwrap()), 0);
}
#[test] fn heat_a_wrong_question_is_an_error() {
    let with = |k: &str, v: Value| { let mut a = q(30.0, 0.8, 45.0); a[k] = v; said(&a) };
    for (k, v) in [("ref", json!("U9")), ("ref", json!(" ")), ("watts", json!(-1)), ("watts", json!("0.8")), ("rth_k_w", json!(0)), ("ambient_c", json!(900)), ("limit_c", json!("x")), ("rth_range", json!([50, 60])), ("rth_range", json!([55, 35])), ("rth_range", json!([40])), ("rth_range", json!("40-50"))] {
        assert!(with(k, v.clone()).is_err(), "{k} = {v}");
    }
    assert!(said(&json!({"ref": "U1", "rth_range": [35, 55]})).is_err(), "a range alone");
}
#[test] fn heat_a_kept_question_is_one_the_tool_takes_again() {
    let full = json!({"ref": "U1", "ambient_c": 30.0, "watts": 0.8, "rth_k_w": 45.0, "limit_c": 125.0, "rth_range": [35.0, 55.0], "watts_from": "measured", "rth_from": "datasheet"});
    for a in [full, json!({"ref": "U1"}), json!({"ref": "U1", "watts": 0.0})] { let k = ask(&a).unwrap(); assert_eq!(kept(&k), a); assert_eq!(ask(&kept(&k)).unwrap(), k) }
    assert_eq!(ask(&json!({"ref": "U1", "watts_from": format!("a\n  b {}", "x".repeat(999))})).unwrap().watts_from.chars().count(), FROM_MAX);
}
