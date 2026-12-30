use super::*;
use super::super::formal::extract;

/// J1.1 to R1.1 on IN, R1.2 to C1.1 on OUT, C1.2 back to J1.2 on GND: 10 mm tracks, 1 mm wide.
pub(in super::super) fn board() -> Pcb {
    let part = |r: &str, x: f64, nets: [&str; 2]| format!("(footprint \"x\" (layer \"F.Cu\") (at {x} 0) (property \"Reference\" \"{r}\") (pad \"1\" smd rect (at 0 0) (size 0.4 0.4) (layers \"F.Cu\") (net \"{}\")) (pad \"2\" smd rect (at 0 5) (size 0.4 0.4) (layers \"F.Cu\") (net \"{}\")))", nets[0], nets[1]);
    let track = |a: (f64, f64), b: (f64, f64), n: &str| format!("(segment (start {} {}) (end {} {}) (width 1) (layer \"F.Cu\") (net \"{n}\"))", a.0, a.1, b.0, b.1);
    let text = format!("(kicad_pcb (general (thickness 1.6)) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal)) (setup (stackup (layer \"F.Cu\" (type \"copper\") (thickness 0.035)) (layer \"dielectric 1\" (type \"core\") (thickness 1.51)) (layer \"B.Cu\" (type \"copper\") (thickness 0.035)))) {} {} {} {} {} {} {})",
        part("J1", 0.0, ["IN", "GND"]), part("R1", 10.0, ["IN", "OUT"]), part("C1", 20.0, ["OUT", "GND"]),
        track((0.0, 0.0), (10.0, 0.0), "IN"), track((10.0, 5.0), (20.0, 0.0), "OUT"), track((0.0, 5.0), (0.0, 9.0), "GND"), track((0.0, 9.0), (20.0, 9.0), "GND") + &track((20.0, 9.0), (20.0, 5.0), "GND"));
    extract::pcb(text.as_bytes()).unwrap()
}
/// 10 V into R1 = 10 ohm; `amps` of it through C1, which a fault shorts.
fn case(name: &str, amps: f64, fault: &[&str]) -> Value {
    let nets = BTreeMap::from([("IN".to_string(), 10.0), ("OUT".to_string(), 10.0 - 10.0 * amps), ("GND".to_string(), 0.0)]);
    let p = |a: &str, n: &str, i: f64| (a.to_string(), n.to_string(), i);
    let pads = [p("R1.1", "IN", amps), p("R1.2", "OUT", -amps), p("C1.1", "OUT", 0.0), p("C1.2", "GND", 0.0), p("J1.1", "IN", -amps), p("J1.2", "GND", amps), p("C1.1", "OUT", amps), p("C1.2", "GND", -amps)];
    balanced(&pads).unwrap();
    let op = json!({"case": name, "fault": fault, "limits": [{"part": "R1", "watts": 1.0, "source": "a datasheet, rev A"}, {"pad": "C1.1", "to": "C1.2", "volts": [-1.0, 16.0], "source": "a datasheet, rev B"}, {"part": "J1", "amps": 3, "source": "a drawing"}]});
    kept(&op, limits(&op).unwrap(), &nets, &pads)
}

