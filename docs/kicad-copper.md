# kicad_copper: voltage drop in tracks, vias and planes

`kicad_copper {path, net, source, loads: [{pad, amps}], copper_c?, plating_um?}` answers how many millivolts a net's
copper loses between one source pad and the pads that draw current, how many watts, and which track or via is most
loaded. It reads the saved `.kicad_pcb`; KiCad need not run and the board is not written. The code is
`native/host/src/kicad/copper.rs` (the net) and `copper_plane.rs` (the planes), the tests `copper_tests.rs`.

The hub keeps the last question of each net for the Power panel (`docs/MANAGEMENT.md`, Power) and answers it again after each save;
`keep: false` asks without that.

## Answers

| `status` | When | What it holds |
|---|---|---|
| `computed` | The way is modelled | `loads` (`drop_mv` each), `loss_w`, `most_loaded`, `over_limit` and the first ten of them; under 60 °C `hot`, the worst drop and the loss with the copper at 60 °C (16 % more than at 20); with planes also `planes` (`loss_w` per layer) and `mesh_change_pct` |
| `not_computed` | A graphic copper shape is on the net, or the planes' mesh does not settle within 2 % | `reason`; no number at all |
| an error | The pads are not joined by copper, or the question is wrong | what is wrong |

`warnings` and `assumed` come with every answer. The drop is one way: ask again on the return net for its share.

## The model

- **Copper**: 1.724e-8 ohm metres at 20 °C, 0.393 % more per °C. The copper's temperature is given (`copper_c`), not worked out.
- **Track**: length over width times the layer's thickness, from the board's stackup. A layer without one is taken as
  35 um, with a warning. An arc has its true length.
  An inner layer that carries current is named in a warning when its foil may end thinner than its name (IPC-A-600 class 2: 24.9 um for 35).
- **Via**: the barrel between two copper layers, `pi (drill + plating) plating`, 20 um of plating unless told; the
  length comes from the stackup, or the board's thickness shared evenly. The drill is the finished hole.
- **Pad**: one point, also where it feeds a plane: all of its copper is at one voltage. A track counts to its end inside the pad, which overstates a little. A pin drawn as several pads is one point when it is the source or a load.
- **Joints**: copper that touches is joined, also a track that reaches a pad, via or other track only by its width.
- **Plane**: the zone fills as they are saved, with their holes and thermal spokes (below).
- **Current limit**: for a 10 °C rise. On an outer layer the lower of IPC-2221's formula, `0.048 dT^0.44 A^0.725` (A in square mils), and
  the fit of IPC-2152's data by Brooks and Adam, `dT = 215.3 I^2 W^-1.15 Th^-1` (mils), which KiCad's track calculator uses too: the first is the
  lower under 0.4 mm of 1 oz copper, the second above it. On an inner layer half of IPC-2221's. A via counts as an outer 1 oz track of the same
  cross-section. It is a guide, not a temperature: tracks close together heat each other, and a board of 0.8 mm or less runs hotter. It covers
  tracks and vias; a narrow neck in a plane is in the drop and the loss, but no limit is checked there. The table of the `pdn` rule
  (`formal/power.rs`) is not used: it allows up to 9 % more than IPC-2221 and, at 10 mm, 77 % more than IPC-2152.

Without planes the network is solved by elimination, fewest neighbours first. Every answer is checked: the currents at
each node must add up to zero within a millionth of the total, or it is an error.

## Planes

A fill that touches the current's path at a single voltage carries nothing and is left alone. Any other makes the net be
read again with every plane it reaches as a sheet:

- The fills of a layer become one area (zones that meet or overlap are one plane). A track inside it is the plane's own
  copper; outside it stays a resistor, joined to the plane across its width where it leaves.
- Pads, via barrels and track ends are cut out of the area, each at one voltage. What is left is cut into triangles
  (`i_triangle`, as for the 3D view) and solved as linear finite elements.
- The mesh is made finer where the current bends most, until a round changes the drops by less than 0.5 %. Then every
  side is halved. The answer is the finer mesh's, and `mesh_change_pct` says how much the halving moved it: 1 % is aimed
  at, more than 2 % is `not_computed`.
- The equations are solved by conjugate gradients with an aggregation multigrid.

Checked in the tests against what is known by hand: a strip (length over width), a corner (0.559 squares), two vias in a
wide plane (the logarithm of their distance), and the ground plane of `ecc83-pp`. A big board's ground net takes from
seconds to half a minute.

## The map

`mgmt.power.map {project, net, kind}` draws a net of the Power panel over the board (`copper_map.rs`), from the same solution as its numbers:

- `voltage`: the volts lost on the way from the source to each place. The colours go evenly from 0 to the most lost.
- `current`: amps per mm² of the copper's cross-section. The colours go by its logarithm, over about two decades below the densest place.

A place is a track, a via, a pad or a triangle of a plane's mesh. The answer holds filled outlines in the plot's micrometres, by layer and step:
a plane's first step is all of its copper, and each later one runs on under the next three, which are painted over it, so that no seam shows. There are 64 steps in the magma colours, too fine to tell apart. With them go the colours for a dark and a light
ground, the legend's numbers with their places on it (`ticks`), and the marks: the source, each load with its volts and amps, and the densest place. A peak at a point contact depends on the mesh there and is a guide.

A simulated case (`kicad-sim.md`, "Cases on the board") is drawn the same way with all its nets at once: `voltage` is then the net's own volts, from the lowest
to the highest of all the project's cases, and `current` shares its scale between them too, so that two cases can be compared by eye.

The clients only paint it, over the dimmed board: `web/src/viewers/net-map.ts`, `native/gpui/src/screens/netmap.rs`. The camera and the layers
shown stay as they are, when it comes on, when it goes and when a save draws it again.
A press on a net in the panel does move the camera: the desktop frames the net, the web does when some of it is out of view.

## What it leaves out

- Teardrops (they only widen a joint), the part of a custom pad beyond its anchor (with a warning), copper graphics
  inside footprints, solder, component leads and contact resistance.
- The heating of the copper by the current itself.
