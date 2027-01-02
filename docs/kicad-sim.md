# kicad_sim: a simulation step in one call

`kicad_sim {path, ops, save?}` simulates a schematic with KiCad's own simulator (ngspice) and answers numbers. It is
`kicad_edit`'s sibling ([kicad-edit.md](kicad-edit.md)): the same lock, gate and save rules, one call per meaningful
step. The driver is `native/host/src/kicad/ksim.rs`, the MCP glue `ksim_tool.rs`; measurements and compaction are
`ksim_wave.rs`, values, the tune search, model files and failure lines `ksim_parts.rs`, the log `ksim_log.rs`.

Every call requires **both `sim-run` and `sim-safe-deck`**. Select Backplane-eCAD 10.99.0-bp.18.4+ in Settings > Labs
and reopen the project. The hub checks capabilities, never the version number. Regular KiCad bp.17.4 and bp.17.6
lack `sim-safe-deck`. The hub omits the tool and prompt hint for an unsupported runtime and refuses direct calls.
Even a plain `.op` can use SPICE text from the schematic and files it includes. Checking request directives or
scanning an exported netlist cannot validate the entire deck.

The GUI and headless IPC routes enforce the same rule for `RunSimulation`, including raw `kicad_ipc`.
Immediately before dispatch the hub asks the connected process for its capabilities on the same socket.
This also covers `GetSimulationResult` and `StopSimulation`, which can operate on the solver, and
`SetSimulationSetup`, which can reload a workbook in an open simulator. Older runtimes retain raw model
assignments and setup reads.

Processing measured IBIS waveforms can run ngspice during a read or export. The same check applies to
`GetSimulationModels`, `GetSimulationNetlist` and SPICE exports through `RunSchematicJobExportNetlist`
(`SNF_SPICE` and `SNF_SPICE_MODEL`). Only known non-SPICE formats skip the export check.

Opening KiCad's Simulator initializes ngspice. The hub therefore checks simulation actions and requests to open
the Simulator frame too. The [Simulation tab](embedded-editors.md) additionally needs `sim-frame`. A runtime can
support `kicad_sim` without providing this window.

The hub:

1. refuses a writing call while the person works in this KiCad, as `kicad_edit` does (`person_seen: true` repeats it);
2. opens the schematic if it is not open (in the person's KiCad too: Backplane opens its editor there and waits for it, never the person);
3. runs `ops` in order. A model, an exclusion or a saved analysis is KiCad's own commit (one undo step each); a
   source, a probe's label and a tune's written value are a nested `kicad_edit`;
4. saves what changed (through the save gate, committed to main like any save);
5. answers `{results: [one per op], saved, left}`. `left` is what still would not simulate after a model or an
   exclusion changed.

A run waits inside its op: `RunSimulation` answers `SIM_RUNNING` for a run that takes longer than a second and the
hub collects it with `GetSimulationResult`, a second at a time, up to the op's `timeout` (seconds, 120 by default,
3600 at most). `RunSimulation` and `StopSimulation` are a class of their own (`ipc::is_sim`), not reads:

| Where | What a simulation command does there |
|---|---|
| The document lock (`design.rs` `kicad_gate`) | Takes none: a run changes no document, whoever holds the schematic. |
| A review turn (`snapguard::review_allows`) | Allowed, like a check. |
| The person paused the agent in KiCad | `RunSimulation` waits for Resume, like a write (it may show in their Simulator); `StopSimulation` does not wait. |
| A hub on a copied log | Refused, like any command that is not a listed read. |
| KiCad busy with a task | Not asked again by the hub's read path; `ksim` waits it out itself. |
| `StopSimulation` | Only for a run the same thread started (the hub keeps each run's thread by project and run id); the person stops any run in KiCad. |

`GetSimulationResult` and the other `Get*` simulation commands are reads.

### Long runs

- **What a long run holds.** Its own project's KiCad, and nothing else of the hub: each poll is one short request, so
  other projects' calls go on, and the same project's other calls wait a second at most behind a poll.
- **The time limit always ends it.** KiCad stops the run itself at `timeout` and answers `SIM_TIMEOUT`. If it has not
  15 s later the hub sends `StopSimulation`, and 45 s later the op fails saying how long the run was in and how far.
  A poll that gets no answer is not waited for longer than 35 s. The failure says `stopped after 300 s at 42% of the
  run` and what to do: a longer `timeout`, or a shorter run.
- **An interrupted turn stops its run.** When the agent hangs up on a `kicad_sim` call (its turn was interrupted),
  the hub drops the call (`mcp.rs`), and a run that is out is stopped with `StopSimulation` (`ksim::Running`).
  `sim_e2e.py stop` checks it with the stand-in agent: the next turn's run is not refused as busy.
- **The server pool** (`docs/kicad-ipc.md`): two headless KiCads at once. Until the pool fix of
  https://github.com/BackplaneWorks/Backplane/pull/1182 is on main, a third project that asks for a server can have
  the one a long run is on stopped to make room: the run's call then fails with "KiCad closed the connection before
  answering" and is run again by the agent. With it, a server at work is never the one stopped.

### Memory

A run is bounded in what the hub reads, not in what ngspice computes.

| Bound | Value | What it does |
|---|---|---|
| Points read of each vector | 200,000 (`max_points`: up to 2,000,000) | KiCad thins the rest: of each stretch of the run it keeps the points where a signal read is lowest and highest (`sim-thin-minmax`), so no peak or dip is lost and the points are not evenly spaced. The answer's `thinned` says how many of how many were read and how; summaries and measures are of those. |
| Values a run may produce in KiCad | 5,000,000 (`max_run_points`: up to 1,000,000,000) | Points times the vectors ngspice saves, 8 bytes each in KiCad (`sim-run-points-cap`). KiCad stops the run there: the op fails with "the run reached its point limit", how far it was and what to do, and no numbers. With `signals` named only those are saved, so the same run produces fewer values. Counted with `.options interp` too (the computed points). |
| Vectors read | the op's `signals` and what its measures name | Nothing else is sent to the hub. |
| A transient's currents and powers | not saved unless a signal or measure reads one (`I(...)`, `P(...)`, a `#branch`) | `options: {save_all_currents: true}` keeps them. |
| `tstart` on a `.tran` run | `{run: ".tran 1u 10m", tstart: "8m"}` | ngspice stores nothing before it: the way to measure the end of a long run. |
| A `.tran` line that says 20 million points or more ((stop - start) / maximum step) | refused before ngspice | Not checked with `.options interp`, which keeps the print step's points. |

Measured (`sim_e2e.py big`, a debug hub): a transient of 2,000,000 points with two signals, thinned to 200,000,
moves the hub's memory peak by 136 MB; the test's bound is 150 MB. The hub holds a reply's vectors once (the reply is
handed on, not copied). Memory scales with the points read: `max_points: 2000000` is ten times that.

