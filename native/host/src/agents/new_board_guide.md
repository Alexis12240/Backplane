# A new small board, start to finish

For one sheet, up to about 60 parts, on 2 or 4 layers. It carries the KiStack rules such a board needs, so the skills need not be read. Read the KiStack layout-placement and layout skills first when the board has an RF matching network, a switching regulator with external switches or over 1 A, DDR or other controlled-impedance buses, mains or high voltage; the kicad-schematic-capture skill when the schematic needs several sheets.

Every call and every file read makes you read the whole conversation again. Put everything that does not depend on an answer into one turn, write plans inline (no script, no file), and do not read back what an answer already says.

## 1. Parts: one turn
Together in one turn: `kicad_edit {ops: [{pins: {symbols: ["ESP32-C3-WROOM-02", "USB_C_Receptacle_USB2.0_16P", "AP2112K-3.3", ...], brief: true}}]}` (no path; a name without its library is looked up) and the pcbparts searches for the parts that need a real MPN (ICs, modules, connectors). Ordinary resistors and capacitors need no search: give the value, 0402 to 0805 by rating, and a common MPN you know, or none.
Take the circuit from the datasheets: every supply pin decoupled, strapping and enable pins held, USB-C CC pins with 5.1k each, ESD on a connector a person touches, regulator capacitors as its datasheet asks. Say at the end what you assumed.

## 2. Schematic: one call
`kicad_edit {path: "<project>/boards/<name>/<name>.kicad_sch", create: true, ops: [{plan_apply: {plan, expect}}]}`
- plan: `{title, rev, blocks: [{title, color, parts: [{ref, lib, value, fp, mpn}]}]}`. One block per function, the main part with the small ones that serve it. lib "R", "C", "L", "D", "LED", "FB" are the small standard symbols, fp "0402" ... "1210" their footprints; any other part gives "Library:Name" (fp can be left out when the symbol names one). `near: "U1"` puts a part with that one's drawing.
- expect: the netlist, one net per line, `NAME: REF.PIN REF.PIN ...`, a pin by number or name: `+3V3: U2.VOUT U1.3V3 C3.1`. A name that stands for several pins takes them all.
- Name rails as rails (+3V3, +5V, VBUS, VBAT, GND): they get power symbols. Pairs end in _P and _N (or DP, DN), buses share a prefix (I2C_SDA, I2C_SCL): they get a colour.
It draws the sheet (wires, power symbols, local labels, no-connects, flags), refuses with everything that is wrong at once, and answers KiCad's ERC. `unconnected` lists the pins you left on no net: check that you meant each one. Then look at it once: `{ops: [{render: {}}]}` in the same turn as step 3.

## 3. Board: placement in one call
`kicad_edit {path: ".../<name>.kicad_pcb", create: {layers: 2, size: [w, h]}, ops: [{import_netlist: true}, {netclass: {...}}, {place_board: {...}}]}`
The outline's top left corner is at [100, 100]. Size: about 2.5 times the area of the parts.
- place_board.at: connectors, buttons, modules and sensors at an edge: `{J1: "left", U1: "right", SW1: ["bottom", 12]}` (the connector's mouth and the module's antenna face out; the number is mm along the edge). A radio module's antenna goes to an edge or corner away from the USB connector and the regulator, with nothing under or beside it.
- decaps: every capacitor of a supply pin, `{"C3.1": "U1.1"}`, the smallest value at the pin. near: `[["C1.1", "U2.1", 2, 3]]` for regulator input and output capacitors, CC resistors, pull-ups, crystal (2 mm, nothing between), ESD between the connector and the chip. pairs: USB, `[["J1.A6", "U1.14", "J1.A7", "U1.13"]]`.
- A temperature sensor sits away from the regulator and the processor; keepouts keep parts off an area.
- netclass: power nets wider (0.4 mm or more, by current), signals 0.2 mm, clearance 0.15 to 0.2, vias 0.6/0.3. With a USB-C connector or another part whose pins are 0.5 mm apart or less, give the Default class too: `{netclass: {name: "Default", track_width: 0.2, clearance: 0.15, via_diameter: 0.5, via_drill: 0.3}}`; at 0.2 mm the tracks between its pins do not fit.
The answer gives each capacitor's distance (`decap_mm`) and what is past its target. Look at the board once: `viewer_render`. Not good: send place_board again with other anchors or links, not part by part, before any copper.

## 4. Copper: one call
`{ops: [{route: "*"}, {add: [{zone: {net: "GND", layers: ["F.Cu", "B.Cu"], outline: [[100, 100], ...], pad_connection: "pth_thermal"}}]}, {add: [{text: {text: "GND", at: [x, y], layer: "F.SilkS", size: 1}}]}]}` (pin names beside connectors, the board's name)
Route everything before the pours. No copper under an antenna: a zone outline that stops short of it. `route` says what it left open: free room and route those nets again with `ripup: true`. What counts is zero errors and nothing unconnected in the answer's `check`, which is KiCad's DRC; `check.cosmetic` is silkscreen only and needs no more calls. A new `starved_thermal` and a module whose own thermal vias are under the board's smallest drill (`drill_out_of_range`) come with their `fix`: send it as given, all of them in one call.

## 5. Look once and finish
One `viewer_render` of the finished board (top, bottom, 3D). Fix what is wrong electrically or mechanically; leave taste. Then answer: what the board does, the choices you made for the person, ERC and DRC as KiCad gives them, and what to check before ordering.
