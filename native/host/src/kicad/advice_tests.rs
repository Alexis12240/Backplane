use super::*;

fn case(name: &str, base: bool, limits: Value, parts: Value) -> Value { json!({"case": name, "base": base, "stale": false, "limits": limits, "parts": parts, "copper_over": 0}) }
fn board() -> Pcb { super::super::formal::extract::pcb(b"(kicad_pcb (version 20240108) (general (thickness 1.6)) (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal)) (net 0 \"\") (net 1 \"P\") (segment (start 10 10) (end 20 10) (width 0.25) (layer \"F.Cu\") (net 1) (uuid \"a\")) (via (at 20 10) (size 0.6) (drill 0.3) (layers \"F.Cu\" \"B.Cu\") (net 1) (uuid \"b\")))").unwrap() }

#[test] fn advice_a_fuse_carries_every_day_and_opens_on_the_fault() {
    // 0.325 A is three quarters of 0.43: the next rating is 0.5 A, and it opens within two minutes at 1 A
    assert_eq!((fuse(0.325, 2.1), fuse(0.325, 0.9), fuse(0.375, 1.0), fuse(9.0, 100.0)), (Some(0.5), None, Some(0.5), None));
    let p = |a: f64| json!([{"ref": "U3", "amps": a, "watts": 2.0}, {"ref": "P1", "amps": a, "watts": -4.0}]);
    let base = case("Well", true, json!([]), p(0.325));
    let shorted = |a: f64| case("C1 shorted", false, json!([{"what": "D1", "unit": "A", "value": a, "most": 1, "over": true}]), p(a));
    let v = stop(&shorted(2.137), Some(&base)).unwrap();
    assert_eq!((s(&v, "ref"), s(&v, "say")), ("P1", "In «C1 shorted», 2.1 A flow and go past the limit of D1"));
    assert_eq!(s(&v, "do"), "Put a fuse of 0.5 A after P1: it carries the 0.33 A of every day, and this fault is 4.3 times its rating");
    assert!(s(&stop(&shorted(0.9), Some(&base)).unwrap(), "do").starts_with("Limit the current that P1 gives"));
    assert!(stop(&base, Some(&base)).is_none() && stop(&case("x", false, json!([]), p(3.0)), Some(&base)).is_none(), "nothing past its limit");
    // one is there already
    let mut fused = shorted(2.0); fused["parts"].as_array_mut().unwrap().push(json!({"ref": "F1", "amps": 2.0, "watts": 0.1}));
    assert!(stop(&fused, Some(&base)).is_none());
}
#[test] fn advice_copper_is_widened_until_it_stands_what_it_carries() {
    let b = board();
    let what = |k: usize| b.what.iter().find(|w| w.0.0 == k).unwrap().1.clone();
    let v = wide(&b, "P", &json!({"what": what(0), "amps": 2.0, "limit_amps": 0.8})).unwrap();
    assert_eq!((s(&v, "say"), &v["at"]), ("P carries 2 A in a track of 0.25 mm on F.Cu, which stands 0.8 A", &json!([15.0, 10.0])));
    // IPC-2221 gives about 0.8 mm for 2 A in 1 oz at 10 °C over the air
    let w: f64 = s(&v, "do").split(' ').nth(3).unwrap().parse().unwrap();
    assert!((0.7..1.1).contains(&w), "{w}");
    assert_eq!(s(&wide(&b, "P", &json!({"what": what(1), "amps": 2.0, "limit_amps": 0.8})).unwrap(), "do"), "Put 3 vias side by side there");
    assert!(wide(&b, "P", &json!({"what": what(0), "amps": 0.5, "limit_amps": 0.8})).is_none());
}
#[test] fn advice_says_the_worst_first_and_each_once() {
    let volts = |c: &str| case(c, false, json!([{"what": "C2", "unit": "V", "value": 12.0, "least": 0, "most": 10, "source": "sheet", "over": true}]), json!([]));
    let base = json!({"case": "Well", "base": true, "stale": false, "nets": [{"net": "P", "volts": 5}]});
    let net = json!({"net": "P", "status": "computed", "over": 0, "drop_mv": 500.0, "worst": "U1.1"});
    let v = rows(&board(), &[net], &[base, volts("a"), volts("b")], vec![]);
    let r = v["rows"].as_array().unwrap();
    assert_eq!(r.iter().map(|r| s(r, "id")).collect::<Vec<_>>(), ["rate:C2:V", "lost:P"]);
    assert_eq!((s(&r[0], "do"), s(&r[1], "say"), s(&r[1], "do")), ("Use one for 15 V or more", "P loses 0.5 V of its 5 V on the way to U1.1", "Make its tracks about 2 times as wide, or bring the supply nearer"));
    // the numbers of an older schematic say nothing
    let mut old = volts("a"); old["stale"] = json!(true);
    assert!(rows(&board(), &[], &[old], vec![])["rows"].as_array().unwrap().is_empty());
}
