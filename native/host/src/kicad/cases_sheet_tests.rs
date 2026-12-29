use super::*;

/// Parts of two pins, 1 at the place given and 2 five millimetres under it; `#` ones are power symbols of one pin, named by their value.
fn sheet(parts: &[(&str, &str, f64, f64)], wires: &[[f64; 4]], more: &str) -> Sheet {
    let lib = "(lib_symbols (symbol \"T\" (symbol \"T_1_1\" (pin passive line (at 0 0 0) (length 0) (name \"~\") (number \"1\")) (pin passive line (at 0 -5 0) (length 0) (name \"~\") (number \"2\")))) (symbol \"PWR\" (power) (symbol \"PWR_1_1\" (pin power_in line (at 0 0 0) (length 0) (name \"~\") (number \"1\")))))";
    let parts: String = parts.iter().enumerate().map(|(i, (r, v, x, y))| format!("(symbol (lib_id \"{}\") (at {x} {y} 0) (unit 1) (uuid \"s{i}\") (property \"Reference\" \"{r}\" (at 0 0 0)) (property \"Value\" \"{v}\" (at 0 0 0)))", if r.starts_with('#') { "PWR" } else { "T" })).collect();
    let wires: String = wires.iter().enumerate().map(|(i, w)| format!("(wire (pts (xy {} {}) (xy {} {})) (uuid \"w{i}\"))", w[0], w[1], w[2], w[3])).collect();
    read("/p/x.kicad_sch".into(), format!("(kicad_sch (version 1) {lib} {parts} {wires} {more})").as_bytes(), "/").unwrap()
}
fn case(nets: Value, pads: Value) -> Value { json!({"case": "x", "fault": ["C1"], "limits": [], "nets": nets, "pads": pads}) }
/// The amps along the wire from one place to another.
fn through(s: &Sheet, c: &Value, a: P, b: P) -> Option<f64> {
    let by = amps(c);
    s.nets.iter().find_map(|n| {
        let f = flow(n, &by)?;
        let i = n.wires.iter().position(|w| (w.2, w.3) == (a, b) || (w.2, w.3) == (b, a))?;
        Some(f.wires?[i] * if n.wires[i].2 == a { 1.0 } else { -1.0 })
    })
}

