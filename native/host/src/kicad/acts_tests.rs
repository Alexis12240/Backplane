use super::*;
fn pins(n: &[&str]) -> Vec<String> { n.iter().map(|p| p.to_string()).collect() }
fn map(of: &[(&str, &str)]) -> BTreeMap<String, String> { of.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect() }

#[test]
fn ohms_as_people_write_them() {
    for (t, v) in [("4k7", 4700.0), ("10k", 1e4), ("2.2M", 2.2e6), ("100R", 100.0), ("150", 150.0), ("0R1", 0.1), ("2k Ω", 2000.0), ("2k/0.5W", 2000.0)] { assert_eq!(ohms(t), Some(v), "{t}") }
    for t in ["", "POT", "100n", "k", "0", "1.2k3"] { assert_eq!(ohms(t), None, "{t}") }
}

/// A four pin button: its pads are 1, 1, 2, 2, so two pins of a side are one, as they are inside it. One whose pins are not known is not guessed at.
#[test]
fn what_a_hand_does_to_each() {
    let of = |r: &str, sym: &str, foot: &str, v: &str, p: &[&str]| super::of(r, sym, foot, v, &pins(p));
    let does = |a: Option<Result<Act, String>>| a.unwrap().unwrap().does;
    assert_eq!(does(of("SW1", "Switch:SW_Push", "Button_Switch_THT:SW_PUSH_6mm_H5mm", "", &["1", "2"])), Does::Press);
    assert_eq!(does(of("S1", "mine:X", "Button_Switch_THT:SW_PUSH_6mm_H5mm", "", &["1", "2"])), Does::Press);
    assert_eq!(does(of("SW2", "Switch:SW_SPDT", "", "", &["1", "2", "3"])), Does::Throw);
    let rv = of("RV1", "Device:R_Potentiometer", "Potentiometer_THT:Potentiometer_Bourns_3339P_Vertical", "2k", &["1", "2", "3"]).unwrap().unwrap();
    assert_eq!((rv.does, rv.ohms, rv.rest), (Does::Turn, 2000.0, 0.5));
    assert!(of("SW3", "mine:SW_Odd", "x:SW_PUSH_12", "", &["1", "2", "3", "4"]).unwrap().is_err());
    assert!(of("RV2", "Device:R_Potentiometer", "", "trim", &["1", "2", "3"]).unwrap().is_err());
    assert!(of("R1", "Device:R", "Resistor_SMD:R_0603_1608Metric", "150", &["1", "2"]).is_none());
}

#[test]
fn a_pin_nobody_connected_joins_nothing() {
    let rv = super::of("RV1", "Device:R_Potentiometer", "", "2k", &pins(&["1", "2", "3"])).unwrap().unwrap();
    let w = wired(rv.clone(), &map(&[("RV1.2", "A"), ("RV1.3", "B")])).unwrap().unwrap();
    // the half that is left is the one that shrinks as it turns
    assert_eq!(w.contacts, vec![Contact { a: "2".into(), b: "3".into(), worked: false }]);
    assert_eq!(wired(rv, &map(&[("RV1.2", "A")])).unwrap(), None);
    let five = super::of("SW1", "Switch:SW_MEC_5G", "", "", &pins(&["1", "2", "3", "4"])).unwrap().unwrap();
    assert_eq!(wired(five.clone(), &map(&[("SW1.2", "A"), ("SW1.3", "B")])).unwrap().unwrap().contacts[0].a, "2");
    assert!(wired(five, &map(&[("SW1.1", "A"), ("SW1.2", "C"), ("SW1.3", "B")])).is_err());
}

