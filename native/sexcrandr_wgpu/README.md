# backplane-sexcrandr (SexyRendr)

Photorealistic PCB renderer and interactive 3D viewer for Backplane. Built on `wgpu-native`, with Intel Open Image Denoise (OIDN) for denoising and Dear ImGui for the UI.

| | |
| --- | --- |
| ![Jetson AGX Thor Baseboard — 64 spp path traced](media/jetson-thor-hero.jpg) | ![Isolated USB Hub macro close-up — 64 spp path traced](media/usb-hub-closeup.jpg) |
| ![CM5 Minima — 64 spp path traced](media/cm5-minima-hero.jpg) | ![Isolated USB Hub — Studio Small 09 HDRI](media/usb-hub-hdri.jpg) |

```sh
scripts/build-sexcrandr.sh                                    # -> dist/backplane-sexcrandr(.exe) + assets, libs, py
scripts/build-sexcrandr.sh --dev-cache                        # source-matched Linux bundle for opt-in dev installs
(cd native/host && ../../scripts/cargo-q test --offline sexcrandr)
```

## PCB panes

Choose **3D** or **Split** for a PCB. On X11 and Windows the desktop launches the local companion with `BACKPLANE_SEXCRANDR_EMBED=1`. It starts hidden and borderless. Once the pane adopts the window, the desktop writes `1` on stdin to show the scene and `0` to suspend it. Pop out and Dock back move the same child between viewer windows.

Web, remote hub connections and desktops without native embedding use the hub’s headless capture API. Use the camera control to change views, then save the PNG. On Web, scroll to zoom, drag to pan and double-click to fit. **Render PNG** on desktop requests a high-resolution capture. STEP files keep their mechanical viewer.

## How it works

Rendering a board takes two steps.

**Scene prep** (`deploy/sexcrandr/cli.py`) is run by the hub and cached by content digest under `<project>/.kicad-mcp/sexcrandr/<digest>/`. It exports board and component GLBs through `kicad-cli`, generates PBR maps for soldermask, copper, FR4 weave and silkscreen, builds fallback models for footprints that have none (leaded packages by name, with a resistor's bands and a lamp's colour from the value: `through_hole.py`), adds solder fillets and SMD markings, and writes `scene.json`. Progress goes to stderr as `SEXCRANDR_STAGE:<step>/<total>:<message>` lines for the hub to report during a capture.

**The renderer** (`native/sexcrandr_wgpu/`) has two modes:

- **Realtime:** deferred PBR with PCSS shadows, SSR, and either a 4-softbox studio or an HDRI. Used while the camera is moving.
- **Path traced:** a compute-shader path tracer (SAH BVH2, 4 bounces, MIS, light through glass and lenses and scattered inside pale plastic and ceramic) denoised by OIDN with albedo and normal AOVs, plus depth of field and Blender's AgX Medium High Contrast tonemap. Used for `--pathtrace` renders and when the interactive view sits idle. On a slower computer the picture on the way is shown too, with its grain taken out on the graphics card (`shaders/sieve.wgsl`; `SEXCRANDR_SIEVE=1` with `--oidn` renders with it instead, to compare).

The path tracer's first samples are mostly grain, so an interactive view never shows them. The realtime picture stays up, smoothed over 8 samples once nothing moves, until the traced one is done and denoised, and then fades into it. While the view moves, a frame takes 4 samples if the GPU keeps up with the display, else one.

## Platforms

| Platform | GPU backend | OIDN device |
| --- | --- | --- |
| macOS arm64 | Metal | Metal GPU |
| Windows x64 | D3D12 | HIP / CUDA / SYCL / CPU |
| Linux x64 | Vulkan | CPU / SYCL / CUDA / HIP |

On Linux, the PNG save dialog needs `zenity` or `kdialog`.

## Building

`scripts/build-sexcrandr.sh` runs on macOS, Linux, and Windows (MSVC with Git Bash or MSYS2). It downloads its dependencies, checks their SHA-256, and caches them in `~/.cache/backplane/sexcrandr-deps/`:

