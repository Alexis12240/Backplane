use super::*;

/// PB5 driven, high for 256 rounds of a loop and low for 256: words of the program, as avr-as makes them.
const BLINK: [u16; 9] = [0x9A25, 0xE080, 0x9A2D, 0x958A, 0xF7F1, 0x982D, 0x958A, 0xF7F1, 0xCFF9];
fn hex_of(words: &[u16]) -> String {
    let b: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    let line: Vec<u8> = [b.len() as u8, 0, 0, 0].into_iter().chain(b).collect();
    let sum = line.iter().fold(0u8, |a, v| a.wrapping_add(*v)).wrapping_neg();
    format!(":{}{sum:02X}\n:00000001FF\n", line.iter().map(|v| format!("{v:02X}")).collect::<String>())
}
fn blink() -> BTreeMap<String, (Vec<u8>, f64)> { programs(&json!({"programs": {"U1": "a.hex"}}), |_| Ok(hex_of(&BLINK))).unwrap() }
/// A chip and a screen as KiCad writes them with an ammeter at each pin.
fn netlist() -> Vec<String> {
    let lib = include_str!("../../../../deploy/skills/kicad-sim/references/answering.lib");
    let pins = "PB0 PB1 PB2 PB3 PB4 PB5 PB6 PB7 PC0 PC1 PC2 PC3 PC4 PC5 PD0 PD1 PD2 PD3 PD4 PD5 PD6 PD7 VCC AVCC AREF VSS VSS2 RESET";
    assert!(lib.contains(&format!(".subckt MCU_ATMEGA328P {pins}\n")));
    let to: Vec<String> = pins.split(' ').map(|p| match p { "PB5" => "led".into(), "PC4" => "brk_U1_27".into(), "PC5" => "brk_U1_28".into(), "VCC" | "AVCC" => "v5".into(), "VSS" | "VSS2" => "GND".into(), p => format!("unconnected-_U1-{p}_") }).collect();
    lib.lines().map(String::from).chain([format!("XU1 {} MCU_ATMEGA328P", to.join(" ")), "XDS1 v5 GND brk_DS1_1 brk_DS1_2 SCREEN_SSD1306_3D".into()])
        .chain([("sda", "U1_27"), ("scl", "U1_28"), ("sda", "DS1_1"), ("scl", "DS1_2")].map(|(n, p)| format!("Vcase_{p} {n} brk_{p} dc 0"))).collect()
}

#[test]
fn a_program_is_named_by_its_part() {
    assert_eq!(blink()["U1"].1, 16e6);
    let of = |v: Value| programs(&json!({"programs": v}), |f| if f == "a.hex" { Ok(hex_of(&BLINK)) } else { Err(format!("no file {f}")) });
    assert_eq!(of(json!({"U1": {"file": "a.hex", "mhz": 8}})).unwrap()["U1"].1, 8e6);
    assert!(of(json!({"U1": {"file": "a.hex", "mhz": 200}})).unwrap_err().contains("mhz"));
    assert!(of(json!({"U1": "b.hex"})).unwrap_err().contains("b.hex"));
    assert!(of(json!({"U1": 3})).is_err() && of(json!("a.hex")).is_err());
    assert!(of(Value::Null).unwrap().is_empty());
}

#[test]
fn chips_are_found_with_their_sources_and_the_screen_on_their_bus() {
    let mut read = vec![];
    let (chips, drives) = found(&netlist(), &blink(), |n| { read.push(n); read.len() - 1 });
    assert_eq!(chips.len(), 2);
    let (u, ds) = if chips[0]["ref"] == "U1" { (&chips[0], &chips[1]) } else { (&chips[1], &chips[0]) };
    assert_eq!(ds["address"], 0x3d);
    assert_eq!(u["bus"], ds["bus"], "the same two nets, though each pin is behind its own ammeter");
    // (a pin on no net has no source, and ground is not read)
    assert_eq!(u["io"].as_array().unwrap().len(), 3);
    assert!(u["gnd"].is_null() && !u["vcc"].is_null());
    assert!(drives.iter().any(|d| d.ends_with("xu1.chip_pb5 0 dc 0 external")) && drives.iter().any(|d| d.contains("xds1.chip_on")));
    // without a program the chip is left as it is
    assert_eq!(found(&netlist(), &BTreeMap::new(), |_| 0).0.len(), 1);
}

#[test]
fn a_chip_moves_its_pins_on_time_and_stops_without_a_supply() {
    let mut read = vec![];
    let (chips, _) = found(&netlist(), &blink(), |n| { read.push(n); read.len() - 1 });
    let led = chips.iter().find(|c| c["ref"] == "U1").unwrap()["io"][0][3].as_u64().unwrap() as usize;
    let mut all = Chips::new(&json!(chips));
    let on: Vec<f64> = read.iter().map(|n| if n == "led" { 0.0 } else { 5.0 }).collect();
    let (mut t, mut edges, mut last) = (0.0, vec![], 0.0);
    while t < STARTS + 1e-3 {
        t += all.run(t, 1e-3, &on).max(1e-9);
        let v = all.drive(led, t + 1e-8);
        if v != last { edges.push((t, v)); last = v }
    }
    // nothing before it starts, and then a change each 256 rounds of three clocks and what stands round the loop
    assert!(edges[0].0 >= STARTS && edges.len() > 15, "{edges:?}");
    for w in edges[1..].windows(2) {
        assert!([2.0, 3.0].contains(&w[0].1) && w[0].1 != w[1].1);
        assert!((w[1].0 - w[0].0 - 769.0 / 16e6).abs() < 4.0 / 16e6, "{} s", w[1].0 - w[0].0);
    }
    assert_eq!(all.told()["U1"]["at"], 1);
    let off = vec![0.0; read.len()];
    all.run(t + 1e-3, 1e-3, &off);
    assert_eq!((all.drive(led, t + 2e-3), &all.told()["U1"]["at"], &all.told()["DS1"]["at"]), (0.0, &json!(0), &json!(0)));
}
