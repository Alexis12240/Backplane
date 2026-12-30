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
- **Out**: both faces of the board and each part's own sides and top, to still air. Each surface gives off what the published correlations say
  for the way it looks, its size and how warm it is: natural convection, and radiation (emissivity 0.9, assumed for paint and plastic). What is
  warmer gives off more for each degree, so the answer is worked out again until it no longer moves. `range_c` is for 1.5 and 0.7 times that.

  | Surface | Nusselt number | Its length |
  |---|---|---|
  | upright | (0.825 + 0.324 Ra^(1/6))², Churchill and Chu [15] | its height |
  | flat, looking up | 0.54 Ra^(1/4) [15] | its area over its edge |
  | flat, looking down | 0.27 Ra^(1/4) [15] | its area over its edge |

- **In**: a part's watts inside its own body ("The parts"), or through its pads by their area when it has no outline; a net's loss where its
  copper loses it.
- The equations are solved as those of the planes are (`copper_plane.rs`, conjugate gradients with a multigrid).

Every answer is checked: what leaves by the faces must be within 1 % of what was put in, or it is an error. It is also worked out with cells
twice as big, and more than 5 % between the two hottest points is a warning.

Checked in the tests against what is known by hand: even heat on a plate, a strip heated at one end (a fin), a point in a wide plate (the
Bessel function K0), the step over a gap in the copper; and the heat balance of `ecc83-pp`.

## What it assumes

- **An estimate, not a measurement.** Every client shows it as one, until it has been measured on a real board.
- No heatsink: with one, the board is cooler than this.
- Still air on both faces, nothing in the way: no fan, no enclosure, no other board beside it. The edge gives off nothing.
- Steady state. The copper's loss is that of the temperature its net was asked with (`copper_c`), not of the one found here.
- Left out: copper drawn as graphics, plated holes of pads as a way between the layers, holes in the board.

## The map

`mgmt.power.map {project, kind: "temperature"}` answers in the shape of a net's map (`docs/kicad-copper.md`, "The map"), with these differences:

- `steps` are °C, and `net` is empty. `ambient_c` is the air.
- `layers` are the two faces, each a picture in place of shapes: `png` (base64) and its `box`, `[left, top, right, bottom]` in micrometres; its
  `steps` are empty. The temperature goes evenly from cell to cell and the board's edge cuts it, so no step shows. It is painted with `opacity`,
  so the board shows through, and of the topmost face alone.
- `ticks` are round numbers between the coolest point of the faces and the hottest, not from zero. The colours are the magma palette.
- `marks` are the parts, `{at, pad: "U1", celsius}`, by the hottest of their own body, and the hottest point, `{at, peak, layer}`.

## How it warms (`mgmt.power.film`)

`mgmt.power.film {project}` answers with the same board from cold, instant by instant, until it changes no more. The time is simulated from
the watts given, not measured.

- The steady equations gain what each cell takes to warm: copper 3.45 J/cm³K, laminate 1.7 J/cm³K, and each part's own layers by what its kind is
  made of. A part whose size is a guess, for want of a 3D model, is named in `no_mass`.
- Each step is taken once whole and once in two halves, and the two together cancel most of the error of a step (`march`). At every instant what
  went in must be what is held and what has left, within 1 %, or it is an error.
- `of` is the `id` of the `thermal` it leads to. Asking first converts the parts' models the 3D view has not yet, and takes their sizes, which can
  change `thermal` (once: while models are still to come the panel keeps the temperature it has): a client drops the film once the panel's `id` is neither that one nor the one it asked with.
- `at` are the instants, s, closer together at first. `faces` are the two faces at each, `nx` by `ny` cells of `pitch` from `x0`, `y0`, mm, as
  little-endian 16-bit numbers in base64: `scale` °C each, above `ambient_c`. A client goes evenly between two instants.
- `parts` are the °C of each part's hottest layer at each instant, and `hottest` the hottest point's, the parts included. `bodies` are all six
  layers of each, `{back, high, t}`: from the board up, `high` mm in all. SexyRendr reads the cells too: `box` (left, top, right, bottom, mm),
  `reach` (how far the leads stand out, mm), `nx` by `ny`, and `cells`, instant by instant and layer by layer, packed as `faces` are.