- `wgpu-native` v29.0.1.1
- OIDN v2.5.1
- 13 Poly Haven CC0 HDRIs, listed in [`../sexcrandr/assets_src/hdris/manifest.txt`](../sexcrandr/assets_src/hdris/manifest.txt)

Environment overrides:

| Variable | Effect |
| --- | --- |
| `WGPU_ROOT` | Use a local `wgpu-native` SDK |
| `WGPU_RAYS=1` | Build `wgpu-native` here with a graphics card's ray tracing cores in reach (cargo and clang, once) |
| `OIDN_ROOT` | Use a local OIDN SDK |
| `SEXCRANDR_NO_OIDN=1` | Build without OIDN |
| `OIDN3_ROOT` | What `scripts/build-oidn3.sh` made, for films denoised from picture to picture (optional) |
| `HDRIS_DIR` | Use a local directory holding the 13 `.hdr` files |
| `SDL2_ROOT` | Use a local SDL2 dev kit (mainly for Windows) |

Output:

```text
dist/
  backplane-sexcrandr(.exe)
  sexcrandr-assets/          # ui_schema.json, mat_logo.png, fonts/, shaders/*.wgsl, hdris/*.hdr
  sexcrandr-lib/             # libwgpu_native + libOpenImageDenoise (on Windows the DLLs sit beside the .exe)
  sexcrandr-py/              # scene prep and watermark CLI
```

## CLI

```text
backplane-sexcrandr --scene <scene.json> [options]

Interactive (default):
  --shot <hero|closeup|corner|edge|top|bottom|front|back|left|right>
  --studio <dark|light|kicad|transparent>
  --hdri <name>              # bundled HDRI stem, or empty for the 4-softbox studio
  --width <px> --height <px> # window size (default 1600x1000)
  --no-mat                   # plain dark slate instead of the cutting mat
  --assets <dir>             # override sexcrandr-assets directory
  --shaders <dir>            # override WGSL shaders directory

Headless PNG capture:
  --headless --out <file.png>
  --pathtrace                # path trace instead of deferred
  --oidn                     # denoise before tonemapping
  --samples <1..256>         # sample count (default 32 path traced, 64 deferred)
  --ortho                    # orthographic projection (disables DoF)
  --no-dof                   # disable depth of field
  --fstop <1.4..64>          # aperture f-number
  --focus-offset <mm>        # focus nudge in mm
  --exposure <EV>            # exposure compensation
  --yaw <deg> --pitch <deg>  # camera orbit angles

A board's heat (the answer of the hub's mgmt.power.film):
  --heat <film.json>         # colour the board and its parts by their temperature
  --heat-way <0..1>          # where along the film the picture stands (default 1, its end)
  --map <map.json>           # colour the copper by its volts or its current (the answer of mgmt.power.map)
  --no-smoke                 # without the smoke over the parts past their limit
```

`--board-pictures`, on its own, opens nothing and draws nothing on the card: it is the preparation's helper. It takes a board's layers on
its input and gives back its colour, surface, relief and layer pictures (`Pictures.cpp`), several times faster than the NumPy sums it stands
for (`textures.py`, which does them itself without it). A change to one is a change to both: `test/sexcrandr/native_test.py` compares them.

## Heat film

The desktop's "See how it warms" plays on this renderer. It is told on stdin, in the pane and with `--serve` alike: `heat <file>` shows a film, `heat` takes it away, `way 0..1` moves along it, and `smoke 0|1` turns the smoke off and on. The colours take the place of the surfaces' own before the light comes (`shaders/field.wgsl`, `mapped`), so the light, the shadows and the reflections are the scene's; without a film nothing is mapped and the scene is drawn as before. The colour is a scale: below about 525 °C nothing gives off light one can see. The temperatures are the hub's (`docs/kicad-thermal.md`). The smoke only marks which part passed its limit and when. It predicts nothing, and the film's bar says so.

