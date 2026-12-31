# Canvas surface and camera presentation

## What the parts are made of (web and desktop)

The hub says what each surface of a part model is made of, and the 3D views light it by that: tinned and steel metal, gold, copper, aluminium,
moulding compound, plastic, a capacitor's sleeve, dipped and lacquered coats, ceramic, ferrite, glass, an LED's lens, ink, solder mask.
`native/host/src/kicad/pcb3d/looks.rs` reads it from

1. the colour: the ones KiCad's own library paints its models in are known by name; any other is a metal only when a metal can have it (a saturated
   yellow or orange has next to no blue, which gold and copper do have);
2. the kind of part, from the model's file name, else the reference: one blue is a sleeve on an electrolytic and a housing on a connector;
3. where the colour is: a grey that is most of a housing standing on leads of another metal is a grey housing.

It is for the eye only. No calculation reads it, a model file does not say its materials, and a maker's own colours can be taken for another
material. The shape and the detail of a part are its model's.

A part frame carries it as `looks`: six bytes a colour, the colour's four and sixteen bits (roughness 5, metal 3, clear coat 3, grain 2, light let
through 3; 0: not said). `solid3d.ts`, `solid.wgsl` and `raster.rs` have the same light for it (`gpu_and_cpu_agree` holds the last two together).
Without `looks` (the board itself, an older hub) a surface goes by its colour alone, as below. The phone apps do not read `looks` yet and go by the
colour.

## The picture: moving and left still (web and desktop)

Both are lit by one studio (`web/src/viewers/studio-light.ts`): softboxes far enough away to be directions, over a dim room, on the side of the board that
is looked at. The studio is made up in the shader, not a photograph. What a surface is to light is one text too (`surface.ts`), and so is the tone
(`tone.ts`: Khronos' PBR Neutral, then a little contrast; the backdrop and a heat scale's colours come out as the colours they are).

**While it moves** (`moving.ts`, `solid3d.ts`): three lamps throw soft shadows, wider the farther the thing that throws them (four 2048 maps, drawn again
only when a part comes or the board is turned over); the softboxes and the room are mirrored by how rough a surface is; corners are dark; a glossy
surface mirrors what is on the screen; the board stands over a table that takes its shadow and mirrors it. When frames take over 45 ms ten times in a turn
of the board, the corners, the mirrors and the smoothing of edges go, and if that is not enough the frames in between do.

**Left still** for a fifth of a second (`trace3d.ts`, a chunk of its own that loads then): the light is followed ray by ray in the page's own WebGL2, no
hub, KiCad or graphics card on the hub needed. Light bounces (six turns), parts mirror and colour each other, light goes a little into a pale plastic or a
ceramic, bends into glass and an LED's lens and is clouded there, part of it goes through the solder mask to the copper, and a real edge is rounded by
0.045 mm so it catches the light. It adds a sample a pixel at a time in tiles that take under a frame, is shown over the moving view from the fourth on,
cleaned of grain by how uncertain each pixel still is, and stops for good at 256. A move drops it at once. "Ray traced" in the view's bar turns it off and on; by
itself it stays off where a sample takes over 0.6 s (a machine without a graphics card). It traces the heat film's picture too, where a hot surface is seen in
the scale's colour and lights nothing about it. The triangles are found by a tree of boxes built in the worker (`trace-bvh.ts`).

**The desktop app** has both pictures too, in Vulkan or Metal (`native/gpui/src/viewers/raystudio.rs` and the three `raystudio*.wgsl`: the web's files told in WGSL, so a
change to one is made to the other). `BACKPLANE_SOLID_STUDIO=off` leaves them out, `on` keeps them however slow. Two things stay as they were: `solid.wgsl` for
a GPU that takes over 90 ms a picture four times in a row (first the corners and mirrors go, then the studio), `raster.rs` for a machine without one. On macOS
the same shaders run over Metal. A part that fades in, and a drag, are never traced.

It is a picture, not a calculation: nothing reads it. **SexyRendr** (`native/sexcrandr_wgpu`) is the main renderer of a board on the desktop: where it is
installed it draws the 3D page, the heat film and its smoke included, and what this page describes is what is seen in the browser and where SexyRendr is not
installed or cannot run (it needs KiCad and a graphics card, and is not in the published packages). The older page renderer of `viewer-pathtrace.md` went with the JavaScript client.