- `events`, in order: the part that `warms` first, and each that passes its `limit`: the `limit_c` of its
  `kicad_heat`, or, marked `typical`, what its kind (`of`) usually stands. When something reaches 217 °C, where lead-free solder begins to
  melt [17], the film ends there with `melts` (the part, or no `ref` for the board): the joints and the watts are no longer those given. When
  that is, cells twice as large say first, and the instants are spread over the time up to it.
- `colors`, `ticks` and `high` are the scale, the same for the whole film.

`mgmt.power.film {project, case}` is the same for a simulated case (`docs/kicad-sim.md`, "Cases on the board"): the board and its air are the
panel's, and the watts are what the simulation says each part takes in and each net loses. A connector (J, P, CN, TB)
passes on what it takes in, so that heats nothing on the board. A row of `cases` that can be seen so says `film`, and
the answer names its `case`. Those watts stay the same while the board warms, so a fuse that blows or a regulator that shuts down is not in it,
and the bar says so.

The web and the desktop draw it on the 3D board, with a bar to play it, move through it and set its speed. A part is painted by its layers, so
one that is hotter at its foot shows it. The phone apps have the call and no view of it yet.

## The parts

Each part with pads and an outline is a body of its own (`thermal_parts.rs`): six layers from the board up, with the size of its 3D model, or a
guess from its outline (`guessed`). Each layer is cut along the board too, into cells of about 0.8 mm (at most 7 by 7), so a resistor is
hottest in its middle and a chip over its die. Its kind is read from the footprint's name, else from its reference. The kind says what it is made of, so
metal warms through at once and plastic slowly, and which way its heat goes: by its leads and pads, by the air under it, and by its own sides and
top to the air. It is a cell method (finite volumes), not a finite element mesh of the part's true shape.

`hottest_part` is the hottest one with watts. `risks` are the parts past their limit, `{ref, of, limit_c, typical, celsius}`. The limit is the
one asked with, or else the kind's typical one. It is a warning to look at the datasheet, and says nothing of when or whether the part fails.

| Kind | Along its height, W/mK | Holds, J/cm³K | Typical limit, °C | What may happen past it |
|---|---|---|---|---|
| electrolytic | 100 [1] | 2.6 (assumed) | 85 [2] | dries out: less capacitance, more ESR; vents [2] |
| tantalum | 3 (assumed) | 2.7 (assumed) | 85 [3] | stands less than its rated voltage [3]; its commonest failure is a short [4] |
| ceramic | 2.9 [5] | 2.6 [5] | 125 (X7R, C0G; 85 for X5R) [6] | loses capacitance; a crack may short [6] |
| film | 0.3 (assumed) | 1.7 (assumed) | none given | |
| resistor | 25 [7] | 3.1 [7] | 155 [8] | drifts; burns open (assumed) |
| magnetic | 4 [9] | 4.2 [9], with its copper | none given | |
| plastic (connectors, relays) | 0.3 (assumed) | 2.0 (assumed) | 105 (nylon 66, long term) [10] | softens (assumed) |
| crystal | 15 (assumed) | 2.6 (assumed) | none given | |
| power (TO-220 and the like) | 150 (assumed) | 2.9 (assumed) | 125 inside [11] | shuts down or is damaged |
| chip | 0.9 [12] | 1.8 [13], with its frame | 125 inside [11] | shuts down or is damaged |
| tube | 1 (assumed) | 0.6 (assumed) | none given | |

Along the board a part conducts as it does along its height, but for a wound capacitor: 100 W/mK along its winding and 1 across it [1], whichever
way it lies. A chip's frame spreads its heat to the sides. That the die is 0.4 of the package's side, and that the frame fills half of it, are
assumed. A chip, a power part, a tube and a connector are heated in their middle, the others all through.

What the model finds against the datasheets, on `pic_programmer` in still air, from the inside or the film to the air:

