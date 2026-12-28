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
- `layers` are the two faces, each a picture in place of shapes: `png` (base64) and its `box`, `[left, top, right, bottom]` in micrometres; its
  `steps` are empty. The temperature goes evenly from cell to cell and the board's edge cuts it, so no step shows. It is painted with `opacity`,
  so the board shows through, and of the topmost face alone.
- `ticks` are round numbers between the coolest point of the faces and the hottest, not from zero. The colours are the magma palette.
- `marks` are the parts, `{at, pad: "U1", celsius}`, by the mean under their pads, and the hottest point, `{at, peak, layer}`.

## How it warms (`mgmt.power.film`)

`mgmt.power.film {project}` answers with the same board from cold, instant by instant, until it changes no more. The time is simulated from
the watts given, not measured.

- The steady equations gain what each cell takes to warm: copper 3.45 J/cm³K, laminate 1.85 J/cm³K, and a part's own body at its pads, by the
  volume of its 3D model and 2 J/cm³K. A part without a model is named in `no_mass`: it is shown warming too soon.
- Each step is taken once whole and once in two halves, and the two together cancel most of the error of a step (`march`). At every instant what
  went in must be what is held and what has left, within 1 %, or it is an error.
- `at` are the instants, s, closer together at first. `faces` are the two faces at each, `nx` by `ny` cells of `pitch` from `x0`, `y0`, mm, as
  little-endian 16-bit numbers in base64: `scale` °C each, above `ambient_c`. A client goes evenly between two instants.
- `parts` are the °C under each part's pads at each instant, and `hottest` the hottest point's.
- `events`, in order: the part that `warms` first, and each that passes its `limit` (the `limit_c` of its `kicad_heat`).
- `colors`, `ticks` and `high` are the scale, the same for the whole film.

The web and the desktop draw it on the 3D board, with a bar to play it, move through it and set its speed. A part is painted with the
temperature under its pads; inside, it is hotter. The phone apps have the call and no view of it yet.