Not bounded by the hub: KiCad's own memory for a run that is not windowed (ngspice keeps every computed point of
every saved vector until the run ends; the 6.7 GB of 17 Nov was a 1.9-million-point run with `.save all` on a
vendor model). `tstart`, the currents default and the 20-million refusal reduce it, and from bp.13.2 KiCad stops a
run at `max_run_points` values (the table above), which is the hard limit.

## Ops

Parts go by reference. A signal is what the Simulator calls it (`V(out)`, `I(R1)`), a net name, or ngspice's vector
name (`onoise_spectrum`); a root sheet's net works with or without its `/`. `V(a)/V(b)` and `V(a)-V(b)` combine two.

| Op | What it does |
|---|---|
| `{models: true}` | The parts that would not simulate, each with why, its MPN, and a model found on this machine (below). `"all"` or references: every part's model as a short row. |
| `{model: refs, device, type?, params?}` | A built-in device (`R`, `C`, `L`, `D`, `V`, `I`, `NPN`, `NMOS`, `SW` ...) with its parameters, written as KiCad's model dialog writes it. |
| `{model: refs, lib, name?, pins?}` | A `.subckt` or `.model` of a file (path from the project, or absolute). `pins: {pin number: node}`; without it the pins go by name when the symbol's pin names are the subcircuit's nodes (`pins_by: "name"`), else by order, and the answer then lists the nodes to check. |
| `{model: refs, raw: {primitive, model, library?}}`, `{model: refs, clear: true}` | Raw SPICE; back to no model. |
| `{exclude: ...}`, `{include: ...}` | References (with `*`), a group (`connectors`, `mounting_holes`, `test_points`, `fiducials`, `mechanical`, `jumpers`), `"no_model"` (every part of the first five groups that has no model: never an IC), or `{ref\|lib\|value: pattern}`. Answers the parts it took. |
| `{import: {file \| text, url, licence?, as?}, to?, name?, pins?}` | Keeps a fetched model in `sim/models/` (below), answers its definitions and their nodes, and assigns it to `to`. |
| `{source: {type, pos, neg?, value?, params?, ac?, current?, ref?, at?, bom?}}` | A `Simulation_SPICE` source symbol between two nets (`neg` is GND unless given), with its model. Types: dc, sin, pulse, pwl, exp, am, sffm, trnoise, trrandom. Out of the BOM and off the board unless `bom: true`. |
| `{probe: signals}`, `{probe: {pin: "R1.2", name}}` | Signals join the saved analysis' traces and this call's runs. A pin gets a net label first, so an unnamed net has a name to read. |
| `{analysis: ".ac dec 20 1 1meg", signals?, tab?}`, `{analysis: true}` | Saves the analysis with the design: what the person's Simulator tab opens with. `true` reads what is saved. |
| `{run: ".tran 1u 10m" \| true, set?, signals?, measures?, waves?, directives?, options?, tstart?, max_points?, max_run_points?, retry?, netlist?, log?, timeout?, show?}` | Runs an analysis (`true`: the saved one, with its saved traces). Answers the operating-point values, the measures and one line per signal. |
| `{loopgain: "U1.2", run?, set?, directives?, waves?}` | A feedback loop's gain, cut at a pin in the netlist only (below). |
| `{sweep: "R1" \| "V1.dc" \| {param}, values \| from, to, steps?, log? \| series, run, measures, set?}` | One run per value; the measures as one table `{columns, rows}`. |
| `{tune: "R1", measure, target, from, to, series?, tol?, max_runs?, run, set?, write?}` | The value that brings a measure to its target. |
| `{case: name, directives?, set?, at?, fault?, limits?, note?}` | An operating point on the board: every modelled pin's current and each net's volts, kept for the Power panel (below). |
| `{stats: true \| {thread}}` | The log's totals (below). |