| Part | Here, K/W | Datasheet, K/W |
|---|---|---|
| 0207 resistor | 126 to 138 | 142, from 0.6 W at 70 °C with the film at 155 [16] |
| SOIC-8 on TI's JEDEC board | within 15 % | 124.7 [14] |

The leads' shape and alloy, the solder (40 000 W/m²K) and the air gap under a body (120 W/m²K) are assumed. The gap between a chip's frame and
its leads is set by TI's LM358 in SOIC-8: 67.9 K/W from its inside to the board. The test then finds its 124.7 K/W to still air on a JEDEC
board with two planes [14] to within 15 %.

## Sources

The method: the balance of heat over each cell (Incropera and DeWitt, *Fundamentals of Heat and Mass Transfer*, finite differences), the same
network that TI uses for boards in [SNVA419](https://ti.com/lit/snva419), whose "widely published figure" of 10 W/m²K for still air the
correlations are near for a board some tens of degrees over the room, and whose 7.5 (convection alone) and 14.4 (with radiation) set the ends
of the range. The board: FR-4 0.81 W/mK along and 0.29 through ([Azar and Graebner 1996, in Wikipedia](https://en.wikipedia.org/wiki/FR-4)), 0.94 J/gK
([Isola 370HR, table 6](https://pmc.ncbi.nlm.nih.gov/articles/PMC7340094/table/T6)) at 1.8 g/cm³; copper 391 W/mK and 0.385 J/gK (same table).

1. Cornell Dubilier, [wound capacitors in COMSOL](https://ws-bos.comsol.com/story/download/447221/CornellDubilier_CN2017.pdf): 100 W/mK along the winding, 1 across it.
2. [Aluminium electrolytic technical note](https://www.mouser.com/pdfDocs/al-technical-note_en.pdf): rated 85, 105 or 125 °C; life halves every 10 °C. The lowest is used.
3. [Vishay 40246](https://www.vishay.com/docs/40246/tantcapsvoltderautoindapp.pdf): the voltage falls to two thirds from 85 to 125 °C.
4. [NAVSEA capacitor failures](https://www.navsea.navy.mil/Portals/103/Documents/NSWC_Crane/SD-18/PDFs/Products/Capacitors/CapacitorsFailureRevA.pdf).
5. [Murata FAQ 0011](https://www.murata.com/en-us/support/faqs/capacitor/ceramiccapacitor/conf/0011): barium titanate, 0.45 J/gK.
6. [KEMET ceramic guide](https://www.kemet.com/content/dam/kemet/lightning/documents/ec-content/KEMET-Ceramics-FAQ-and-Application-Guide.pdf).
7. [CoorsTek alumina](https://www.coorstek.com/media/8908/semiconductor-oxides-material-properties-chart-02084.pdf), 92 %.
8. [Vishay CRCW](https://www.farnell.com/datasheets/1610595.pdf): the film's highest temperature.
9. [Fair-Rite](https://fair-rite.com/tables/): 3.5 to 4.3 W/mK, 0.25 cal/g°C.
10. [WAGO materials](https://wago.com/global/material-specifications): PBT 120.
11. [TI UA78](https://www.ti.com/document-viewer/UA78/datasheet/specifications): 125 °C the most advised, 150 the absolute maximum. Many chips are rated for less.
12. [TI SPRA953](https://ti.com/lit/SPRA953).
13. [OSTI 1328167](https://www.osti.gov/servlets/purl/1328167): moulding compound, 0.90 J/gK at 1.835 g/cm³.
14. [TI LM358, thermal information](https://ti.com/document-viewer/LM358/datasheet/GUID-6D406977-775A-4C11-AB6B-61A1BCD385E8).
15. [DSPE, natural convection](https://www.dspe.nl/knowledge/thermomechanics/chapter-2-in-depth/conduction-in-gasses/regime-5-natural-convection/), after Churchill and Chu 1975 and Bejan, *Convection Heat Transfer*.
16. [Vishay MRS25](https://docs.rs-online.com/b69a/A700000015807037.pdf): worked out here from its rating.
17. [Kapp Alloy SAC305](https://www.kappalloy.com/solder-alloy/sac-solders/sac305/): solidus 217 °C, liquidus 220.
