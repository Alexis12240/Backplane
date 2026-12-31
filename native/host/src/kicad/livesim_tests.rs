use super::*;

/// What the window is told: volts by net, amps by part, and a lamp's light by its mean since the picture before.
#[test]
fn a_picture_told() {
    let case = json!({"lamps": [{"ref": "D1", "amps": 0.02}], "live": {"nets": [["VIN", 0], ["GND", null]], "pads": [["D1.2", "VIN", 1, 1.0], ["D1.1", "GND", 1, -1.0]]}});
    let v = told(&case, 3, &json!({"t": 1.0, "pace": 1.0, "y": [5.0, 0.02], "mean": [5.0, 0.01]}));
    assert_eq!((&v["seq"], &v["nets"], &v["parts"], &v["lights"]), (&json!(3), &json!({"VIN": 5.0, "GND": 0.0}), &json!({"D1": 0.02}), &json!({"D1": 0.5})));
    let relay = json!({"live": {"nets": [], "pads": [], "answers": [["K1", "arm", 0], ["F1", "open", 1]]}});
    let v = told(&relay, 1, &json!({"y": [0.99, 1.0], "mean": [0.5, 0.5]}));
    assert_eq!((&v["answers"]["K1"], &v["lights"]), (&json!({"is": "arm", "at": 0.99}), &json!({"F1": -3.0, "K1": -1.0})));
    // a transistor that sinks 20 mA, its lamp, a diode in reverse and a regulator at its limit
    let q = json!({"lamps": [{"ref": "D1", "amps": 0.02}], "live": {"nets": [], "pads": [["Q1.3", "C", 2, 1.0], ["D1.2", "C", 2, 1.0]], "answers": [["Q1", "bjt", [0, 1, null], 0.0, 1.0], ["D1", "diode", [0, null], 0.0, 1.0], ["D2", "diode", [null, 1], 0.0, 1.0], ["U1", "reg", 3]]}});
    let v = told(&q, 1, &json!({"y": [0.1, 0.7, 0.02, 2.0], "mean": [0.1, 0.7, 0.02, 2.0]}));
    assert_eq!(v["answers"], json!({"Q1": {"is": "bjt", "at": 1.0, "volts": 0.1, "amps": 0.02}, "D2": {"is": "diode", "at": 0.0, "volts": 0.7, "amps": 0.0}, "U1": {"is": "reg", "at": 2.0}}));
    assert_eq!(v["lights"], json!({"Q1": -1.0, "D1": 1.0, "D2": 0.0, "U1": -2.0}));
    // a resistor with a watt on a quarter, a capacitor the wrong way round, a regulator's heat and the halves of an amplifier
    let r = json!({"live": {"nets": [["A", 0], ["GND", null]], "pads": [["R1.1", "A", 1, 1.0], ["R1.2", "GND", 1, -1.0], ["R2.1", "A", 1, 0.1]], "answers": [["R1", "load", null, 0.25], ["R2", "load", null, 0.25], ["C1", "charge", [null, 0], 16.0, true], ["U1", "degc", 2], ["U1", "reg", 3], ["U2A", "rail", 3], ["U2B", "rail", 4]]}});
    let v = told(&r, 1, &json!({"y": [5.0, 0.2, 96.0, 1.0, 0.0], "mean": [5.0, 0.2, 96.0, 1.0, 0.0]}));
    assert_eq!(v["answers"], json!({"R1": {"is": "load", "at": 1.0, "watts": 1.0, "most": 0.25}, "C1": {"is": "charge", "at": -1.0, "volts": 5.0, "most": 16.0}, "U1": {"is": "reg", "at": 1.0, "degc": 96.0}, "U2A": {"is": "rail", "at": 1.0}, "U2B": {"is": "rail", "at": 0.0}}));
    assert_eq!(v["lights"], json!({"R1": -2.0, "R2": 0.0, "C1": -2.0, "U1": -1.0, "U2": -1.0}));
    assert_eq!(told(&case, 4, &json!({"error": "x"}))["error"], "x");
}
