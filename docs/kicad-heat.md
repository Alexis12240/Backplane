# kicad_heat: estimated temperature of a part

`kicad_heat {path, ref, watts?, watts_from?, ambient_c?, rth_k_w?, rth_range?, rth_from?, limit_c?}` estimates how hot the inside of
one part gets in steady state: `Tj = ambient_c + watts × rth_k_w`. It reads the saved `.kicad_pcb` only to check that the part is on it;
KiCad need not run and the board is not written. The code is `native/host/src/kicad/heat.rs`, its tests `heat_tests.rs`.

The hub keeps the last question of each part for the Power panel (`docs/MANAGEMENT.md`, Power), also while a number is missing;
`keep: false` asks without that.

## Answers

| `status` | When | What it holds |
|---|---|---|
| `estimated` | All three numbers were given | `junction_c`, `junction_range_c` with a `rth_range` (without one `no_range`), `over_limit`, `assumed` |
| `missing_data` | The air's temperature, the watts or the thermal resistance was not given | `missing`: `{id, argument, what}` of each; no temperature at all |
| an error | The part is not on the board, or a number cannot be right | what is wrong |

`over_limit` is `yes`, `no`, `maybe` (only the hot end of the range is over `limit_c`) or `unknown` (no limit was given).
Without a `rth_range` the answer also has `no_range`: `junction_c` with half as much resistance again, and whether that is `over_limit`. A
datasheet's resistance can change by half with the test board's copper alone (Texas Instruments SPRA953C, 1.2).
Nothing is filled in: not a usual 25 °C for the air, nor a typical resistance for a package.

## What it assumes

- **An estimate, not a measurement.** Every client shows it as one, until it has been measured on a real board.
- **Watts**: what the part itself turns into heat, not what it passes on. For a linear regulator, (Vin - Vout) × I.
- **Thermal resistance**: junction to air, as mounted. A datasheet gives it for its own test board, and another board's copper can change
  it a great deal: give `rth_range` when it is not known well, and the answer has a range too.
- **Steady state**: no warming up, no short pulses.
- **One part alone**: the heat of the parts nearby is not counted, nor that of the copper (`kicad_copper` gives its watts).
- **The junction only**: not the case's temperature nor the board's. The board's own temperature, from the same watts, is `docs/kicad-thermal.md`.