`map <file>` puts a net's or a simulated case's volts or current on the copper of the board's two faces the same way, and `map` takes it away. The far face's copper shows through the board, fainter. What does not carry is dimmed, a part that feeds or draws keeps its colour, a part past a limit is amber and the one at fault is red, by the map's `marks`. `blend 0..1` is how much of the simulation there is, for a film and a map alike.

One simulation gives way to the next: with `fade <seconds>` the film or map that comes takes the place of the one before it evenly over that time (0, as it starts: at once).

A film with `"copper": true` is a circuit at work (`docs/kicad-sim.md`): `frames` are the copper of both faces at each instant of `at`, and `lights` how bright each lamp is there, 0 to 1. A lamp gives off that much light, onto the board and in the path tracer too; how much light full is, is an illustration (`LAMP_LIGHT` in `field.wgsl`). A map's mark with `touch` (`ok`, `near`, `hot`, `volts`, `unknown`) colours its part green, amber, red or grey.

## Parts, and the view before

`components.glb` holds the parts in batches of one material. Each batch says whose its triangles are (`extras.parts`, `[reference, indices]` in order), so a part can be found under the pointer. With `--serve`, `pick X Y` (from the middle, in view heights) is answered `picked REF`, or `picked` alone for the board and for nothing. In the pane a click that does not move says the same. `lit REF` draws an outline round a part over the finished picture and `lit` takes it away (`src/Lit.cpp`). It is not in exported pictures.

