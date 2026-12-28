# The board's estimated temperature

The Power panel shows how hot the board itself gets in steady state, and lays it over the board as a map. It asks for nothing new: the heat is
the watts of the parts asked about with `kicad_heat` and the loss of the nets asked about with `kicad_copper`, the air is the highest `ambient_c`
of those parts. The code is `native/host/src/kicad/thermal.rs`, its tests `thermal_tests.rs`.

## Answers (`thermal` in `mgmt.power.<digest>`)

| `status` | When | What it holds |
|---|---|---|
| `estimated` | The air's temperature and some watts are known | `hottest_c` (`at` in mm, `layer`), `range_c`, `ambient_c`, `parts_w`, `copper_w`, `in_w`, `out_w`, `balance_pct`, `cell_mm`, `mesh_change_pct`, `left_out`, `warnings` |
| `missing_data` | No part has the air's temperature, or nothing has watts | `missing`, of `ambient` and `power`; no temperature |
| `error` | It could not be worked out | `reason` |

`left_out` names the parts without watts (or without a pad) and the nets without a number: their heat is not in the answer.

## The model

- The board is cut into square cells, at most about 120 000 nodes, one node a copper layer in each cell.
- **Along a layer**: its copper (390 W/mK, the stackup's thickness) and half of the laminate on each side (0.8 W/mK). The copper of a cell is
  drawn four times finer, so a gap between two planes is a gap.
- **Between layers**: the laminate (0.3 W/mK) and the barrels of the vias, 20 um of plating.
- **Out**: both faces to the air, 10 W/m²K each, convection and radiation together, as for still air. `range_c` is for 15 and 7 W/m²K.
- **In**: a part's watts through its pads on the two faces, by their area; a net's loss where its copper loses it.
- The equations are solved as those of the planes are (`copper_plane.rs`, conjugate gradients with a multigrid).

Every answer is checked: what leaves by the faces must be within 1 % of what was put in, or it is an error. It is also worked out with cells
twice as big, and more than 5 % between the two hottest points is a warning.

Checked in the tests against what is known by hand: even heat on a plate, a strip heated at one end (a fin), a point in a wide plate (the
Bessel function K0), the step over a gap in the copper; and the heat balance of `ecc83-pp`.

## What it assumes

- **An estimate, not a measurement.** Every client shows it as one, until it has been measured on a real board.
- All of a part's heat goes into the board. A heatsink, or a body that gives off heat itself, makes the board cooler than this.
- Still air on both faces, nothing in the way: no fan, no enclosure, no other board beside it. The edge gives off nothing.
- Steady state. The copper's loss is that of the temperature its net was asked with (`copper_c`), not of the one found here.
- Left out: copper drawn as graphics, plated holes of pads as a way between the layers, holes in the board, solder and the parts' own bodies.

## The map

`mgmt.power.map {project, kind: "temperature"}` answers in the shape of a net's map (`docs/kicad-copper.md`, "The map"), with these differences:

- `steps` are °C, and `net` is empty. `ambient_c` is the air.
- `layers` are the two faces. A step's shapes are only its own band, not everything above it, so a client can paint them with `opacity` and
  let the board show through. It paints the topmost face alone.
- `marks` are the parts, `{at, pad: "U1", celsius}`, by the mean under their pads, and the hottest point, `{at, peak, layer}`.
