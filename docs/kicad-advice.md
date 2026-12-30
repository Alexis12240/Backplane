# What to improve (the Power panel's `advice`)

The panel's value has `advice: {rows, more}`, the worst first, or `{working: true}` while the hub looks (`kicad/advice.rs`, and the heat's in
`kicad/thermal_advice.rs`). It is worked out last, in a call of its own, from what the panel already shows: the nets asked about, the simulated
cases and the board's temperature. Without any of those there is no `advice`. Nothing is changed on the board by it.

A row is `{id, kind, ref | net, case?, at?, tone, say, do, source, ask}`: `say` is what is wrong, `do` what helps, both sentences of the catalog
(`kicad.said.advice.*`), `ask` the request that has the agent do it. A press shows the part or the net (`mgmt.power.show`).

| `kind` | When | What it says to do | By |
|---|---|---|---|
| `wide` | a track or via carries more than its limit, in a net asked about or the circuit as it should be | the width that stands it, or how many vias | IPC-2221 and IPC-2152, 10 °C over the air (`docs/kicad-copper.md`) |
| `rate` | a part meets volts it does not stand in any case, or amps in the healthy one | a part for 1.25 times as much | the limit's own source; the 1.25 is assumed |
| `stop` | a fault takes a part or the copper past the amps it stands, and no fuse is in the case | the fuse for the part that gives the power, or a current limit when no fuse would open | a fuse carries at most 75 % of its rating and opens within 2 minutes at 200 % [1]; IEC 60127's ratings |
| `cool` | a part that makes heat is within 10 °C of its limit, or over it | copper on both faces, else a heat sink (a part with a tab) or fewer watts | the board worked out again with it; a heat sink by (limit − 10 °C − air) / watts |
| `age` | an electrolytic is warmed by others, and a place on the board gives it 1.7 times the life | the nearest free place | life doubles every 10 °C less, down to 40 °C [2]; the board worked out again with it there |
| `sense` | a temperature sensor is 1 °C or more over the air | the nearest free place, or a slot | 1 °C is up to 5 % of humidity [3]; slots and planes [4] |
| `lost` | a load loses over 5 % of its supply on the way | how much wider the tracks | Ohm's law; the 5 % is assumed |

What it does not know: whether the tracks still reach a part that moves, whether other copper is in the way of a square under a part (it says
what the square would do, not that it fits), and how fast a part fails before a fuse opens. A sensor is known by its value (`SHT4x`, `TMP1xx`,
`LM75`...) or by its footprint's library.

## Sources

1. [Littelfuse, Fuseology Design Guide](https://info.littelfuse.com/hubfs/Fuseology%20Design%20Guide.pdf): at most 75 % of the rating at 25 °C; at 200 % at most 2 minutes, up to 30 A.
2. [Nippon Chemi-Con, technical note](https://www.chemi-con.co.jp/products/relatedfiles/capacitor/catalog/al-technote-e.pdf), 5-2: half the life for each 10 °C more, about from 60 to 95 °C; 40 °C at the least in the sum.
3. [Sensirion, SHTxx design guide](https://mouser.com/pdfDocs/sensirion-ht-design-guide.pdf), 3: at 90 % humidity 1 °C is 5 % of it; heat comes through the board.
4. [TI SNOA967](https://ti.com/lit/snoa967): a slot about the sensor, no solid planes to it.