/// KiCad's analysis is replaced, the supply goes through its plug, and each part has where it stands.
#[test]
fn the_netlist_that_is_worked() {
    let b = wired(super::of("SW1", "Switch:SW_Push", "", "", &pins(&["1", "2"])).unwrap().unwrap(), &map(&[("SW1.1", "A"), ("SW1.2", "B")])).unwrap().unwrap();
    let acts = [b, plug("J1", "V1")];
    let node = map(&[("SW1.1", "vin"), ("SW1.2", "led")]);
    let l = live(".title x\n.save all\n.probe alli\nR1 led a 150\n.subckt two a b\nV1 a b 1\n.ends\nV1 vin 0 dc 5\n.tran 1m 1\n+ 0 1m\n.model D D(Is=1)\n+ N=2\nRload vin 0 10\n.op\n.end\n", &acts, &node, &["Rload".into()], 0.01, 60.0);
    let all = l.join("\n");
    for has in ["V1 actp1 0 dc 5", "Sact1_p actp1 vin actl1 0 ACTPLUG", "Vactl0 actl0 0 dc 0 external", "Vact0_0 vin act0_0 dc 0", "Sact0_0 act0_0 led actl0 0 ACTON", "V1 a b 1", "+ N=2", "Vactd_Rload vin actd_Rload dc 0", "Rload actd_Rload 0 10", ".tran 0.01 60 0 0.01"] { assert!(all.contains(has), "{has}\n{all}") }
    for not in [".op", ".save", ".probe", "+ 0 1m"] { assert!(!l.iter().any(|x| x.starts_with(not) && !x.starts_with(".options")), "{not}\n{all}") }
    assert!(l.contains(&".options chgtol=1e-11".to_string()));
    assert_eq!(l.last().unwrap(), ".end");
    assert_eq!(still(&acts, &node), ["Vact0_0 vin act0_0 dc 0", "Ract0_0 act0_0 led 1e8", "Ractv0 led 0 1e7", "Ractv1 vin 0 1e7"]);
}

/// A model file is written into the netlist, and each part whose model has a `bp_` node answers with it. Every part of the skill's file does.
#[test]
fn what_the_parts_answer() {
    let lib = bp_bundled::BUNDLED_FILES.iter().find(|f| f.0.ends_with("answering.lib")).unwrap().1;
    let net = ".title x\n.include \"m.lib\"\n.include \"gone.lib\"\nXK1 a b c d 0 RELAY_G5LE_DC5\nX2 a 0 BUZZER_ABI009\nXM1 a 0 MOTOR_RE140RA\nXF1 a b FUSE_0451_500\nXU1 a b OTHER\nXU2 a 0 b REG_L7805\nXU3 a b c d e f g h OPAMP_LM358\nXU4 a b c d e f g h TIMER_NE555\n.end\n";
    let all = whole(net, |f| (f == "m.lib").then(|| lib.to_string()));
    assert!(all.contains(".include \"gone.lib\"") && !all.contains("m.lib") && !all.contains("Omron"), "{all}");
    let lines: Vec<String> = all.lines().map(String::from).collect();
    let got: Vec<String> = answers(&lines).into_iter().map(|a| format!("{} {} {}", a.0, a.1, a.2)).collect();
    assert_eq!(got, ["K1 arm xk1.bp_arm", "X2 tone x2.bp_tone", "M1 rpm xm1.bp_rpm", "F1 open xf1.bp_open", "U2 degc xu2.bp_degc", "U2 reg xu2.bp_reg", "U3A rail xu3.bp_rail_a", "U3B rail xu3.bp_rail_b", "U4 out xu4.bp_out"]);
}

#[test]
fn what_is_read_of_it() {
    let acts = [super::of("SW1", "Switch:SW_Push", "", "", &pins(&["1", "2"])).unwrap().unwrap()];
    let v = kept(".title\n.end", &acts, &map(&[("SW1.1", "VIN")]), &["Racth0 X 0 1g".into()], &[], &map(&[("/VIN", "/VIN"), ("GND", "0")]), &[("SW1.1".into(), "/VIN".into(), "Vact0_0".into(), 1.0), ("SW1.2".into(), "GND".into(), "Vact0_0".into(), -1.0)], &BTreeMap::new(), &BTreeMap::new());
    assert_eq!(v["read"], json!(["/vin", "vact0_0#branch"]));
    assert_eq!(v["nets"], json!([["/VIN", 0], ["GND", null]]));
    assert_eq!(v["pads"][1], json!(["SW1.2", "GND", 1, -1.0]));
    assert_eq!(v["lines"].as_array().unwrap().last().unwrap(), ".end");
    assert_eq!(node("Net-(D1-A)"), "Net-_D1-A_");
}