`set: {R1: "2k", "V1.dc": 3.3}` gives values for a run only (the fork's `overrides`): a part's value, or a parameter
after a dot. Sweeps and tunes use the same and change nothing. The schematic changes only by `model`, `exclude`,
`include`, `source`, `probe`, `analysis`, `import` with `to`, and `tune` with `write: true`.

### What a run answers

```json
{"run": {"analysis": "AC", "points": 121, "signals": {"V(out)": {"n": 121, "from": 1, "to": 1000000, "first_db": 0, "last_db": -55.96, "peak_db": 0, "peak_at": 1}},
         "measures": {"fc": 1591.2, "pm": 61.3}, "ms": 10}}
```

Vectors stay in the hub. `waves: true` (or a point count, 4 to 400) adds each named signal as columns of at most that
many points, `{x, y, of}` or `{f, db, deg, of}`: the first and last sample and the lowest and highest of each equal
part of the axis (equal in log f for a frequency axis), so no peak is lost (`ksim_wave::pick`). `netlist: true` adds
the netlist, `log: true` ngspice's console. With the person's KiCad holding the project a run is shown in its
Simulator tab (`show: false` leaves it); the runs of a sweep or a tune never are.

Each `directives` entry holds one data line such as `.options`, `.ic`, `.nodeset`, `.model` or `.param`.
The runtime validates local models referenced by `.inc`, `.include` and `.lib`, including files referenced by the schematic.
The `options` field accepts KiCad's netlist options (`{save_all_currents: false}` for a vendor model whose internals have no branch currents).

A transient that does not converge is run again (`ksim::RETRY`), each attempt on its own, the cheap ones first:

1. gear integration (`.options method=gear`);
2. looser tolerances with the default integration (`.options itl4=500 gmin=1e-9 abstol=1e-8 vntol=1e-5 rshunt=1e9
   reltol=3e-3`): what a vendor's switching-regulator model converged with;
3. gear with the looser tolerances (`reltol=0.01`);
4. the second again with a maximum step no longer than the print step, last because it makes the run longer.

The first that converges is the answer, with `needed` saying what it took, so the next run can carry it as a
directive. Rules:

- An attempt that converged is never run again, however long it took.
- An attempt that took 20 s or more before it failed is the last: the answer says `no further attempt: that one took
  97 s, and each of the 4 left would take as long`.
- An attempt the run's own directives already are (they set every option of it) is skipped.
- A sweep's and a tune's later runs start with what their first run needed.
- When none converges the failure's last line is `tried without success:` with each attempt, how it ended and how
  long it took (`gear integration: no convergence at t=1.5e-05 (near /sw) after 0.044 s`).

`retry: false` leaves it at one run. The log's `retries` lists the attempts.

### Loop gain

`{loopgain: "U1.2"}` cuts the loop at a pin (an op-amp's inverting input, a regulator's FB pin) for its runs only: the
fork's `breaks` takes the pin off its net in the netlist and the hub puts a voltage source in the cut and a current
source into the pin, both zero at DC, so the operating point is the closed loop's and nothing is left in the
schematic. Three `.ac` runs (neither source, the voltage, the current; the first is what the circuit's own AC sources
put at the cut, taken out of the other two) give the loop gain by Tian's method (`ksim_wave::tian`: voltage and
current injection combined, right at any impedance level and whichever side of the cut drives). The answer is
`{at, crossover, phase_margin, gain_margin, dc_gain_db, runs}`; a margin that does not exist is `"none: why"`;
`waves` adds the curve `{f, db, deg}`. `run` gives another sweep than `.ac dec 50 1 100meg`.

### Measures

`measures: {name: spec}`. A spec is `"corner V(out)"`, `"rms V(out) from=1m to=2m"`, `{"corner": "V(out)", ...}`, or
the rest of an ngspice `meas` statement after its name (`"TRIG v(in) VAL=0.5 RISE=1 TARG v(out) VAL=0.5 RISE=1"`,
`"ac WHEN vdb(out)=-3"`). The hub's own, by name (`ksim_wave::MEASURES`, the one table the tool's description is made
from): at, cross, min, max, mean, final, pp, rms, ripple, ripple_rms, peak, overshoot, undershoot, rise_time,
fall_time, settling_time, frequency, period, duty, dc_gain, corner, bandwidth, center, q, unity_gain_freq,
phase_margin, gain_margin, gain_at, phase_at, noise_rms. `from` and `to` window any of them.

