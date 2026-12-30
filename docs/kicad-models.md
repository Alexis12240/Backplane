# The parts' 3D models

The 3D view draws each part with the model its footprint names on the board (`(model ...)` in the `.kicad_pcb`), so a part looks as good as that file.
The 3D models panel (`docs/MANAGEMENT.md`) finds the parts whose file is absent or too plain, and puts a better one on. It never draws a shape of
its own and never changes a model without a press. The code is `native/host/src/kicad/partmodels.rs` (the rules) and `modelpanel.rs` (the panel).

## Grades

| Grade | What it means |
|---|---|
| `none` | the footprint names no model that is shown |
| `missing` | it names one, and the file is not on this machine |
| `simple` | the file is there and is little more than a box |
| `generic` | one of KiCad's library: the package, not the maker's part |
| `own` | any other file: the project's, one inside the board, or a library of the person's |

- **Simple** is counted, not judged by eye: 8 faces or fewer, or fewer than 6 plus one a pad. A box has 6 faces, and a body whose leads are
  drawn has more than one a lead. Faces are `ADVANCED_FACE` and `FACE_SURFACE` in STEP, polygons in VRML. **The 8 is ours, not a standard**: in
  the 7,251 STEP models of KiCad's library the median is 175 faces, and the plainest that still look like their part (a disc on two leads) have 9 or 10.
- `own` says whose file it is, not that it is the maker's or that it is right: nothing in a STEP file proves either.
- Test points, holes, fiducials, logos, parts not fitted, what is left out of both the BOM and the placement files, and footprints with no reference number are left out.

## What is offered

1. A STEP or VRML file in the project's folder (4 folders down) whose name has the part number in it, for any grade. The part number is the
   schematic's, else the value when it is written like one (`TYPEC-305-ACP16H458`).
2. For the first three grades, KiCad's library: the model of the footprint's name, of the missing file's, or the only one with the part number in its name
   (KiCad names many connectors so). It must have more faces than the one there.

The hub downloads nothing. "Ask the agent" asks for the maker's STEP from the maker's own site, saved unchanged as `3dmodels/<part number>.step`,
with its page and its terms of use; the panel then offers that file. "Search the web" opens a search, and "Choose a file" takes a file from the person.

## Where it goes

- A file from outside the project is copied into `3dmodels/` beside the board, never over another, and named `${KIPRJMOD}/3dmodels/...`, so that the
  project opens the same elsewhere.
- KiCad's own model of the footprint's name goes at the footprint's origin, as KiCad's libraries have it; one of the missing file's name goes where that was.
- Any other is **seated by its size**: of the six ways to lie down or stand up, the one whose outline is closest to the part's (its fab outline, else its
  pads), centred on it, its lowest point on the board (a part with pins through the board keeps the height it was drawn at when it reaches below the board).
- The panel then says the model's size and the part's. When the model is smaller than the outline or larger than outline and pads by more than a quarter
  it says that it may be another package. **Which end pin 1 is at cannot be told from the shape**: the panel asks to check it, and turns it a quarter a press.

## The change

KiCad writes the board (`GetItems` and `UpdateItems` on the footprints, through `kicad_edit`), as one commit of the thread, and the saved file is read
back: an answer says "saved" only when the file has the model. The first model a part had is kept in `<home>/mgmt/models/<digest>.json`
until "Put back". A KiCad newer than the one that saved the board writes its own file format, as with any save.

## How finely a part is drawn

- A part's mesh goes out in 0.1 µm integers and its placement takes them to the board's 10 µm (`pcb3d/stream.rs` `FINE`). On the board's own
  grid the rounded edges of an 0402 or an oscillator collapsed or turned over.
- Each face of the STEP is shaded by itself, so a flat lid stays flat beside its rounded edge.
- The apps take a fixed number of triangles for a board and its parts (`APPS_TRIS`). A part goes as it was meshed while it fits (`fits`); else
  as a coarser copy that stays closed (`coarser`); else as a box. A board with more than 40 parts leaves 1,500 triangles
  for each of them (`board_budget`), and has 380,000 to 540,000 of its own.
- A board's own shapes lose the points they do not need, 3 µm at most (`geom::spare`), and are cut into Delaunay triangles. A triangle with no
  face left on the wire's 10 µm grid is not sent (`drawn`): some GPUs painted such a needle over the silkscreen, as a faint line across the board.
- When the raised edges of the tracks do not fit at the finest detail, curves go a little coarser first (`mesh::raise`, 8 µm, then 15 µm).
  Only a board that is over even then draws its mask flat: KiCad's `video` demo (175 parts), of eight of its demos.
