# kicad_copper: voltage drop in tracks and vias

`kicad_copper {path, net, source, loads: [{pad, amps}], copper_c?, plating_um?}` answers how many millivolts a net's
copper loses between one source pad and the pads that draw current, how many watts, and which track or via is most
loaded. It reads the saved `.kicad_pcb`; KiCad need not run and the board is not written. The code is
`native/host/src/kicad/copper.rs`, its tests `copper_tests.rs`.

The hub keeps the last question of each net for the Power panel (`docs/MANAGEMENT.md`, Power) and answers it again after each save;
`keep: false` asks without that.

## Answers

| `status` | When | What it holds |
|---|---|---|
| `computed` | Tracks and vias carry all the current | `loads` (`drop_mv` each), `loss_w`, `most_loaded`, `over_limit` and the first ten of them; under 60 °C `hot`, the worst drop and the loss with the copper at 60 °C (16 % more than at 20) |
| `not_computed` | A zone fill (plane) or a graphic copper shape would carry some of it | `reason`; no number at all |
| an error | The pads are not joined by copper, or the question is wrong | what is wrong |

`warnings` and `assumed` come with every answer. The drop is one way: ask again on the return net for its share.

## The model

- **Copper**: 1.724e-8 ohm metres at 20 °C, 0.393 % more per °C. The copper's temperature is given (`copper_c`), not worked out.
- **Track**: length over width times the layer's thickness, from the board's stackup. A layer without one is taken as
  35 um, with a warning. An arc has its true length.
  An inner layer that carries current is named in a warning when its foil may end thinner than its name (IPC-A-600 class 2: 24.9 um for 35).
- **Via**: the barrel between two copper layers, `pi (drill + plating) plating`, 20 um of plating unless told; the
  length comes from the stackup, or the board's thickness shared evenly. The drill is the finished hole.
- **Pad**: one point. A track counts to its end inside the pad, which overstates a little. A pin drawn as several pads is one point when it is the source or a load.
- **Joints**: copper that touches is joined, also a track that reaches a pad, via or other track only by its width.
- **Current limit**: for a 10 °C rise. On an outer layer the lower of IPC-2221's formula, `0.048 dT^0.44 A^0.725` (A in square mils), and
  the fit of IPC-2152's data by Brooks and Adam, `dT = 215.3 I^2 W^-1.15 Th^-1` (mils), which KiCad's track calculator uses too: the first is the
  lower under 0.4 mm of 1 oz copper, the second above it. On an inner layer half of IPC-2221's. A via counts as an outer 1 oz track of the same
  cross-section. It is a guide, not a temperature: tracks close together heat each other, and a board of 0.8 mm or less runs hotter. The table of the `pdn` rule
  (`formal/power.rs`) is not used: it allows up to 9 % more than IPC-2221 and, at 10 mm, 77 % more than IPC-2152.

The network is solved by elimination, fewest neighbours first. Every answer is checked: the currents at each node must
add up to zero within a millionth of the total, or it is an error.

## What it leaves out

- Planes. A fill that touches the current's path at a single voltage carries nothing and does not matter; any other makes the
  answer `not_computed`. The straight lines `net_graph` draws through a fill are for connectivity, never a resistance.
- Teardrops (they only widen a joint), the part of a custom pad beyond its anchor (with a warning), copper graphics
  inside footprints, solder, component leads and contact resistance.
- The heating of the copper by the current itself.