Samples are joined by straight lines (along log f on a frequency axis), a phase is unwrapped first, a mean and an RMS
weigh each sample by what it covers (ngspice's time steps are uneven). Gains are dB, phases degrees, overshoot and
duty percent. A corner is -3.0103 dB under the DC gain (a low-pass), the high-frequency gain (a high-pass) or the peak
(a band-pass: `{low, high}`); `ref` and `drop` say otherwise. A phase margin is 180 + the phase of the loop gain at
unity gain; `inverted: true` for a loop gain measured with the feedback's inversion in it. A measure that cannot be
taken is `"failed: why"` in its place ("the gain never falls through 0 dB between 1e0 and 1e3 Hz: sweep to a higher
frequency").

The tests hold them to closed forms: an RC's corner, rise time `tau ln 9` and settling `tau ln 50`; a second-order
step's overshoot `exp(-pi z / sqrt(1 - z^2))`; a series RLC's centre, bandwidth `R / (2 pi L)` and Q; the margins of
`K / (s (1 + s/p))` and `K / (1 + s/p)^3`; `kT/C`.

### Sweep and tune

A sweep steps a part's value, a parameter (`"V1.dc"`) or a `.param` (`{param: "gain"}`) through `values`, a range
(`from`, `to`, `steps`; log-spaced over a decade or more) or a series between two values (`series: "E24"`). A step
that fails is a row of nulls and a line in `failed`.

A tune runs both ends of `from`..`to`, then false position between the points that bracket the target (Illinois; along
log x, and log y while both are positive, so a power law is met in one step), until the measure is within `tol` (0.1 %)
or `max_runs` (16). With `series` the two series values around the result are run and the nearer one answered (`exact`
is the unrounded value). `write: true` puts the value on the schematic. A target outside what the range gives is an
error that says what the range gives.

## Failures

A failed simulation is its op's result, not a tool error: `{run: {failed, problems}}`, the ops after it are not run
(`skipped`), what was written before it is saved. A failed run's numbers are never answered (ngspice has some for a
floating node: gmin's, not the circuit's). `problems` are one line each with what to do next (`ksim_parts::problem_line`,
from the fork's `problems`, else from ngspice's console, else the status in words), eight at most:

| Problem | Line |
|---|---|
| no model | `missing model for U3: assign one (model) or exclude it (exclude)` |
| library not found | `model library of U1 not found (...): give its path with model (lib), or import the vendor's file` |
| model not in library | `the model named for Q2 is not in its library (BC847): name one the file has (import lists them), or give another file` |
| pin mismatch | `pins of U2 do not match its model's nodes: give the map with model (pins: {pin: node})` |
| bad value | `a value or parameter of R4 does not parse (...): set it with model (params), or correct the part's value` |
| floating node | `node N003 floats: nothing sets its DC level. Give it a path to ground (a resistor, a source), or exclude what hangs there` |
| singular matrix | `singular matrix at out: a loop of sources or inductors, or a node with no DC path. Add a small series resistance or a path to ground there` |
| no convergence (transient) | `no convergence at t=1.5e-05 (near /sw): shorten the maximum time step (the third value of .tran), give edges a rise time, or add directives: .options method=gear reltol=1e-3` |
| no convergence (operating point) | `no convergence: the DC operating point was not found. Set starting voltages (directives: .nodeset or .ic), or ramp the supplies in a .tran with uic` |
| no ground | `the circuit has no ground (node 0): put a GND power symbol on the return net` |
| not annotated | `annotate the schematic first: parts without a number in their reference do not simulate` |
| undefined model | `the netlist refers to an undefined model or subcircuit mbr340: a model file names it without defining it. Add its definition (directives: .include of the maker's file that has it, or a .model line), or import that file` |
| no code models | `ngspice's XSPICE code models are missing in this KiCad: parts that need them (digital, some vendor models) cannot be simulated here` |
| no AC source | `the input source has no AC value (v1): give it one (set: {"V1.ac": 1} for this run, or model params ac=1)` |
| another run | `a simulation of this project is running (the person's, or another agent's): this one was not started. Ask again when it ends` |

ngspice's console is in the answer only with `log: true`.

## Fault recipes

What a short, an overload or a reversed supply does is asked with the ops above: the fault is a run's `directives` (a
resistor, a switch or a current source on a net) or a `set` value, so the schematic never holds it. The recipes are in the
`kicad-sim` skill, `deploy/skills/kicad-sim/references/faults.md`, with what to check first (models, the supply's
resistance, breakdown voltages) and how to report. A part without a model makes a recipe's run fail with the line that
names it, never a number.

### Cases on the board

`case` (`Sim::case`, `cases.rs`) puts a 0 V source in every pin that has a model and a pad on the board, runs `.op`, and reads each net's volts and
each pin's amps. A device of the `directives` says with `at: {device: [pad, pad]}` where it touches the board. The currents must add up to zero on
every net (within 1 % of what flows): otherwise something is connected that the board was not told of, and the case is refused with the net's name.
A net at a voltage that no current holds there is named in `warnings`: behind a part that blocks, only leakage decides its volts.

Only these numbers are kept (`cases` in `<home>/mgmt/power/<digest>.json`, at most 12, the same name replaced). The copper of each net is solved with
them whenever the board changes (`kicad-copper.md`), currents that go back to the supply below zero. Each net is lifted to the volts the simulation
gave its pads. The copper's own resistance is not in the simulation: in a short of a few milliohms it lowers the real current.

