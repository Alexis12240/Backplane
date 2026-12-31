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
    assert_eq!(told(&case, 4, &json!({"error": "x"}))["error"], "x");
}