#[test] fn sheet_wires_carry_what_the_pins_past_them_take() {
    // J1.1 feeds R1.1 at the end of the wire and C1.1 on a branch half way
    let s = sheet(&[("J1", "", 0.0, 0.0), ("R1", "", 20.0, 0.0), ("C1", "", 10.0, 5.0)], &[[0.0, 0.0, 20.0, 0.0], [10.0, 0.0, 10.0, 5.0]], "(junction (at 10 0) (uuid \"j\"))");
    let c = case(json!({"IN": 12.0}), json!([["J1.1", "IN", -3.0], ["R1.1", "IN", 1.0], ["C1.1", "IN", 0.0], ["C1.1", "IN", 2.0]]));
    for (a, b, i) in [([0.0, 0.0], [10.0, 0.0], 3.0), ([10.0, 0.0], [20.0, 0.0], 1.0), ([10.0, 0.0], [10.0, 5.0], 2.0)] {
        let got = through(&s, &c, a, b).unwrap(); assert!((got - i).abs() < 1e-5, "{a:?} to {b:?}: {got}, not {i}");
    }
}
#[test] fn sheet_a_net_goes_on_by_its_name_and_a_power_symbol() {
    // two pieces of VCC with no wire between them, and one of ground whose other pins are on another sheet
    let s = sheet(&[("U1", "", 0.0, 0.0), ("#PWR1", "VCC", 5.0, 0.0), ("R1", "", 40.0, 0.0), ("#PWR2", "VCC", 45.0, 0.0), ("#PWR3", "GND", 0.0, 9.0)], &[[0.0, 0.0, 5.0, 0.0], [45.0, 0.0, 40.0, 0.0], [0.0, 5.0, 0.0, 9.0]], "");
    let c = case(json!({"VCC": 5.0, "GND": 0.0}), json!([["U1.1", "VCC", -0.5], ["R1.1", "VCC", 0.5], ["U1.2", "GND", -0.2]]));
    assert!((through(&s, &c, [0.0, 0.0], [5.0, 0.0]).unwrap() - 0.5).abs() < 1e-5);
    assert!((through(&s, &c, [45.0, 0.0], [40.0, 0.0]).unwrap() - 0.5).abs() < 1e-5);
    assert!((through(&s, &c, [0.0, 5.0], [0.0, 9.0]).unwrap() - 0.2).abs() < 1e-5, "out by the ground symbol");
}
#[test] fn sheet_a_named_net_is_marked_where_its_pins_are() {
    // GND three times: at two simulated pins, and by a part that has no model
    let s = [sheet(&[("U1", "", 0.0, 0.0), ("#PWR1", "GND", 0.0, 9.0), ("C1", "", 30.0, 0.0), ("#PWR2", "GND", 30.0, 5.0), ("X1", "", 60.0, 0.0), ("#PWR3", "GND", 60.0, 9.0)], &[[0.0, 5.0, 0.0, 9.0], [60.0, 5.0, 60.0, 9.0]], "")];
    let c = case(json!({"GND": 0.0}), json!([["U1.2", "GND", -1.0], ["C1.2", "GND", 1.0]]));
    let count = |k| draw(&s, &[&c], "x", k)[0]["layers"][0]["steps"].as_array().unwrap().iter().flat_map(|s| s[1].as_array().unwrap().clone()).filter(|r| r[0].as_i64().unwrap() > 50_000).count();
    assert_eq!((count(Kind::Voltage), count(Kind::Current)), (1, 0), "its volts are those of all of the net, its amps are not known at X1");
    let v = &draw(&s, &[&c], "x", Kind::Current)[0];
    assert!(v["layers"][0]["steps"].as_array().unwrap().iter().flat_map(|s| s[1].as_array().unwrap()).any(|r| (r[0].as_i64().unwrap() - 30_000).abs() < 1_000), "a dot at C1, not only where the name is first");
}
#[test] fn sheet_currents_that_nothing_accounts_for_are_not_drawn() {
    let s = sheet(&[("J1", "", 0.0, 0.0), ("R1", "", 20.0, 0.0)], &[[0.0, 0.0, 20.0, 0.0]], "");
    let c = case(json!({"IN": 12.0}), json!([["J1.1", "IN", -3.0], ["R1.1", "IN", 1.0]]));
    assert_eq!(through(&s, &c, [0.0, 0.0], [20.0, 0.0]), None, "2 A leave the net nowhere");
    // its volts are known all the same
    assert_eq!(draw(&[s], &[&c], "x", Kind::Voltage)[0]["layers"][0]["steps"].as_array().unwrap().len(), 1);
    // and pins that the board has on two nets are not one wire's
    let s = sheet(&[("J1", "", 0.0, 0.0), ("R1", "", 20.0, 0.0)], &[[0.0, 0.0, 20.0, 0.0]], "");
    assert!(draw(&[s], &[&case(json!({"A": 1.0, "B": 2.0}), json!([["J1.1", "A", 0.0], ["R1.1", "B", 0.0]]))], "x", Kind::Voltage).is_empty());
}
#[test] fn sheet_a_map_has_the_wires_an_arrow_and_the_marks() {
    let s = [sheet(&[("J1", "", 0.0, 0.0), ("C1", "", 20.0, 0.0)], &[[20.0, 0.0, 0.0, 0.0]], "")];
    let c = case(json!({"IN": 12.0}), json!([["J1.1", "IN", -3.0], ["C1.1", "IN", 3.0]]));
    let v = &draw(&s, &[&c], "x", Kind::Current)[0];
    assert_eq!((&v["sheet"], &v["unit"], &v["peak"]), (&json!("/p/x.kicad_sch"), &json!("A"), &json!(3.0)));
    let rings: Vec<&Value> = v["layers"][0]["steps"].as_array().unwrap().iter().flat_map(|s| s[1].as_array().unwrap()).collect();
    assert!(rings.contains(&&json!([11400, 0, 8600, 1200, 8600, -1200])), "the arrow points from J1 to C1, whichever way the wire was drawn: {rings:?}");
    assert_eq!((&v["marks"][0]["pad"], &v["marks"][0]["fault"], &v["marks"][0]["at"]), (&json!("C1"), &json!(true), &json!([20000, 0])));
    assert_eq!((&v["marks"][1]["at"], &v["marks"][1]["amps"], &v["marks"][1]["volts"]), (&json!([10000, 0]), &json!(3.0), &json!(12.0)), "over the middle of the wire");
}
