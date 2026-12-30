# Fault recipes: short, overload, reversed supply

What a circuit does when something goes wrong, with `kicad_sim` alone. A fault is netlist lines (`directives`) or a `set` value of one run: nothing is written to the schematic, and the next run is healthy again.

Every recipe is written for one example circuit. Put your own nets, references and limits in its place:

- `V1` 12 V from `VIN` to GND, `R1` 0.1 (supply and wiring resistance) from `VIN` to `A`, `D1` (series Schottky, reverse protection) from `A` to `VBUS`, `C1` 100u and `R2` 24 (the load) from `VBUS` to GND.

## Before any fault

1. **Models.** A part without a model makes every run fail, and a wrong one makes the answer wrong.

```json recipe=models
[{"models": true}]
```

   If `parts` is not empty, stop and settle each one as the kicad-sim skill says. Connectors, test points and mounting holes can be excluded (`{"exclude": "no_model"}`). Never exclude an IC, a protection part or anything on the faulted net to get a run through: the fault would be judged without the part that decides it. If a model cannot be had, name the part and say that this fault was **not** simulated.
2. **What the models leave out.** Read `{"models": "all"}` for the parts in the fault's path. A diode or a transistor on KiCad's default parameters has no breakdown (`bv`), so it survives any reverse voltage; a regulator's model may have no current limit or thermal shutdown. Say which protection the model does not have.
3. **The supply.** An ideal source gives any current. Without its real resistance or current limit in the circuit (`R1` here), a short's current means nothing.
4. **Ground inside a subcircuit.** ngspice takes a node called `GND` for the circuit's ground even inside a `.subckt`. In a model you write from a datasheet name that pin `COM`, or its current goes round the part's own pin.
5. **Nets that float.** Behind a diode or a switch that blocks, an ideal capacitor and an IC model that draws nothing leave the net to the diode's leakage, and it drifts to the full reversed voltage: a fault the real circuit does not have. Give each electrolytic there its datasheet's leakage as a resistor (0.01 CV microamperes at rated voltage is 1/(0.01 C) megohms, C in microfarads). `case` warns of such a net.
6. **Node names.** `directives` are raw netlist lines, so they need the netlist's names: a root sheet's label is `/VBUS`, a power symbol is `+5V`, ground is `0`. The healthy run answers them in `values`. Name every line you add with `flt`, so it cannot meet a part of the design.

## Healthy run

Always first: a fault means something only beside it.

```json recipe=healthy
[{"run": ".op", "signals": ["V(VBUS)", "I(R1)"]}]
```

## Short circuit

A net to ground through 10 mΩ, once everything has settled. `Vflt` is a 0 V source that reads the fault's current.

```json recipe=short
[{"run": ".op", "directives": ["Vflt /VBUS flt_n 0", "Rflt flt_n 0 10m"], "signals": ["V(VBUS)", "I(R1)", "I(vflt)"]}]
```

The same short closing at 1 ms on the running circuit, for what a fuse, a hot-swap or a regulator does in time:

```json recipe=short-in-time
[{"run": ".tran 1u 3m 0 1u", "directives": ["Vflt /VBUS flt_n 0", "Sflt flt_n 0 flt_c 0 FLTSW", "Vfltc flt_c 0 pulse(0 1 1m 1u 1u 1 2)", ".model FLTSW SW(vt=0.5 vh=0.1 ron=10m roff=1g)"],
  "measures": {"before": "at V(VBUS) x=0.9m", "after": "final V(VBUS)", "supply_a": "final I(R1)", "fault_a": "final I(vflt)"}}]
```

Judge by the settled current (`final`): the first spike is the capacitors emptying into the switch, set by its 10 mΩ and by any ESR the model lacks. A short between two nets has the second net in place of `0`.

## Overload

More and more current drawn from a net, to find where it leaves its limit (11 V here).