/// The diodes and transistors of a netlist, with what their models say; those inside a .subckt are its own.
#[test]
fn what_a_diode_and_a_transistor_do() {
    let lines: Vec<String> = [".model Z D( IS = 1n BV=4.875", "+ N=1)", ".model N NPN(Bf=100)", ".model P PNP(Bf=100)", ".model M VDMOS(Vto=2.035 Kp=1)", ".model PM PMOS(VTO=-1.5)", ".subckt S a b", "D9 a b Z", ".ends", "D1 A 0 Z", "Q1 c B 0 N", "QU2 c b VCC P", "M1 d g 0 M", "M2 d g s s PM w=1u", "D2 a b GONE"].map(String::from).to_vec();
    let got: Vec<_> = devices(&lines).into_iter().map(|d| (d.part, d.is, d.nodes.join(" "), d.k, d.sign)).collect();
    let want = [("D1", "diode", "a 0", 4.875, 1.0), ("Q1", "bjt", "c b 0", 0.0, 1.0), ("U2", "bjt", "c b vcc", 0.0, -1.0), ("M1", "fet", "d g 0", 2.035, 1.0), ("M2", "fet", "d g s", 1.5, -1.0)];
    assert_eq!(got, want.map(|(a, b, c, k, s)| (a.to_string(), b, c.to_string(), k, s)));
    assert_eq!((diode(0.7, 0.01, 0.0), diode(-5.0, 1e-9, 75.0), diode(-5.1, 0.005, 4.875), diode(-5.0, 9e-4, 40.0)), (1.0, 0.0, -1.0, 0.0));
    assert_eq!((transistor(true, 0.1, 0.75, 0.01, 0.0), transistor(true, 3.0, 0.7, 0.01, 0.0), transistor(false, 0.2, 5.0, 0.1, 2.0), transistor(false, 5.0, 2.5, 0.05, 2.0), transistor(false, 5.0, 0.0, 1e-9, 2.0)), (1.0, 0.5, 1.0, 0.5, 0.0));
    assert_eq!((number("4.7k"), number("1meg"), number("10.4n"), number("4.931e-13"), number("5mA"), number("x")), (Some(4700.0), Some(1e6), Some(10.4 * 1e-9), Some(4.931e-13), Some(0.005), None));
}

/// What a resistor and a capacitor bear by their size or by their own word, and what a capacitor's volts do to it.
#[test]
fn what_a_part_bears() {
    assert_eq!((bears("Resistor_SMD:R_0603_1608Metric", "10k"), bears("Resistor_THT:R_Axial_DIN0207_L6.3mm_D2.5mm_P7.62mm_Horizontal", "1R 2W"), bears("Resistor_THT:R_Array_SIP10", "1k")), ((0.125, false), (2.0, false), (0.0, false)));
    assert_eq!((bears("Capacitor_THT:CP_Radial_D5.0mm_P2.00mm", "10uF/16V"), bears("Capacitor_SMD:C_0603_1608Metric", "100n")), ((16.0, true), (0.0, false)));
    assert_eq!((charge(5.0, 16.0, true), charge(17.0, 16.0, true), charge(-5.0, 16.0, true), charge(-5.0, 0.0, false)), (0.0, 1.0, -1.0, 0.0));
    let lines = ["C1 /A 0 10u", "C2 /A 0 100n", ".subckt S a b", "C3 a b 1", ".ends", "C4 b a 470uF"].map(String::from);
    assert_eq!(capacitors(&lines), [("C1".to_string(), ["/a".to_string(), "0".into()], false), ("C4".into(), ["b".into(), "a".into()], true)]);
}