The first case without a `fault` is the healthy circuit. `limits` need a `source` and a part that has a model; what is past one is marked on the board
and in the panel (`MANAGEMENT.md`, "Power"). A case made before the schematic was last changed is shown as old. It is a steady state: no melting
fuse, no part failing open, no heat acting back on the circuit, unless a model has it.

### A circuit at work

`case` with a `run` (`".tran 1m 2.4"`, `tstart` where the stretch begins) keeps a transient in place of the steady state (`cases_run.rs`). Of its points
at most 48 instants are kept, each where the signals are farthest from the straight line between those already kept; a run in which a signal still
strays more than 15 % of its unit's span is refused, and a shorter stretch is asked for. Choose one the eye can follow, a period or two of what it does:
the page plays it over and over, slower than it is when it is short, and says how many times slower.

- `mgmt.power.run {project, case, kind}` (`kind`: `voltage` or `current`) solves the copper at each distinct state and answers the film the desktop's
  SexyRendr plays: the volts or the current along the real tracks. The web and the phones do not play it.
- `lamps: [{part, amps, source}]` is the current an LED's datasheet gives its light at. An LED (by its footprint's name) without one is taken to shine
  fully at 20 mA, which is an assumption and is said beside the film. How bright that looks is an illustration; the current is the simulation's.
- The limits are judged at every kept instant and the worst is told. The panel's volts and currents are those of the instant the most flows at.
- The heat of a run is by the mean power of the stretch, over every point of it, as if it went on so. A power-up that happens once is not that.
- Firmware is not run in a `run`. The pins of a programmable part are given as sources in `directives`, and `note` says so. While the parts are worked,
  an ATmega328P runs its own ("A program on a chip", below). A part without a model stands still and is named.

### Parts that are worked

"Work the parts" in the Power panel runs a case's circuit without an end while a person presses, turns and unplugs its parts in SexyRendr, on the
desktop. The web and the phones do not show it.

- What a hand does to a part and what that joins is one table (`acts.rs`, `of`): `press` springs back, `throw` stays, `turn` goes from 0 to 1, `plug` is
  the connector a supply of `directives` comes in by (`at`). It goes by KiCad's symbol, else by a footprint that names the kind. A part whose pins are not
  known is named in the case's notes and is not worked: a guess would close a circuit that is open. Such parts need no model, excluded from simulation or not.
- The hub starts itself again as `backplane-hub --live-sim` (`livesim.rs`), which loads the ngspice that comes with KiCad and runs a transient no
  faster than the clock. Where each part stands is a source it asks for at every step. A computer that cannot keep up is said to be slow, and how much.
- `mgmt.power.live {project, case, do: start | set | next | stop, n, to, since}`: `start` answers the copper with its nets, `set` puts part `n` at `to`,
  `next` answers when there is something newer than `since`, or after 3 s. A circuit nobody asks about for 12 s is stopped.
- What the renderer shows is each net's volts and each LED's light by its current. The heat is not worked out live, and no limit is judged.

| Value | Taken | Source |
|---|---|---|
| closed contact | 0.1 Ω | Omron B3F (Cat. No. A070): contact resistance 100 mΩ max., initial |
| open contact | 100 MΩ | the same: insulation resistance 100 MΩ min. at 250 VDC |
| a cap's way in | 0.25 mm | the same: pretravel 0.25 +0.2/-0.1 mm |
| a potentiometer's turn | 280° | Alps RK09K: total rotational angle 280°±5° |
| wiper's direction | clockwise goes from pin 1 to pin 3 | an assumption |
| a potentiometer's end | 0.1 % of its whole | an assumption |
| a voltmeter on each side of a contact | 10 MΩ | an assumption: without it a net let go of shows the volts that leak through 100 MΩ |

The first four are taken for other makers' parts too, and there they are assumptions. Contacts do not bounce here; a real one does (B3F: 5 ms max.).

### Parts that answer