`look YAW PITCH ROLL DISTANCE X Y Z` (degrees, metres, the board's middle at zero) puts the camera where the desktop's light 3D page had it, so the board stays where it is when this renderer takes over.

A renderer started with `--wait` draws a small made-up board once and throws the picture away. Graphics drivers finish their shaders at the first draw, and that way it is over before the real board comes.

`look?` is answered with the seven numbers of the view on show. `wake` says that the pointer has come over a view at rest: the card is given a little to do, so that it is up to speed when a movement follows. `size W H` goes up to 3840 by 2400, and `png` is 3840 wide on a graphics card.

A part's run named `REF/cap` in `extras.parts` is the piece of it a hand moves (a button's cap, a potentiometer's dial); to everything else it is `REF`. `pose REF DOWN_MM TURN_DEG` puts it in and round from where its model has it. A copper picture with `live` and `acts` can be worked: `now {"nets": {NET: VOLTS}, "lights": {REF: 0..1}}` changes its colours and lights, and a press on one of its parts says `down REF`, `drag DX DY` and `up` in place of turning the view. With `--serve` the app asks with `hold X Y`, answered `down REF`, or `down` alone.

`film SECONDS FILE` saves an MP4 of the board once around, from where the view stands (`src/Movie.h`: Media Foundation on Windows, AVFoundation on a Mac, the `ffmpeg` command elsewhere). Every picture is path traced and denoised like a saved one, 1920 x 1080, 30 a second, and a heat film runs along it. It answers `film N TOTAL`, then `film ok`, `film stopped` (after `film stop`, or when another board comes) or `film failed WHY`; a film that was not finished leaves no file. What is asked for meanwhile is done after it.

`put KEY VALUE` sets a number of the panel where `set KEY 0|1` sets a switch: `hdri` (its place in the schema's list), `finish` (the same, with its tint, coat and roughness), `env`, `key`, `rotation`, `opacity`, and a cut: with `set clipX 1` (`Y` the depth, `Z` the height) what lies from `minX` to `maxX` percent of the assembly stays. The cut goes through the bodies, and its faces are filled with what they are made of (`shaders/cut.wgsl`).

`background 0`, `1` or `RRGGBB` is the dark studio, the light one, or the light one painted in a colour: the desktop's "3D viewer background" setting. A right click that does not move opens the app's menu: with `--serve` the app asks with `pick`, in the pane the window says `menu X Y` (parts of its width and height) before `picked REF`.

## Shots

`--play FILE.json` plays a script of shots (`src/Shots.h`) in the window at the pace of the clock, with `--fullscreen` over the whole screen. With `--save FILE.mp4` each picture is written as it is drawn, `--width` by `--height` at 30 a second, as fast as the card allows; `--headless` does that without a window. Escape ends it and, once it has ended, closes the window; Space plays it again. stdout says `play began SECONDS`, `play PERCENT`, then `play ok`, `play stopped` or `play failed WHY`. The file has its name only when it is whole.

The script is `{"shots": [{"seconds", "hold", "ease", "side", "build", "apart", "path": [{"look", "width", "yaw", "pitch", "roll", "height"}]}]}`; the hub's tool `sexcrandr_shots` says what each means (`native/host/src/agents/sexcrandr/shots.rs`). What it names wrongly is refused before anything is drawn.

With `--map MAP.json --live LIVE.json` a circuit is worked while the camera moves: its LEDs dim, its tracks change colour, its knobs turn. The file is `{"hz": 30, "frames": [{"nets": {NAME: volts}, "lights": {REF: 0..1}, "screens", "poses": {REF: [mm down, degrees turned]}}]}` (`src/Live.h`), evenly filled in between two frames. A shot that says `"live": SECONDS` begins there in it; one that does not goes on from the shot before.

The pictures are the moving view's, drawn. With `--pathtrace` a saved film is path traced instead, `--samples` a picture (without it 2 on the processor, 4 on a graphics card): each is denoised and then joined with the ones before it (`fs_traced` in `past.wgsl`), so few are enough. A script that builds the board is drawn all the same: the path tracer has the board only whole. A film is written by a thread of its own while the next picture is made (`src/MovieQueue.cpp`). A layer comes over the board from its left (`wipe` in `gbuffer.wgsl`), and a part stands where `mPartsBuf` puts it, by the reference its vertices carry (`Building` in `src/Renderer.h`).

A film higher than 1080 lines is put together on the processor from pictures of half its size (`RenderSettings::larger`, `fs_larger` and `fs_traced` in `past.wgsl`): each is taken a part of a pixel off the last, so the film has finer detail than any one of them. `SEXCRANDR_LARGER=1` makes every picture at the film's own size; a larger number, up to `3` and not only a whole one, makes them that many times smaller, on a graphics card too. The first pictures after a cut are softer, for they have none before them.

On a card, and with `SEXCRANDR_LARGER=1` without one, not every picture of a traced film is traced. Where nothing but the camera moves, and no further than a fortieth of its distance, up to 15 are made out of the traced one before them and the one after (`src/Between.h`, `shaders/between.wgsl`): their surfaces are drawn four times, each a part of a pixel off the last, the light of each place is looked up where it stood in those two, and the sum is joined with the pictures before it as a traced one is. So outlines and print are as sharp as if they had been traced; what a mirror shows is a blend of the two. Lamps may brighten or dim meanwhile, as long as they do so evenly, for light adds up; a display with another picture, or a knob that turns, has each picture traced. A traced one gets up to four times the samples then. `SEXCRANDR_BETWEEN=0` traces each, and another number is the most in a row that are not.

With few samples a picture the lens is not sampled, or edges would jump from one picture to the next: the picture is taken through the middle of the lens and each point spread by its depth afterwards (`lensBlur` in `accum_tonemap.wgsl`). Where that is wide, a film put together from smaller pictures is blurred at their size (`fs_lens`). A traced picture looks four times (`RenderSettings::looks`) into what is clear.

### Without a card

Where the shaders run on the processor, a traced picture is traced by `src/CpuTrace.cpp` instead: the same `pathtrace.wgsl`, made C++ by `cpu/translate.py` (naga writes it as Metal, `cpu/metal.h` has what of Metal it uses), with a search of its own for what a ray meets, eight boxes and eight triangles at once (`cpu/wide.h`). It takes less than half the time of the shader, and apart from the grain the picture is the same. **After a change to `pathtrace.wgsl`, `tree.wgsl`, `field.wgsl` or `lamps.wgsl` run `python3 cpu/translate.py`** (it needs cargo) and commit `cpu/pathtrace.inc`; until then the build warns and leaves the native tracer out. A binding that is new also goes into `CpuTrace::trace`. It is built by `clang++` for x86-64 and used where the processor has AVX2; `SEXCRANDR_CPU=0` leaves it to the shader.

On a card, a film's traced picture is denoised where it is: the renderer and OIDN have the same piece of the card's memory (`bpSharedCreate` in `rays/rays.rs`, `OnCard` in `src/WgpuContext.cpp`), for a 4K picture would otherwise cross to the processor's memory and back, 900 MB in all. It needs the library of `scripts/build-wgpu-rays.sh`, Vulkan, and a card that OIDN runs on. The first picture is checked both ways, and where anything is amiss the old way is taken and stderr says why. `SEXCRANDR_SHARED=0` leaves it out, and `1` tries it with Mesa's software renderer on Linux, where there is no card. Finished pictures are fetched while the next one is drawn (`Fetched`).

Where `OpenImageDenoise3` is beside the renderer (`scripts/build-oidn3.sh`, given to `scripts/build-sexcrandr.sh` as `OIDN3_ROOT`), a card denoises a traced film that is put together from smaller pictures (`SEXCRANDR_LARGER`) from picture to picture instead (`src/Steady.h`, `shaders/guides.wgsl`): it gets each picture's light with its colours, normals, roughness, depth and motion, goes on from the one before, and makes the larger picture in the same step. It is Intel's alpha of version 3 as ZDisket brought it to Vulkan, Apache 2.0. It has to share the card's memory as above; where anything is amiss version 2 does it, and stderr says why. A film traced at its own size stays with version 2, which came nearer to one of 48 samples a picture (FLIP 0.017 against 0.020, with 4 samples at 1080 lines; of half the size, 0.035 against 0.032 with version 3). `SEXCRANDR_STEADY=0` leaves version 3 out, and `1` has it do films of their own size too, and with Mesa's software renderer, where a picture of 1080 lines takes some 8 seconds.

Nobody has to say that there is no card: the renderer knows it from what it got. A saved film (`--play FILE --save FILE.mp4`) is then made the sparing way, from one sample a picture and, over 1080 rows, from half the width and height. On a card its first picture is made the finest way and timed; where that takes over a second, which is what a minute of film in half an hour has for one, the film is made the sparing way too, to its end, and stderr says so. `SEXCRANDR_SOFTWARE=1` asks for the processor though there is a card, and `0` treats the processor as one, for tests.

A film's picture that is larger than what is drawn or traced for it is finished there too (`src/CpuFinish.cpp`): joined with the pictures before it, blurred by the lens and developed, while the next one is drawn. It takes less than half the time of the shaders, which without a card pay more for each look into a texture than for the sum it is for. This one is written by hand: **a change to `larger` in `past.wgsl`, or to the lens, the glow's first level or the AgX curve in `accum_tonemap.wgsl` and `glare.wgsl`, is made there as well**, and `test/sexcrandr/finish_test.py` says whether the two still give the same picture. To make one of the two again, `cpu/translate.py` would have to make this from the shaders as well, without losing what the eight points at a time and the sums shared between neighbours gain here; that has not been tried. What lies over the picture (heat, smoke, the outline of a part) and the other tone curves are the shaders' still.

## Pictures of a moving view

With `--serve` a picture is drawn while the one before goes through the pipe (`src/Outlet.h`), and none is drawn while one still waits to leave. A view that moves gets two samples a picture where the card has the time and one where it has not, joined with the pictures before it (`shaders/past.wgsl`): each point is looked up where it stood, and what was hidden or is lit otherwise now starts anew. What its metal and its solder mask mirror is looked for in the picture, and what the picture does not show in the heights of the assembly from above (`mAbove`). The final picture's denoiser is dropped at once when the view moves. The tracer's shader and the BVH are made on threads that give way. After each movement stdout says `pace PICTURES SECONDS LONGEST_MS DRAW_MS SAMPLES W H COMMANDS SEND_MS`; the longest is from a command to the picture that answers it, the commands are how many moves arrived, and the last is the mean time a picture took to leave.

## Relief from near

From near, where a pixel is under 30 um of the board, its faces are seen with the height their normals are made of (`reliefSeen` in `shaders/gbuffer.wgsl`, parallax occlusion mapping): what stands out hides what is behind it, and has a side. Further off nothing is looked for. The heights are those of `src/Pictures.cpp`: **a change to one is made in both**. It is a way of looking, not a shape: it casts no shadow, and a mirror image of the board is flat. `SEXCRANDR_RELIEF=0` draws without it, to compare.

## What a ray meets

`traceScene` in `pathtrace.wgsl` asks `meet`, which there are two of. `tree.wgsl` walks the tree of `src/Bvh.cpp` and works on every card. `rays.wgsl` asks the card's ray tracing cores, and is used when the library was built for it (`WGPU_RAYS=1`, `rays/`), the card has them and the graphics API is Vulkan: the first line then ends in `, ray tracing cores`. The picture is the same. `SEXCRANDR_RAYS=0` goes back to the tree, and `SEXCRANDR_RAYS=1` uses the processor's own version of the cores, which is no quicker and is there for tests.

`SEXCRANDR_PROFILE=1` says how long each pass takes.

## Controls

| Input | Action |
| --- | --- |
| LMB drag | Orbit |
| RMB / MMB / Shift+LMB drag | Pan |
| RMB click | The app's menu for the part or the background (embedded) |
| Wheel | Zoom |
| `F` | Fit board |
| `R` | Rotate 90° |
| `B` | Flip top/bottom |
| `I` | Inspector |
| `H` | HUD |
| `T` | Turntable |
| `1`–`5` | Shot presets |

The toolbar covers projection and shots, lighting and HDRIs, layer visibility, quality, and export. The inspector has three tabs:

- **Light:** environment and key light, exposure, AO, sample target
- **Surface:** soldermask preset and tint, copper relief, clearcoat, roughness, lens settings
- **Inspect:** component search, X/Y/Z cutaways, ruler, PNG export options

The UI layout is defined in [`../sexcrandr/assets_src/ui_schema.json`](../sexcrandr/assets_src/ui_schema.json).

## Backplane integration

The host exposes three MCP tools:

| Tool | What it does | Capability |
| --- | --- | --- |
| `sexcrandr_status` | Reports the binary, GPU API, `kicad-cli`, and available shots and HDRIs | `BoardsRead` |
| `sexcrandr_render` | Prepares the board if needed and renders a PNG, optionally watermarked | `BoardsWrite` |
| `sexcrandr_open` | Opens the interactive window on the active PCB | `ToolsShellExec` |

The **SexyRendr** button in the Board / 3D / Split viewer header calls `sexcrandr.open` and shows prep progress in a modal until the window launches. Agents get usage instructions from [`deploy/skills/sexcrandr/SKILL.md`](../../deploy/skills/sexcrandr/SKILL.md).

## Layout

| Path | Contents |
| --- | --- |
| `native/sexcrandr_wgpu/` | Renderer and WGSL shaders |
| `native/sexcrandr/` | Shared ImGui UI, macOS window styling, asset sources, `third_party/` |
| `deploy/sexcrandr/` | Python scene prep and watermark CLI |
| `deploy/skills/sexcrandr/SKILL.md` | Agent skill |
| `native/host/src/agents/sexcrandr/` | MCP tool handlers and prep runner |
| `native/gpui/src/viewers/studio.rs` | Embedded child and desktop capture controls |
| `web/src/viewers/sexcrandr.ts` | Web capture controls |
| `scripts/build-sexcrandr.sh` | Build script |