### Smoke in the heat film

When a part passes its limit in the film of how the board warms, smoke and a few sparks rise from it: a sign that says which part and from when. It is an
**illustration, not a prediction**: a part over its limit need not smoke, nothing works out how it would, and the film's bar says so next to the estimate's own
note while it is on ("Smoke" there takes it away). What is true in it is the part, the moment and the side of the board, which are the hub's
(`events` of `mgmt.power.film`, kind `limit`); its shape, colour, height and speed are made up.

It is a volume the view's light is followed through in the last pass (`smoke.ts`, `raystudio_moving.wgsl` `smoked`): procedural noise that rises, 42 steps a pixel
where it is, darker where more of it stands before the key lamp, behind what is nearer. Its clock is the bar's, so it stands still when the film does and an instant
always looks the same. At most six parts smoke, only on the side that is seen. The traced picture has none, so a view with smoke is not traced; nor is there any where the
view is drawn plainly (no GPU), and the desktop then offers no "Smoke".

### Where the numbers are from

| What | Value | From |
| --- | --- | --- |
| Gold, copper: light given back head on, linear sRGB | 1.0, 0.737, 0.363; 0.952, 0.630, 0.519 | n and k of Johnson and Christy, Phys. Rev. B 6, 4370 (1972) |
| Aluminium | 0.907, 0.916, 0.922 | Rakic, Appl. Opt. 34, 4755 (1995) |
| Steel, as iron | 0.531, 0.514, 0.494 | Johnson and Christy, Phys. Rev. B 9, 5056 (1974) |
| Tin | 0.828 | Golovashkin and Motulevich, Sov. Phys. JETP 19, 310 (1964), at 730 nm, its nearest figure to what is seen; taken as grey |
| Plastic | n 1.585 | polycarbonate, Sultanova et al., Acta Phys. Pol. A 116, 585 (2009) |
| Ceramic | n 1.77 | alumina (sapphire), Malitson and Dodge (1972) |
| Glass | n 1.517, drawn with 1.52 | N-BK7, SCHOTT data sheet |

SexyRendr's own (`materials.py`, `textures.py`, `metalDip` in its shaders):

| What | Value | From |
| --- | --- | --- |
| Nickel | 0.692, 0.641, 0.560 | Johnson and Christy, Phys. Rev. B 9, 5056 (1974) |
| Stainless steel | 0.545, 0.531, 0.509 | iron, chromium and nickel of the same paper, by the share of each in it (74, 18, 8 %): an estimate, not a measured steel |
| What a metal gives back at 82 degrees, over Schlick's curve | gold 0.97, 1.00, 0.98; copper 0.98, 0.95, 0.95; aluminium 0.88, 0.90, 0.93; nickel 0.82, 0.83, 0.87; iron 0.77, 0.77, 0.80; chromium 0.74, 0.75, 0.82; tin 0.82 | Fresnel's equations with the n and k above; the shape of the dip is Hoffman's F82 (2019), as in OpenPBR |

The shader has the dip from the metal's colour, by a line fitted to those seven. Without it Schlick's curve is up to 0.20 too bright near grazing for
chromium, 0.18 for iron and 0.17 for tin; with each metal's own dip the error is at most 0.024. Light that goes aslant through the solder mask to the copper takes the longer way
through it (Beer and Lambert, n 1.5). The mask is thinner on a track's shoulder,
where it runs off while wet: 15 to 25 um on top of the copper and 10 to 15 at its edge are typical (Atlas PCB's guide; NCAB asks for at least 5 to 8 there), so
0.6 of the way through it, and more of the copper shows. How wide that shoulder is, is **supposed**. Lead-free solder is dull and grained because its tin freezes first, as dendrites,
and the rest shrinks back from between them (Circuits Assembly, 2006); how large the grains are, how far apart their arms and how rough is **supposed**.
**Supposed**: how much of the copper's light the mask leaves as a mirror's (`shine`) and how rough that copper
is, and the colour of the board's cut edge, all by the look of boards.

All read from refractiveindex.info's public-domain tables; the metals are ((n-1)^2+k^2)/((n+1)^2+k^2) weighed over 390 to 730 nm by the CIE 1931 observer (the
fit of Wyman, Sloan and Shirley, 2013) under an equal-energy light. **Supposed**, with no source: the epoxy lens, the coats and the solder mask at n 1.52, how
much air has browned bare copper, every roughness, grain and waviness, how deep light goes into a body, how a lens is tinted and clouded, and the lamps.