What a part does with its current is told by its model, by a node inside its `.subckt` (`acts::answers`): `bp_arm` (a relay's armature, 0 to 1), `bp_tone`
(Hz), `bp_rpm`, `bp_open` (1: a fuse has melted), `bp_reg` (a regulator: 0 its input is too low, 1 it holds its output, 2 it is at its current limit, drawn in
the colour of a part past its limit, 3 it is too hot and holds back, drawn as a fault), `bp_degc` (its junction), `bp_rail` (an amplifier: 1 as high as it goes, -1 as
low, 0 in range), `bp_out` (1 an output that is high). A node ending in `_a` or `_b` is told of that half (`U3A`, `U3B`). Any model can have one. The bar says it in words, a melted fuse is drawn in the colour of a fault, and
a tone is played at its pitch, one at a time, as loud as the notifications are set (Linux by `paplay` or `aplay`, Windows; not on a Mac yet).
`deploy/skills/kicad-sim/references/answering.lib` has the models, each with its source:

| Part | From its maker | Checked in ngspice | Assumed |
|---|---|---|---|
| LEDs: Stanley EFR5365S red, FY3863X yellow, OptoSupply OSUB3131P blue, OSWT5111A white | the diode law with a series resistance, fitted to measured points (Bee Technologies' device modeling reports) | at most 25 mV off the points | blue below 1 mA; white was measured at 40 °C |
| Omron G5LE-1 DC5 | coil 63 Ω, operates at 75 %, releases at 10 %, 10 ms and 5 ms at most, 100 mΩ, 100 MΩ (K100-E1-06) | pulls in 9.5 ms after 5 V | the limits stand for the values; no coil inductance |
| Multicomp Pro ABI-009-RC | 6 V, 4 to 8 V, 30 mA at most, 2300 ± 300 Hz | sounds from 4 V | draws its most, evenly with the volts |
| Mabuchi RE-140RA-18100 | 3 V: 10900 r/min and 0.16 A free, 2.04 A held still | 10900 r/min, 0.160 A | 0.1 s to come up to speed; nothing on its shaft |
| Littelfuse 0451.500 | 0.42 Ω, melts at 0.0795 A²s, holds 100 % for 4 h, opens within 5 s at 200 % | 3.4 A opens it in 7 ms | 150 % is the most it holds for ever |
| Green LED, 5 mm InGaN | no maker's table was found: ten points one person measured on a LED with no name (sci.electronics.design) | at most 16 mV off; 3.21 V at 20 mA, where Avago HLMP-HM65 says 3.2 V typical | the curve's shape is that one LED's |
| 1N4148, 1N4007 | Diodes Incorporated's SPICE parameters | 0.74 V at 10 mA (1N4148W's sheet: 0.855 at most), 0.92 V at 1 A (1 V at most) | |
| 1N5819 | the most its sheet allows (onsemi 1N5817/D): 0.34, 0.6 and 0.9 V at 0.1, 1 and 3 A | 0.341 V, 0.600 V | the limits stand for the values; under 0.1 A it is a guess. The maker's SPICE model breaks the sheet's limit and is not used |
| BZX84C5V1 | Diodes Incorporated's model, made one diode | 5.10 V at 5 mA, 4.79 V at 1 mA | |
| 2N3904, 2N3906 | the SPICE parameters in Fairchild's datasheets | 2N3904: 0.09 V at 10 mA with 1 mA of base (0.2 at most), gain 160 at 8 mA; 2N3906: 0.06 V (0.25 at most) | |
| 2N7000 | the typical values of onsemi NDS7002A/D | 2.03 V at 1 mA (2.1), 1.20 ohm at 10 V, 1.80 ohm at 4.5 V | leaks its most, 1 µA at 48 V. A real one's threshold is 0.8 to 3 V |
| L7805C, AMS1117-3.3 | output, dropout, own draw, limit (ST DocID2143, AMS) | 4.99 V at 0.5 A and 3.30 V at 0.1 A; follow the input under 7 V and 4.4 V; limits 1.82 A with 9 V in and 1.1 A | the dropout at 1 A at every current; 10 µs to answer |
| Their heat | L7805: 50 °C/W to the air, 5 to the tab (ST), off at 150 °C (TI LM340, SNOSBT0L). AMS1117: 90, 15 and 165 °C (AMS) | L7805 with 9 V in and 1 ohm on its output: held back after 3.5 s, near 150 °C | one mass, its package's weight (MCC) as copper or the like: 0.743 and 0.0447 J/K; no heatsink, air at 25 °C. A real one goes off and on again round its limit; the model settles on it |
| NE555 | TI SLFS022K: thresholds at 1/3 and 2/3 of the supply, 1.7 V lost when high, 0.15 V at 8 mA when low | 1.50 Hz with 1k, 47k and 10 µF, where the sheet's formula says 1.52 | the drop when high is that at 100 mA at every current |
| LM358 | TI SLOS068AB: gain 100000, 0.7 MHz, 0.3 V/µs, tops 1.5 V under the supply, 40 mA out and 20 in | a follower at 1 V gives 1.00 V | nears its limits evenly; no offset, no bias current |
| LM393 | TI SLCS005AH: 0.13 V at 4 mA, 1.3 µs | 0.130 V at 4 mA | takes 6 mA at most (what the sheet assures); no offset |

A diode, a bipolar transistor or a MOSFET with a plain `.model`, whoever wrote it, needs no node: `acts::devices` finds it and livesim tells what it does from the
volts of its pins and its amps. Under 0.1 mA it is said to block or to be off (an assumption: what a small part leaks is far less).

Resistors and capacitors need no model either. A resistor is told only past the watts it bears, drawn past its limit: what its value states (`1R 2W`), or by its footprint
(chips: Vishay document 20035; through-hole: Yageo CFR). A footprint that is not known says nothing. A capacitor of 100 µF or more tells what it is charged to
(under that it is over before it can be followed, an assumption); any from 1 µF is told when it is past the volts its value states (`10uF/16V`), or when a polarized one
is charged backwards by more than 1 V (Nichicon's technical notes).

| It says | When |
|---|---|
| conducts, blocks | a diode with its anode over its cathode; else |
| holds | a diode in reverse past 0.8 of its model's `Bv` (a zener) |
| fully on | a bipolar transistor with both junctions forward biased (VCE under VBE); a MOSFET with VDS under VGS - VT (Sedra and Smith, Microelectronic Circuits) |
| partly on | in between: it amplifies, and warms the most |

A part inside a `.subckt` with no `bp_` node only tells its amps. A melted fuse stays open until the page is closed and opened again. A case keeps its model files' text, so it can be worked after its project has moved.

### A program on a chip

A case with `programs: {U1: "firmware/blink.hex"}` (or `{U1: {file, mhz}}`, 16 MHz without it) runs that program while its parts are worked: the compiled one, as the
Arduino IDE's "Export compiled binary" or `avr-objcopy -O ihex` writes it. The part has the model `MCU_ATMEGA328P` of `answering.lib` (the chip of an Arduino Uno, the
only one so far). A 128 x 64 display with an SSD1306 on its SDA and SCL is `SCREEN_SSD1306_3C` or `SCREEN_SSD1306_3D`, by its address.

- The chip is emulated in the hub (`native/host/crates/bp-avr`, written from Microchip's DS40002198 and DS40002061): every instruction by its clocks, the ports
  and pin interrupts, timers 0, 1 and 2 with their PWM, the converter, the serial port's sending, the two-wire bus and SPI as master, the EEPROM. It was run beside avr8js, an open
  emulator, over 200,000 random instructions; where the two differ the manual was followed. Not there: the watchdog, writing the flash, what the serial port
  receives, input capture, answering as a slave on the bus.
- ngspice and the chip go together (`chips.rs`): at each step ngspice says the volts of the pins and how far it means to go, the chip runs that far, and the step is
  cut to end where a pin of it changes. Changes closer than 2 µs are one. The volts and amps on the page are the mean since the picture before, as a meter reads PWM. A pin is a resistor to the supply or to ground, so what hangs on it loads it.
- A pin hears high over 0.6 of the supply and low under 0.3, and between them what it heard before. The chip starts 65 ms after its supply passes 2.7 V, and forgets when it goes.
- The bus is not worked wave by wave: a byte takes its time, needs both wires held up, and reaches the display on the same two nets.
  The display understands the SSD1306's commands but for scrolling by itself, and shows nothing until its charge pump and its panel are turned on, as the real one.
- The page says that the program runs and the last line it sent over its serial port, and when a pin gives more than the 40 mA it bears (drawn past its limit).
  What the display shows is drawn on its glass in the 3D, for the footprints `Display:Adafruit_SSD1306` and `Adafruit_SSD1306_No_Mounting_Holes`.

| Part | From its maker | Assumed |
|---|---|---|
| ATmega328P | a pin loses 0.8 V giving and 0.9 V taking 20 mA at 5 V and 85 °C at most; its pull-up 20 to 50k; draws 5.2 mA at 8 MHz | those limits stand for the values, 35k, twice the draw at 16 MHz; the clock is the case's, whatever is on XTAL1 and XTAL2 |
| SSD1306 display, as Adafruit's 938 | 3 to 5 V, about 20 mA while it shows; address 0x3C or 0x3D | 10k to its supply on each wire; the draw does not follow how many dots are lit; starts by itself, as the module's own reset does; how bright it looks is an illustration |

Inside a model `GND` is ngspice's node 0, wherever it is wired: a model's ground pin needs another name (`VSS` here), or what flows there is missing at its pad.

### A fault, a step at a time

Each case with a fault has `steps` in its row (`cases::steps`): the healthy board, the volts the fault leaves, the current it draws, what passes a
limit, how it warms, and what a hand can touch. Each names the case and the map to show and what to say beside it, before and after. Each is the
settled board, not a moment of the change.

### What a hand can touch

`mgmt.power.map {case, kind: "touch"}` marks each part `ok`, `near`, `hot`, `volts` or `unknown` (`cases::hand`), by the temperature it settles at and
the most volts of its pads to ground:

| Limit | Value | Source |
|---|---|---|
| hot | over 51 °C | CENELEC Guide 29, table A.1 (after EN ISO 13732-1): bare metal, contact up to 1 min. Ceramic is 56 and plastic 60; the metal's is taken for every part, as a finger touches its leads |
| volts | over 60 V dc | IEC 60364-4-41, 414: extra-low voltage in dry places |
| near | within 10 °C of hot, or over 15 V | 10 °C is an assumption, for what the estimate may be off by; 15 V dc is IEC 60364-4-41's for places that are not dry |

Where the solder melts the film ends with the rest still warming: then no part is called `ok` or `near`, and a temperature is only what it had come
to (`more`). A part that nobody simulated is `unknown`, unless its neighbours alone bring it over 51 °C. It is an estimate for adults, not permission to touch a live board: a
capacitor keeps its charge, and a hand can short what it touches.

### Cases on the schematic

The same case is painted on each sheet (`cases_sheet.rs`, `sheets` of `mgmt.power.map`): the wires by the volts of their net, or by the amps through
them with an arrow the way the current goes, and the same marks. Which wires are one net is what the viewer's light goes by (`schematic::ties`); its
name and its currents are those of the pins the case has. A wire carries what the pins past it take. Where wires make a loop, or two labels of one
name join them, a schematic has no copper to say how the current divides: it is shared as if each wire resisted by its drawn length, which is a
drawing's convention and not a measurement. A net whose pins on the sheet do not add up leaves by its one sheet pin or global name; with none, or
with several, its volts are shown and its currents are not. Wires with no modelled pin stay unpainted. A sheet used more than once shows its first
use. A case made before the schematic was last changed is not painted on it.

## Models

Where a model for a part without one is looked for, in order (`models` answers what it found as `found`, with where
it is from):

1. the symbol's own Sim.* fields (KiCad's; when they name a file or a model that is not there, the rest is tried for it);
2. the project's folder: `*.lib`, `*.mod`, `*.cir`, `*.sub`, `*.spice`, `*.sp`, `*.model`, `*.ckt` in it and under
   `sim/`, `models/`, `spice/`, `lib/` (`ksim_parts::scan`), matched by the part's MPN, value, library entry and
   Sim.Name (`name_fit`: the same name, or one starting with the other: LM358DR and LM358);
3. KiCad's bundled library and ngspice's built-ins: passives and sources are inferred by KiCad itself; ideal devices
   are a `model` with `device`;
4. the Backplane KiCad Library shipped with the runtime (`share/kicad/backplane-library`), scanned the same way;
5. the maker's site, by MPN. This step is the agent's: it finds the file and gives it with `import`.

`import` writes the file as it came to `sim/models/<name>` and `<name>.source.json` beside it: `url`, `licence` (the
source's licence line; "not stated by the source" when none was given), `fetched_at`, `sha256`, and the definitions.
The answer's `warnings` name what ngspice would misread in a file written for PSpice: a number with an ampere unit
stuck to it (`1Adc` is read as 1 atto) and a device naming a `.model` the file does not define. A web page saved in place of a model (a login or licence page), an encrypted model and a binary are refused in words
that say to ask the person.

The rule, in the tool's description, the prompt and `models`' answer (`ksim::VENDOR_RULE`): find the maker's model by
default; when the maker has none, or getting it needs a login, a licence acceptance or a purchase, stop and ask the
person, naming the part and what was found; never a generic or another part's model in its place without their word.

## The log

One JSON line per op in `<home>/logs/sim.jsonl` (`ksim_log.rs`), and one per turn that simulated:

| Field | |
|---|---|
| `at`, `thread`, `turn`, `path` | When (ms), who, the turn (the time it started), the schematic. |
| `op`, `ok`, `error` | The op; whether it could be done; why not. |
| `runs`, `analysis`, `status`, `points` | Simulations it ran (a sweep's and a tune's are many), the first one's analysis and points, the first status that is not `SIM_OK`. |
| `timings` | The fork's `netlist_ms`, `load_ms`, `run_ms`, `total_ms`, summed over the runs. |
| `ngspice_ms` | `load_ms + run_ms`. |
| `hub_ms` | The op's wall time in the hub. |
| `problems` | A failed run's lines. |
| `retries` | What a transient that did not converge was tried again with. |
| `lookups` | `models`: per part the names tried and what was found (`from`: project, library, kicad; none found is `[]`). `import`: `{stored, url, from: "vendor"}`. |
| `bytes` | The size of the op's answer as the agent got it. |
| `kind: "turn"`, `tokens`, `cost_nusd`, `context` | The turn's line, written at its end: the turn's tokens (input, cached and output) and cost from the provider's usage, joined to its ops by `thread` and `turn`. Null when the provider reported none. |

`{stats: true}` (or `{stats: {thread}}`) sums it: per op its count, runs, failures, times and answer bytes; the failed
statuses; where models came from; and per turn its actions, runs, bytes and tokens. A benchmark reads the file itself
or asks `stats`.

## Tests

`cargo test ksim`: the measurements against closed forms, the tune search, model files, failure lines, and every op
against a stand-in KiCad that solves an RC and a divider in closed form. Against a real headless KiCad:

```sh
bun test/kipc_bench/hub.mjs <backplane-hub> <runtime with sim-run and sim-safe-deck> <port> WORK &
python3 test/kipc_bench/sim_e2e.py run WORK      # then: touch WORK/stop
```

The tasks `fault` and `faultu` run the fault recipes as the skill has them, on the circuit they are written for: the first
against the circuit solved in the test, the second with a regulator that has no model.

The crowd tasks (below) are run by name, `sim_e2e.py run WORK crowd`: they pass only with the pool fix of #1182.

It generates five small schematics (an RC with a connector, a test point and an op-amp without a model; a divider; a
series RLC; two capacitors in series; a two-pole loop of two controlled sources), drives every op through the MCP tool as a stand-in agent's turn and checks the
numbers against closed form, the saved files, and the log's lines. Two more tasks are about load: `big` (two million
points: the answer, the `thinned` line, the hub's memory peak, `tstart`) and the crowd `slow`, `busya`, `busyb`
(three projects at once: a 40 s transient ends with its numbers while the other two are answered without a failure).