#[test] fn cases_a_limit_needs_the_source_it_was_read_in() {
    assert!(limits(&json!({"limits": [{"part": "D1", "amps": 1.0}]})).unwrap_err().contains("no source"));
    assert!(limits(&json!({"limits": [{"part": "D1", "source": "x"}]})).unwrap_err().contains("a limit is"));
    assert!(limits(&json!({"limits": [{"pad": "C1.1", "volts": 16, "source": "x"}]})).is_err());
    assert_eq!(limits(&json!({})).unwrap().len(), 0);
}
#[test] fn cases_currents_that_do_not_add_up_are_named() {
    let p = |a: &str, n: &str, i: f64| (a.to_string(), n.to_string(), i);
    let e = balanced(&[p("R1.1", "IN", 0.5), p("D1.1", "IN", 0.0), p("R1.2", "GND", -0.5), p("J1.2", "GND", 0.5)]).unwrap_err();
    assert!(e.contains("IN (0.5 A)") && !e.contains("GND") && e.contains("`at`"), "{e}");
}
#[test] fn cases_the_directives_devices_are_placed_on_pads() {
    let b = board();
    let at = placed(&json!({"at": {"vin": ["J1.1", "J1.2"]}}), &b).unwrap();
    assert_eq!(at, [("vin".to_string(), [("J1.1".into(), "IN".into()), ("J1.2".into(), "GND".into())])]);
    assert!(placed(&json!({"at": {"vin": ["J1.1", "J9.2"]}}), &b).unwrap_err().contains("no pad J9.2"));
    assert!(placed(&json!({"at": {"vin": "J1"}}), &b).is_err());
    assert_eq!(pads_of(&b, &BTreeSet::from(["C1".to_string()])), [("C1.1".to_string(), "OUT".to_string()), ("C1.2".into(), "GND".into())]);
}
#[test] fn cases_a_fault_stands_beside_the_circuit_as_it_should_be() {
    let b = board();
    let (well, short) = (case("Healthy", 0.0, &[]), case("C1 shorted", 1.0, &["C1"]));
    let row = |c: &Value| row(c, &solve(&b, c), Some(&well), false);
    let (w, f) = (row(&well), row(&short));
    assert_eq!((&w["base"], &w["past"], &w["tone"], &w["copper"]), (&json!(true), &json!(0), &json!(""), &Value::Null));
    assert!(w["nets"].as_array().unwrap().iter().all(|n| n["was"].is_null()));
    let out = f["nets"].as_array().unwrap().iter().find(|n| n["net"] == "OUT").unwrap();
    assert_eq!((&out["volts"], &out["was"]), (&json!(0.0), &json!(10.0)));
    assert_eq!(f["parts"][0], json!({"ref": "R1", "amps": 1.0, "watts": 10.0, "was_amps": 0.0, "was_watts": 0.0}), "the most power first");
    let over: Vec<_> = f["limits"].as_array().unwrap().iter().filter(|l| l["over"] == true).collect();
    assert_eq!((over.len(), &over[0]["what"], &over[0]["value"], &over[0]["source"]), (1, &json!("R1"), &json!(10.0), &json!("a datasheet, rev A")));
    assert_eq!((&f["past"], &f["tone"], &f["copper_over"], &f["left_out"]), (&json!(1), &json!("bad"), &json!(0), &json!([])));
    assert_eq!(f["copper"]["amps"], 1.0);
}
#[test] fn cases_the_heat_is_what_the_parts_take_and_the_copper_loses() {
    let (b, short) = (board(), case("C1 shorted", 1.0, &["C1"]));
    let (parts, copper) = heat(&short, &solve(&b, &short));
    assert_eq!(parts, [("R1".to_string(), 10.0)], "the source gives power, and the short has no volts across it");
    // 1 A along 10, 11.2 and 4 + 20 + 4 mm of 1 mm wide copper: some 0.5 milliohm for each square
    let lost: f64 = copper.iter().map(|s| s.watts).sum();
    assert!((0.015..0.03).contains(&lost), "{lost}");
}
#[test] fn cases_the_simulators_rounding_is_nothing() {
    let k = kept(&json!({"case": "x"}), vec![], &BTreeMap::from([("OUT".to_string(), 7.6e-22)]), &[("D1.1".into(), "OUT".into(), -3.3e-24)]);
    assert_eq!((&k["nets"]["OUT"], &k["pads"][0][2]), (&json!(0.0), &json!(0.0)));
}
#[test] fn cases_a_net_that_floats_behind_a_blocking_part_is_told() {
    let nets = BTreeMap::from([("A".to_string(), -12.0), ("K".to_string(), -12.0), ("VCC".to_string(), 0.0)]);
    let pads = |i: f64| [("D1.2".to_string(), "A".to_string(), -i), ("D1.1".into(), "K".into(), i), ("C2.1".into(), "K".into(), -i), ("U3.3".into(), "VCC".into(), 0.0)];
    let held = BTreeSet::from(["A".to_string()]);
    assert_eq!(floating(&nets, &pads(3e-24), &held), ["K (-12 V)"]);
    assert!(floating(&nets, &pads(1e-6), &held).is_empty());
}
#[test] fn cases_reversed_volts_go_past_the_least() {
    let mut c = case("Reversed", 0.0, &["J1"]);
    c["nets"]["OUT"] = json!(-12.0);
    let l = judged(&c).into_iter().find(|l| l["what"] == "C1").unwrap();
    assert_eq!((&l["value"], &l["over"], &l["least"]), (&json!(-12.0), &json!(true), &json!(-1.0)));
}
#[test] fn cases_share_their_colours() {
    let b = board();
    let (well, short) = (case("Healthy", 0.0, &[]), case("C1 shorted", 1.0, &["C1"]));
    let all = [(&well, Arc::new(solve(&b, &well))), (&short, Arc::new(solve(&b, &short)))];
    let at = |n: &str, k: Kind| draw(&all, n, k).unwrap();
    for k in Kind::ALL { assert_eq!((&at("Healthy", k)["steps"], &at("Healthy", k)["ticks"]), (&at("C1 shorted", k)["steps"], &at("C1 shorted", k)["ticks"])) }
    let used = |v: &Value| v["layers"][0]["steps"].as_array().unwrap().iter().map(|s| s[0].as_u64().unwrap()).collect::<Vec<_>>();
    assert_eq!(used(&at("Healthy", Kind::Voltage)), [0, 63], "ground, and what the supply holds up");
    assert!(used(&at("C1 shorted", Kind::Voltage)).starts_with(&[0]));
    assert_eq!(used(&at("Healthy", Kind::Current)), [0], "nothing flows, and all of the copper is there");
    let m = at("C1 shorted", Kind::Voltage);
    assert_eq!((&m["marks"][0]["pad"], &m["marks"][0]["fault"]), (&json!("C1"), &json!(true)));
    assert_eq!((&m["marks"][1]["pad"], &m["marks"][1]["over"], &m["marks"][1]["limit"], &m["marks"][1]["unit"]), (&json!("R1"), &json!(10.0), &json!(1.0), &json!("W")));
    let named: Vec<_> = m["marks"].as_array().unwrap()[2..].iter().map(|m| (m["pad"].as_str().unwrap().to_string(), m["volts"].as_f64().unwrap())).collect();
    assert_eq!(named, [("GND".to_string(), 0.0), ("IN".into(), 10.0), ("OUT".into(), 0.0)]);
    assert!(draw(&all, "None such", Kind::Voltage).is_none());
}
#[test] fn cases_a_fault_is_told_a_step_at_a_time() {
    let b = board();
    let (well, short) = (case("Healthy", 0.0, &[]), case("C1 shorted", 1.0, &["C1"]));
    let mut r = row(&short, &solve(&b, &short), Some(&well), false);
    assert_eq!(steps(&row(&well, &solve(&b, &well), Some(&well), false), Some("Healthy")), json!([]), "nothing fails in it");
    assert_eq!(steps(&r, None), json!([]), "there is nothing to compare it with");
    let ids = |v: &Value| v.as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    let s = steps(&r, Some("Healthy"));
    assert_eq!(ids(&s), ["before", "fault", "current", "past"]);
    assert_eq!((&s[0]["case"], &s[1]["case"], &s[2]["kind"]), (&json!("Healthy"), &json!("C1 shorted"), &json!("current")));
    assert_eq!(s[1]["told"], json!([{"what": "OUT", "unit": "V", "was": 10.0, "value": 0.0}]), "the nets that did not move are left out");
    assert_eq!(s[2]["told"][0]["value"], 1.0);
    assert_eq!((s[3]["told"].as_array().unwrap().len(), &s[3]["told"][0]["source"]), (1, &json!("a datasheet, rev A")));
    r["film"] = json!(true);
    assert_eq!(ids(&steps(&r, Some("Healthy")))[4..], ["heat", "touch"]);
}
#[test] fn cases_a_part_nobody_simulated_is_not_called_safe() {
    let c = case("Healthy", 0.0, &[]);
    let film = json!({"parts": {"R1": [25.0, 30.0], "C1": [25.0, 40.0], "U9": [25.0, 26.0], "U8": [25.0, 70.0]}, "bodies": {"C1": {"t": [[25, 25], [40, 57.5]]}}});
    let t = touch(&c, json!({"marks": [], "lights": {}}), &film);
    let say = t["marks"].as_array().unwrap().iter().map(|m| (m["pad"].as_str().unwrap(), m["touch"].as_str().unwrap())).collect::<Vec<_>>();
    assert_eq!(say, [("U8", "hot"), ("C1", "hot"), ("R1", "ok"), ("U9", "unknown")], "the hottest of its body counts, and heat from a neighbour burns too");
    assert_eq!((&t["marks"][1]["c"], &t["marks"][2]["volts_at"], &t["lights"]), (&json!(57.5), &json!(10.0), &Value::Null));
    // where the solder melts the film ends, and what was cool then is not what it comes to
    let mut film = film; film["events"] = json!([{"kind": "melts", "ref": "U8"}]);
    let t = touch(&c, json!({"marks": [], "lights": {}}), &film);
    assert!(t["marks"].as_array().unwrap().iter().all(|m| m["more"] == true && m["touch"] != "ok"));
    assert_eq!((&t["touch"]["melts"], &t["marks"][0]["touch"]), (&json!(true), &json!("hot")));
}

#[test]
fn cases_a_connector_passes_its_power_on() {
    let case = json!({"case": "on", "nets": {"A": 5.0, "G": 0.0}, "pads": [["R1.1", "A", 0.1], ["R1.2", "G", -0.1], ["J3.1", "A", 0.6], ["J3.2", "G", -0.6], ["TB1.1", "A", 0.2], ["JP1.1", "A", 0.1]]});
    let mut hot: Vec<String> = heat(&case, &Solved::default()).0.into_iter().map(|p| p.0).collect(); hot.sort();
    assert_eq!(hot, ["JP1", "R1"], "a load off the board heats nothing on it");
}