> Paths under `src/` below (`src/core`, `src/server`, `src/web`, `src/mobile`, `src/app`) name the Bend JS tree, removed from this checkout (tag `main-bend-final`). Where the current Rust code for each is, is unverified; look under `native/host/src/` and `native/gpui/`.

`src/web/solid.js` draws the actual Solid triangles; `solid-materials.js` supplies
studio shading; `solid-dof.js` supplies optional depth-dependent lens filtering.
The web and Electron use this canvas. This does not change native phone shaders,
CAD documents, model exports, model caches, or saved design history.

## Color and provenance

The GLB loader quantizes `baseColorFactor` directly into RGB bytes. Those factors
are linear RGB ([glTF material contract](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html#materials)).
The canvas now lights those values in linear space and applies the sRGB transfer
at output, with an exposure control and a highlight shoulder. It preserves the
received vertex colors, positions, winding, normals and front/back axis mapping.
This fixes the old display-space diffuse multiply; dark model colors may become
more visible without any source recoloring.

The compact wire does **not** retain material IDs, metallic/roughness factors,
opacity, textures, original vertex normals, or per-component model identity.
Surface response is consequently a **color estimate**. Warm neutral terminations
and saturated copper/gold receive a reflective response; dark neutral polymer,
brown ceramic/substrate, colored mask and white silk receive distinct roughness
and coat estimates. Ambiguous gray plastic/metal and white plastic/silk cannot be
identified exactly. `cameraState().materialSource` always says `color-estimate`.
No missing geometry is replaced with invented bodies. The thermal hook applies
an illustrative display tint; it predicts neither temperatures nor solder flow.

Lighting uses two camera-relative studio lights, an analytic reflection studio,
GGX highlights and a restrained dielectric ambient reflection. It needs no remote
textures or assets. Face normals remain authored triangle normals: no smoothing
across true package corners or artificial bevel geometry.

## Controls and state

`cameraAction(action,value)` supports `fit`, `iso`, `top`, `bottom`, `front`,
`back`, `left`, `right`, `projection` (`perspective`/`orthographic`), `focal`
(15–250 mm), and `exposure` (-3–3 EV). Focal changes preserve framing at the
pivot. Orthographic views retain the same frame scale.

When supported it also accepts `aperture` (`off` or f/1.4–32), `focus` (mm), and
`focus-lock` (toggle). Focus follows pivot distance until locked. `cameraState()`
returns projection, focal length, exposure, material provenance, thermal state
and selection; supported lens fields are aperture, focusDistance and focusLocked.
`setThermal({enabled,temperature,liquid})` updates one frame.

Canvas keyboard controls: F/Home fits; 0–6 selects iso/top/bottom/front/right/back/
left; arrows orbit, Shift+arrows pan, +/− zoom. Existing mouse, touchpad and two
finger gestures are preserved. `solid-camera-change` bubbles after controller or
pointer/keyboard updates. There is no idle repaint loop.

Camera, exposure, lens, thermal and plain selection snapshots are keyed by
`canvas.dataset.scope` plus source key, so two threads can show the same asset
without sharing their camera. The bounded `SolidAssets` store owns immutable
source/revision decoding and reuse. Same-source progressive updates retain the
pose; optional full wire bounds stabilize the first frame. Failed refreshes
explicitly label any retained previous revision. Remounts release listeners,
observers, GPU buffers/programs and optional lens targets.

`projectPoint([x,y,z])` accepts board millimetres and returns canvas-relative CSS
`{x,y,depth,visible}` (depth in mm). `rayToBoard(x,y,z=0)` returns board millimetres
or null for an edge-on/behind-eye intersection. Both use the exact perspective or
orthographic camera. `setSelection(plain)` retains saved-PCB selection metadata;
these APIs never invent a component-to-triangle association. The Solid wire uses
10 micrometre units, so board millimetres map to `(x,-y,z)*100` in WebGL.

## Depth of field and limits

The optional pass uses `WEBGL_depth_texture` and fragment high precision. Missing
capabilities omit aperture controls and log a specific reason; the normal canvas
continues to work. Perspective depth is reconstructed from the actual depth
texture. Focal length, aperture and focus distance determine each pixel's circle
of confusion. Two depth-aware separable 16-tap passes approximate the lens blur
in linear color; orthographic views bypass it. It is a screen-space lens
approximation, not path tracing, measured optics or a simulation of hidden
surfaces. Radius is capped at 8 pixels; the filter avoids background color spilling
across a foreground silhouette. Extreme closeups at distances below the virtual
focal length use a bounded circle approximation.

Lens rendering is off by default. Its targets are capped at 1536 pixels on the
long side: two RGBA8 textures plus depth16 cost at most 23.6 MB (22.5 MiB), in
addition to browser/default framebuffer and geometry memory. At 1000×700 the
extra targets cost 7 MB. Targets allocate on first use and are released at canvas
disposal. Depth16 and the non-multisampled offscreen pass can soften or alias very
fine silk; the normal sharp renderer retains browser antialiasing. This is not a
claim of identical mobile GPU performance.

## Reproducible evidence

Run bounded source tests:

```sh
bun test/tools/solid_materials_test.mjs
bun test/tools/solid_mesh_test.ts
bun test/tools/orbit_test.ts
bun test/tools/solid_mesh_render_test.mjs
bun test/tools/solid_materials_render_test.mjs
```

Browser tests require `tools/browser/node_modules/playwright-core` (or
`PLAYWRIGHT_CORE_PATH`) and Chromium (`CHROME_BIN`). They start isolated loopback
servers/headless browsers and never drive or reload a live app. The mesh/silk
regression compares against the previously reviewed asymmetric front/back board.
The material test checks the exact production shader/decoder/draw path,
reversible exposure/thermal tint, orthographic/focal controls, focused-vs-blurred
depth planes, unsupported-depth fallback, board projection/ray inversion,
keyboard interaction after remount, per-thread pose/selection and idle behavior.

For real populated-board and actual component before/after images, set
`SOLID_GLB` to an existing read-only GLB, `SOLID_COMPONENT` to a node name
(default C5), and `SOLID_BEFORE_SOURCE` to the original renderer source.
`SOLID_RENDER_OUT` chooses an evidence directory. `solid_glb_fixture.mjs` is a
read-only test adapter for the existing GLB scene's TRS/matrices, indices, linear
base colors and Solid axis/coordinate quantization. It does not run CAD exports
or modify the source. Receipt JSON records source/material/GLB/wire hashes,
browser identity, triangle counts/bounds, images and measured checks. Private
cached models/screens are not committed as test fixtures.

The reviewed real model had 77,216 triangles; its actual C5 capacitor had 284.
Before/after wire hashes, triangle counts and bounds are identical. Captures
show the board and component at the same poses, plus a separate optional lens
view. Top/bottom white-silk coverage retains IoU 1.0 against the orientation
fixture. In the isolated 1000×700 SwiftShader run, three readback-inclusive sharp
frames took 24.0–25.2 ms and lens frames 20.0–20.6 ms; those short wall-clock
samples include rasterization/readback and do not isolate GPU time. The lens
path also omits MSAA, so its relative timing is not a quality-equivalent speedup.
See `viewer-loading.md` for progressive geometry and input-latency evidence.

## How finely a part is drawn

- A part's mesh goes out in 0.1 µm integers and its placement takes them to the board's 10 µm (`pcb3d/stream.rs` `FINE`). On the board's own
  grid the rounded edges of an 0402 or an oscillator collapsed or turned over.
- Each face of the STEP is shaded by itself, so a flat lid stays flat beside its rounded edge.
- The apps take a fixed number of triangles for a board and its parts (`APPS_TRIS`). A part goes as it was meshed while it fits (`fits`); else
  as a coarser copy that stays closed (`coarser`); else as a box. A board with more than 40 parts keeps to 480,000 triangles of its own
  (`MOST_TRIS_WITH_SOME`), over 150 parts to 380,000: past that its tracks lose their raised edges under the mask before its parts lose detail.