```json recipe=overload
[{"run": ".dc Iflt 0 5 0.01", "directives": ["Iflt /VBUS 0 0"], "measures": {"limit_a": {"cross": "V(VBUS)", "level": 11, "n": 1}, "v_at_2a": "at V(VBUS) x=2", "supply_at_2a": "at I(R1) x=2"}}]
```

`limit_a` is the current on top of the load already there. End the sweep where the net is still above 0 V: a current source goes on pulling below it, which no load does; into a regulator that limits its current that ends in volts that mean nothing, so there use a resistor. A failed `limit_a` means the net held its limit over the whole range: say up to which current.

A load step, for the dip and the recovery of a regulator:

```json recipe=load-step
[{"run": ".tran 1u 6m 0 1u", "directives": ["Iflt /VBUS 0 pulse(0 2 1m 1u 1u 3m 10m)"], "measures": {"before": "at V(VBUS) x=0.9m", "loaded": "at V(VBUS) x=3.9m", "low": "min V(VBUS)", "after": "final V(VBUS)"}}]
```

## Reversed supply

The input the wrong way round: `set` turns the source's value over for this run.

```json recipe=reverse
[{"run": ".op", "set": {"V1.dc": -12}, "signals": ["V(VBUS)", "V(A)", "I(R1)"]}]
```

Compare what each net reaches with the absolute maximum of the parts on it (many ICs: -0.3 V; a polarised capacitor: no reverse voltage), and the voltage across the protection part (`V(A)` against `V(VBUS)`) with its reverse rating.

The same with the protection shorted, to show what it is there for:

```json recipe=reverse-unprotected
[{"run": ".op", "set": {"V1.dc": -12}, "directives": ["Rflt /A /VBUS 1m"], "signals": ["V(VBUS)", "I(R1)"]}]
```

## On the person's board

When the project has a board, show the fault there. `case` runs the operating point with an ammeter in every pin that has a model and keeps it in the Power panel: the person opens it and sees the voltages and the currents in the copper, and on the wires of the schematic with an arrow the way each current goes, where the fault is, and what is past its limit, beside the healthy circuit.

    [{"case": "Healthy", "at": {"v1": ["J1.1", "J1.2"]}, "limits": [...]},
     {"case": "C1 shorted", "fault": ["C1"], "directives": ["Vflt /VBUS flt_n 0", "Rflt flt_n 0 10m"], "at": {"v1": ["J1.1", "J1.2"], "vflt": ["C1.1", "C1.2"]}, "limits": [...], "note": "..."}]

- The case without a `fault` is what the others stand beside. Give every case the same `limits`.
- `"run": ".tran 1m 2.4"` with `"tstart"` shows the board at work in 3D: the voltages and the current change along the tracks and each LED lights by its current. Use it when the person wants to see how the board works, and pick one or two periods of what it does. Firmware is not run: give a programmable part's pins as sources in `directives`, with `at`, and say so in `note`. `lamps` gives an LED's datasheet current when you have read it.
- `at` says where a source or a fault that is not a part of the board touches it: the pad its first node is on, then the second's. A net whose currents do not add up is refused, with the net named.
- A limit is `{"part": "D1", "amps" or "watts": most, "source"}` or `{"pad": "C2.1", "to": "C2.2", "volts": [least, most], "source"}`. `source` is the datasheet and the line you read it in; a limit without one is refused. Never fill it from memory: without a source leave the limit out and say so.
- `note` is shown with the case: which models are the maker's, which you wrote from a datasheet, what is assumed, and which parts are not counted.

## Reporting

- A simulated part never burns: a run that ends well is not a pass. Compare each current, voltage and power (volts times amperes: an operating point has no `P(R1)`) with the part's datasheet limit, and name the limit used. Without one, give the number and say it was not judged.
- Give the healthy value beside the faulted one.
- Say what was not simulated: parts without a model, limits a model does not have, copper and connector resistance, and heat.
- A run answered with `failed` has no result. Give its `problems`, never an estimate in its place.
