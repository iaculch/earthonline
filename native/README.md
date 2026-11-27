# Earth Online: the native build

`native/` is a Cargo workspace that builds Earth Online as a desktop
program: a GPU-driven renderer on [wgpu](https://wgpu.rs) that draws the
whole of San Francisco from open data, with streets, buildings, terrain,
water, sky and weather, simulated traffic and people, a walking and driving
player, sound, an interface and an online server.

The project is early and in active development. Many systems are first
versions, some content is missing, and the program changes quickly. Nothing
in this document is a statement about how a frame looks: the project's
recorded visual-quality verdict is REJECT (see
[Docs/VISUAL_QUALITY_GATE.md](../Docs/VISUAL_QUALITY_GATE.md)), and only a
new blind review can change it.

- [Crates](#crates)
- [Requirements](#requirements)
- [Build and run](#build-and-run)
- [Command-line switches](#command-line-switches)
- [Environment variables](#environment-variables)
- [Where the data comes from](#where-the-data-comes-from)
- [Optional assets](#optional-assets)
- [What is drawn](#what-is-drawn)
- [Tests](#tests)
- [Known issues](#known-issues)
- [Performance target](#performance-target)
- [Licences](#licences)

## Crates

| Crate | What it holds |
| --- | --- |
| `eo-data` | Loaders for the city files in `public/data/sf/` (streets, footprints, elevation, land cover, roof colours) and the California street standards registry. No GPU. |
| `eo-assets` | Hash-verified model loading (GLB), the binary model cache, the building kit's material registry and map bake, placement of the hand-built buildings, the scanned surface sets. |
| `eo-kit` | The procedural building planner: classification, facade layout, storeys and bays, shop fronts, roofs, and the mesh emitters for each level of detail. No GPU. |
| `eo-street` | The street surface: cross sections, junctions, corners, kerb ramps, crossings, lane paint, tile meshes, and the building floor and foundation rules. No GPU. |
| `eo-look` | The lighting model as pure functions: sun position, analytic sky, fog, the light rig, exposure, tone curve and shadow cascade fitting. No GPU. |
| `eo-sky` | Weather schedule, clouds, marine layer, rain and wetness, moon and stars, street-lamp photometry. No GPU. |
| `eo-water` | The shoreline field, the FFT ocean spectrum, wind, water optics, surf and the open-sea grid. No GPU. |
| `eo-landmarks` | Bridges, the quay wall, piers, seawalls, plazas, landmark towers, the Ferry Building, the corridor's streetcar rails and quay railing, and the open-space ground as plain meshes. No GPU. |
| `eo-farshore` | The land beyond the city out to the horizon, cooked from elevation tiles. No GPU. |
| `eo-structures` | Grade-separated roads (freeways, ramps, road bridges, tunnels): their vertical profiles, deck, support and portal meshes and collision triangles, behind `--structures`; the joins a host builds the street again with (`build_joined`: junction legs, capped, raised and lowered stubs), the tunnels' bores, lights and terrain cuts (`--tunnels`). It reads the street plan and never edits the street surface itself (eo-street draws the joins). No GPU. |
| `eo-props` | Street furniture, traffic and pedestrian signals, signs and sign atlases, street trees, parked cars, placed per tile by rule. No GPU. |
| `eo-sim` | The headless world simulation: traffic, signals, pedestrians, population and level of detail, tile-keyed and multi-threaded. No GPU. |
| `eo-agents` | Vehicle bodies and people cooked into one GPU-ready library (wheel rigs, lamps, skeletal motion, atlases), and the feed from the simulation to the renderer. No GPU. |
| `eo-player` | The on-foot controller, walk and drive cameras, the player's car, input mapping and the streamed collision world, on Rapier. No GPU. |
| `eo-render` | Scene build and the wgpu renderer: GPU culling and LOD, occlusion, streaming and uploads, and every render pass. |
| `eo-ui` | Title screen, menus, settings, map and HUD, drawn with wgpu over the 3D frame. |
| `eo-audio` | Sound bank, real-time 3D mixer, output devices and the city's sound director. |
| `eo-net` | Online foundation: UDP transport, handshake, snapshots, client prediction and interpolation. No GPU. |
| `eo-server` | The headless authoritative server binary, scripted bots and network benches. No GPU. |
| `eo-app` | The game binary: window, fly-through, `--play`, `--ui`, `--connect`, and the offscreen bench. |

Other folders:

- `assets/` holds small tracked inputs: manifests of the [optional
  assets](#optional-assets), the sound credits, the roof-colour and ground
  tables, the fallback font, and the placement modules of the hand-built
  buildings.
- `tools/` holds the Node scripts that made the optional assets'
  provenance manifests from their sources. Inside the repository they
  download only into `external/<set>`; the manifests they rewrite are the
  tracked ones in `assets/` and `eo-props/data/`.
- `*/data/` folders hold reference answers and tables that the crates and
  their tests read. Some were exported from the earlier browser
  implementation of the game, whose exporters are no longer in this
  repository; treat them as fixed test fixtures.
- `bench-out/`, `cache/` and `target/` are generated per machine and
  ignored by Git.

## Requirements

- A stable Rust toolchain that supports edition 2024 and let chains (Rust
  1.88 or newer), installed with [rustup](https://rustup.rs).
- A GPU and driver that wgpu supports: Vulkan or DirectX 12 on Windows,
  Vulkan on Linux, Metal on macOS. The project is developed and tested on
  Windows. macOS (Metal) builds, runs the bench and runs the tests, but is
  not a reference platform; Linux builds are untested.
- A C/C++ compiler for the crates that build native code (`meshopt` and
  others). On Windows that is the MSVC build tools; on Linux, `gcc` or
  `clang`.
- On Linux, the ALSA development package (for example `libasound2-dev`) for
  the audio output.
- Disk space: the first run cooks models, building tiles and textures into
  `native/cache/`, which grows to several gigabytes.
- Python 3 (its standard library only) for `scripts/setup-assets.py`, the
  one-time download of the [optional assets](#optional-assets) into
  `external/` at the repository root (about 2 GB more disk).
- Node.js only if you use the scripts in `tools/` or the asset-store scripts
  at the repository root.

## Build and run

First-time setup, once, from the repository root: download the optional
assets (people, motions, scanned surfaces, sound, sign art, far-shore
elevation; about 2 GB) into the git-ignored `external/` folder. Run it again
after a pull that changes a manifest; files already present and verified
are skipped, and an interrupted run resumes.

```sh
python3 scripts/setup-assets.py
```

The game runs without them too, with those features off (see
[Optional assets](#optional-assets)). Run every other command from
`native/`.

```sh
cargo build --release
cargo run --release -p eo-app                  # windowed fly-through
cargo run --release -p eo-app -- --play        # walk and drive
cargo run --release -p eo-app -- --ui          # title screen, HUD and pause menu over the fly-through
```

The first start is slow: the city is read, models and building tiles are
cooked and cached, and shaders are built. Later starts read the cache.

The release profile keeps line-level debug information (`debug = 1`), and
dependencies are optimised in the dev profile too, so a debug build is
usable but a release build is the one to measure.

### Controls

Fly-through (default):

| Input | Action |
| --- | --- |
| Right mouse button | Toggle mouse look |
| W A S D | Move |
| Q / E | Down / up |
| Shift / Ctrl | Faster / slower |
| F | Print the camera position |
| Esc | Release the mouse; press again to quit |

`--play`:

| Input | On foot | Driving |
| --- | --- | --- |
| Click the window | Capture the mouse | Capture the mouse |
| W A S D | Move (camera relative) | Throttle, brake and reverse, steer |
| Shift | Run; held straight ahead, sprint | |
| C or Ctrl | Crouch | Look behind (C) |
| Space | Jump | Handbrake |
| F | Enter a car within reach | Get out |
| E | At a landmark's lift stop: ride up to its deck, or back down | |
| V | Place a new car ahead (a test helper) | |
| P | Photo mode (below) | Photo mode |
| Esc | Release the mouse; press again to quit | |

The title bar shows the frame rate, and in `--play` the mode, speed and the
player step time; at a lift stop it starts with the lift's prompt (in
`--connect` the prompt is the HUD's).

**Photo mode** (`--play` and `--connect`, P; `eo-app/src/photo.rs`). The
player's input is frozen (in `--play` the local world holds still too; in
`--connect` the server's simulation runs on). A free camera flies or orbits
within 30 m of the player, swept as a ball against the collision world: mouse
look, W A S D fly (orbit: W S nearer and farther), Q E down and up, Shift
faster, Ctrl slower, O orbit or fly. The lens runs 14 to 200 mm (35 mm
equivalent: the field of view across the 36 mm width; the wheel), Z X roll.
The panel has three pages (Tab: Camera, Look, Frame; Up and Down choose a
setting, Left and Right change it, H hides it; it fades back while the camera
moves and docks left or right). Camera: focus (on your eyes, at an AF point,
the centre or a rule-of-thirds crossing, F, or a distance; the depth of
field's near and far limits are shown, a reticle marks where the focus is
taken and G turns focus peaking on, never saved), aperture (f/1.4 to f/22,
or off) and the iris (9 rounded blades, 7 or 6 straight blades, an ideal
circle). Look: exposure compensation (plus or minus 3 EV), a look (Neutral;
Warm film, an 81A warming filter; Cool, an 82B cooling filter; Monochrome,
Tri-X 400 through a yellow, deep yellow, orange, red or green contrast
filter) at a strength, fade, vignetting and grain. Frame: a letterbox
(2.39:1, 1.85:1, 4:3, 1:1) whose opening can be moved up or down, the
rule-of-thirds guides, a local time of day (only you see it), the capture
size and the panel's side. Enter saves a PNG at the window's size or rendered
at twice it, with its settings beside it, into the photos folder
(`EO_PHOTOS_DIR`, else `photos` in the application-data folder). The HUD is
hidden while photo mode is on; P or Esc leaves. The game's own keys (E, R,
V, F and the rest) do nothing while it is on. The depth of field and finish
are `eo-render/src/photo_mode.rs`; post's display (the filmic display or the
camera look, `--blender-camera`, `--photo-finish`, `--look cinematic`) takes
its output in place of the frame, as before, and the frame's bloom is added
in photo mode's finish instead of in post.

### Online

```sh
./target/release/eo-server --bind 127.0.0.1:47800                      # the server
./target/release/eo-app --connect 127.0.0.1:47800 --name ada           # a client (--play controls)
./target/release/eo-app --connect 127.0.0.1:47800 --name bo --spawn 1549,-366,3.14
./target/release/eo-app --connect local                                # a server inside the client process
./target/release/eo-server bots --connect 127.0.0.1:47800 --count 16   # scripted bots
```

`--net-sim RTT,JITTER,LOSS` (round trip in ms, jitter in ms, loss in
percent) impairs a client's link in both directions. `eo-server bench`,
`eo-server bandwidth` and `eo-server predict` measure the server, the
bandwidth on a busy street and client prediction. Clients and bots must
use the server's `--city`, its `--ground-scale` and its `--structures` /
`--tunnels`; the handshake refuses one whose world differs and says why.
A refused run ends at once and exits non-zero: `--net-bench`,
`--net-capture` and `--net-shots` stop with `the server at ADDR refused
this client (<reason>); not joined` after the client's own line naming both
sides, and `eo-server bots` prints the reason once (`bots: the server at
ADDR refused a bot: ...`), stops and exits non-zero, as it does whenever no
bot was ever admitted (`none of N got an answer` when no server is there).
Its JSON line counts the bots `admitted` and `refused`. The server logs the
first refused client of another city, once. A refused window (`--connect`
without a bench switch) stays open at the spawn with `Refused` in its
objective chip and its title.

### Packaged builds

`scripts/release/package.sh <label> [out-dir]` (after
`cargo build --release -p eo-app -p eo-server`) packs a playable copy into
`dist/EarthOnline-<version>-<label>.zip`: `eo-app`, `eo-server`, the
platform's launcher from `scripts/release/launchers/` (it starts `--play`),
[Docs/PLAYING.md](../Docs/PLAYING.md), and the files tracked at `HEAD` that
the game reads at run time: `public/`, `native/assets/`, each crate's
`data/`, the street-standards table and the licences. The folder keeps the
repository's layout. A packaged build finds its files as a checkout does:
the crates' tables, `native/assets/` and the model cache are under
`eo_data::native_dir()`, which is the `native/` folder the binary was built
in while that folder exists, and otherwise the `native/` folder beside the
data root found from the working directory or the executable. The cache is
`native/cache/` inside the game's folder unless `EO_NATIVE_CACHE` names
another. Optional off-repository assets are never packed.

[`.github/workflows/release.yml`](../.github/workflows/release.yml) builds
and packs Windows x64, macOS arm64 and Linux x64 for every pull request into
`main` that touches the game (the zips are the run's artifacts for a week),
and for a pushed `v*` tag publishes them as a GitHub Release:

```sh
git tag v0.1.0
git push origin v0.1.0
```

The builds are not code-signed; PLAYING.md tells players how to open them.

Presence at landmarks (`eo_net::presence`): the server owns the hour, how
fast it runs and the weather, and every snapshot carries them (a client
eases toward the server's clock, so friends see the same sunset;
`--time-of-day`, `--day-rate` and `--weather` set a local server's).
Other players are drawn as Rocketbox people in their account's body,
moved from their replicated speed and state (walk; stop with the feet
closing together; step through a turn on the spot; emotes), on a smooth
path through the snapshots, and no street person is drawn in a player's
body. The emotes are edited at the bake (`eo_agents::pose_edit`): a
one-arm wave with the forearm swinging, a point with the index finger out
and the head turned along the arm, a selfie with a phone in the hand
(`eo_agents::rig`), and a crouch. The ground under each body darkens
where the body takes light from it (`eo_agents::rig::contacts`): each
shoe, each shin and thigh and a crouch's seat is a box, and a patch on
the ground around it takes away the share of the sky the box hides (its
exact view factor) and, a few centimetres from a sole, the sun it blocks,
out of the light the renderer puts there (eo-render `agents_draw.wgsl`
`ag_contact`, in the agents' glass pass; none in a tunnel's bore, where the
bore's own light draws the body). Name tags hang over each head as it is
drawn, fade with distance (opaque to 12 m, 0.35 at 25 m, gone at 40 m),
hide behind buildings and, from a GPU depth probe of the frame, behind
anything nearer than the head (a passer-by, a pole, another player), and
step aside or up with a leader line rather than cover another tag or a
face. In the window, 1 to 4 wave, point, crouch and take a selfie, 0
stops, and T fast-travels to the next landmark viewpoint
(`assets/landmark-viewpoints.json`; the server checks the request and
lands the player there half a second later).

```sh
./target/release/eo-server bots --connect 127.0.0.1:47800 --count 12 --landmarks   # bots that walk up to the viewpoints, emote, travel on
./target/release/eo-app --connect local --net-shots scenes.json --out DIR --width 1600 --height 900 [--pair-before DIR2]   # landmark captures (eo-app/src/net.rs); DIR2: the same instants with --no-remote-bodies --no-name-tags
```

## Command-line switches

`eo-app --help` prints the main bench and streaming options. The most useful
switches are below; each mode (`--play`, `--ui`, `--connect`) rejects a
switch it does not take.

### Modes

| Switch | What |
| --- | --- |
| (none) | Windowed fly-through |
| `--start-underwater` | Start the fly camera just beneath the Bay, looking up toward the skyline |
| `--beaver-house` / `--no-beaver-house` | Opt in to the furnished three-storey terrace at 21 Beaver Street (off by default). With `--play --beaver-house`, start outside the shut front door. Press E at the handle to open or close it from either side. Walk up the stairs to the bedroom and press R beside the bed to wake at 07:00. The top floor is a workroom. The [Blender builder](../scripts/blender-buildings/build_beaver_terrace.py) accepts `-- --blend PATH --parts DIR` to save the editable scene and individual house and furniture GLBs outside the checkout. |
| `--house-finishes` / `--no-house-finishes` | With `--beaver-house`, use the Southern California courtyard design at the same Beaver Street address. It has a private path with clay-tiled steps and a planted gravel bed, a deep arched entry, a rounded stair bay, clay-tile roofs, pale photographed floorboards and locally reflected kitchen lighting. The architectural reference is the [SurveyLA Mediterranean and Indigenous Revival survey](https://planning.lacity.gov/odocument/097f6db5-feee-43f5-a448-fd140763de90/MediterraneanandIndigenousRevivalArchitecture_1893-1948.pdf). Rebuild the [floor scan atlas](../scripts/blender-buildings/prepare_beaver_floor.py), run the Blender builder with `-- --house-finishes` and the desired scene/component output paths, then run [the Blender reflection baker](../scripts/blender-buildings/bake_beaver_reflections.py) against the exported house. |
| `--house-patina` / `--no-house-patina` | With `--beaver-house`, opt in to the furnished courtyard with scan-derived plaster, gravel, fired clay, painted timber and linen. Adds a trained bougainvillea, a wrought-iron stair rail, casement sashes, projecting sills and rainwater fittings. The front glass reflects day and night captures of the actual block. The upstairs linen quilt is settled against a mattress in Blender and exported at rest. Turning it off with `--house-finishes` keeps the previous courtyard. The [surface builder](../scripts/blender-buildings/prepare_beaver_surfaces.py) verifies its photographic inputs from an external cache. Pass `-- --house-patina` to the Blender house builder and kitchen reflection baker. The [glazing baker](../scripts/blender-buildings/bake_beaver_glazing.py) takes an external capture directory and `--capture` to regenerate the two street panoramas. |
| `--house-furniture` / `--no-house-furniture` | Opt in to the furnished 21 Beaver house with sewn sofa cushions, a wool carpet, a six-seat dining table, a sideboard, and a wood coffee table. Furniture and its collision use physical metres inside the surveyed footprint. The indoor camera follows the standing or crouching character’s eye height in play mode. Use `--no-house-eye-camera` to retain the chase camera. An `EO_CAPTURE_POSES` entry can include `"player": {"feet": [x, y, z], "yaw": 0}` to pose the loaded game avatar as a scale reference. Reuse the previous sitting room with `--house-patina --no-house-furniture`. The [material builder](../scripts/blender-buildings/prepare_beaver_furniture.py) verifies the rug photograph and timber scans. Pass `-- --house-furniture` to the house builder and kitchen reflection baker. Run [the furniture exporter](../scripts/blender-buildings/export_beaver_furniture_parts.py) against the saved Blender file to export the fifteen loose furniture and prop GLBs and the hinge-pivoted front door with embedded materials. The closed door measures 0.96 × 2.05 m on site and opens with E from the recessed landing or hall. |
| `--house-photo` / `--no-house-photo` | Load the furnished 21 Beaver reference house with interlocking tile, the surveyed frontage tree, a 285 mm stair going, garden beds, sewn bedding and waxed boards. The camera meters the glazing on the occupied floor. For comparison with a shifted architectural lens, an `EO_CAPTURE_POSES` camera may specify `projection_shift_ndc: [x, y]`. Zero centres the optical axis. The courtyard includes the source scene’s citrus and grasses. Run the [planting exporter](../scripts/blender-buildings/export_beaver_planting.py) in Blender with the finished editable scene open to rebuild its portable meshes. The terrace, kitchen reflection, surface and floor builders accept `--house-photo`. After building the terrace and kitchen reflections, run the [glazing baker](../scripts/blender-buildings/bake_beaver_glazing.py) with an external capture directory and `--capture --house-photo`, once for the street and again with `--rear`. The baker uses `--no-house-glazing` to exclude reflections of the probe being baked. |
| `--house-table-light` / `--no-house-table-light` | Opt in to the measured pendant on the dining table, fruit and crockery. Rebuild from the packed house with the [table light baker](../scripts/blender-buildings/bake_beaver_table.py). A separate receiver just above the wood resolves dish shadows. The place settings carry light measurements on both sides of their surfaces. |
| `--house-oak-finish` / `--no-house-oak-finish` | Use the packed dining boards’ grain relief, scanned roughness, thin wax and measured room reflections. [Blender bake](../scripts/blender-buildings/bake_beaver_oak.py). |
| `--house-oak-joinery` / `--no-house-oak-joinery` | Use the Blender cut-face material at both ends of each dining plank and the installed fixtures measured on its rounded edges. Combine with `--house-oak-finish` for the waxed tops and `--house-table-light` for the place settings. [Source bake](../scripts/blender-buildings/bake_beaver_table.py). |
| `--house-front-daylight` / `--no-house-front-daylight` | Light the fitted front garden with directional sky and reflected sunlight measured in the editable house. Six positions follow the sloping bed. Daytime fields follow the city clock and blend toward a separately measured overcast response. The game still calculates direct solar shadows. This option selects the street garden. Generate solar samples with `cargo run --release -p eo-look --example site_daylight`, run the [Blender survey](../scripts/blender-buildings/survey_beaver_front_daylight.py) on the packed garden house, then run the [daylight cook](../scripts/blender-buildings/cook_beaver_front_daylight.py). |
| `--house-fired-stoop` / `--no-house-fired-stoop` | Use the individually modeled terracotta landing and stair at 21 Beaver Street. Six clay courses follow the installed stair height. The two arch piers extend to the local grade. With the fitted porch lamp, the clay receives the [measured light on the steps](../scripts/blender-buildings/bake_beaver_stoop_light.py) under the current sky. [Blender build](../scripts/blender-buildings/build_beaver_stoop.py) · [Surface preparation](../scripts/blender-buildings/prepare_beaver_stoop.py) · [Runtime cooker](../scripts/blender-buildings/cook_beaver_stoop.py). Disabled by default. |
| `--house-porch-lamp` / `--no-house-porch-lamp` | Light the entrance from the fitted six-watt opal shade. The measured field includes the fixture hood, bracket and arch. Five surface charts carry diffuse light on the plaster. The swinging door casts a live shadow. With the site and Blender cameras, the approach uses the source exposure and retains the lamp color at night. Rebuild from the editable house with the [visibility survey](../scripts/blender-buildings/bake_beaver_porch_light.py), [surface bake](../scripts/blender-buildings/bake_beaver_porch_surfaces.py) and [atlas cooker](../scripts/blender-buildings/cook_beaver_porch_light.py). Time the approach with `--bench --segments house_porch`. |
| `--house-joinery-light` / `--no-house-joinery-light` | Use the measured diffuse light on the actual casement timber, putty, ironwork and painted entrance. The live material supplies the specular highlight. |
| `--house-window-optics` / `--no-house-window-optics` | Trace reflections from either side of the front and rear windows through the furnished Blender scene. This enables the photo house and uses its glazing. Measure the moving reflection with `--bench --segments house_windows`. |
| `--house-wall-daylight` / `--no-house-wall-daylight` | Opt into the Cycles diffuse light measured on the 21 Beaver street and yard walls, both returns, round stair bay and porch. The sun and its shadows follow the live city. Measure the approach with `--bench --segments house_frontage`. |
| `--house-site-camera` / `--no-house-site-camera` | With `--blender-camera`, use the packed scene’s daylight exposure near the house exterior. The approach and entrance blend into the city and room meters. |
| `--house-street-garden` / `--no-house-street-garden` | Fit the sloped street planter with separate agaves, deergrass, mineral mulch and weathered render. The native materials use the UV surfaces from the [editable Blender garden](../scripts/blender-buildings/build_beaver_street_garden.py). Measure the approach with `--bench --segments house_garden`. |
| `--house-window-linen` / `--no-house-window-linen` | Fit the editable five-pleat flax blind, woven lift tapes, cords and brass rings at the rear dining window. The cloth uses separate Cycles measurements for its indoor and outdoor faces under the current lamps, sky and sun. [Blender assembly](../scripts/blender-buildings/build_beaver_window_linen.py) · [Light bake and portable export](../scripts/blender-buildings/bake_beaver_window_linen.py) · [Native cooker](../scripts/blender-buildings/cook_beaver_window_linen.py). |
| `--house-kitchen-light` / `--no-house-kitchen-light` | Use measured room reflections on the fitted kitchen, light from the two hood spots on the backsplash, and the authored oak on the chopping board. With `--blender-camera`, the source lens blends in at the ground-floor entrance. Bake the [kitchen lighting](../scripts/blender-buildings/bake_beaver_kitchen_light.py) and [six board faces](../scripts/blender-buildings/bake_beaver_kitchen_board.py) in the packed fitted scene, both with `-- PORTABLE_DIR EXTERNAL_SURVEY_DIR`. Run the [kitchen cooker](../scripts/blender-buildings/cook_beaver_kitchen_light.py) with `EXTERNAL_SURVEY_DIR/kitchen-light-survey.npz PORTABLE_DIR/fitted-room.glb`. |
| `--house-fitted-finishes` / `--no-house-fitted-finishes` | Opt into the fitted dining room with the source walnut varnish, ceramic glaze, chair and table finishes. Full-sphere Cycles measurements supply local reflections. Dedicated diffuse charts preserve the lighting on the bowl, folded linen and individual boards. The negative switch restores the fitted room’s previous material response. Rebuild in the packed fitted scene using the [surface baker](../scripts/blender-buildings/bake_beaver_fitted_finishes.py) with `-- PORTABLE_DIR EXTERNAL_SURVEY_DIR`, then the [finish cooker](../scripts/blender-buildings/cook_beaver_fitted_finishes.py) with `SURVEY.npz PORTABLE_DIR/fitted-room.glb`. |
| `--house-fitted-dining` / `--no-house-fitted-dining` | Fit the Blender dining table, six chairs, kitchen, stair, and rear window at 21 Beaver. Uses their authored UVs and matching collision. For the calibrated daytime view, also enable the dining meter, Blender camera, downstairs light, dining light and floor reflections. From the fitted scene, run the [room baker](../scripts/blender-buildings/bake_beaver_bedroom.py) with `-- meter --scene "Dining · site daylight" --exterior-blend ORIGINAL.blend --output-dir LIGHTS`. Install the portable meshes and measured lighting using the [fitted room cooker](../scripts/blender-buildings/cook_beaver_fitted_room.py) with `PORTABLE --lighting LIGHTS`. Opt-in. |
| `--house-floor-reflections` / `--no-house-floor-reflections` | Reproduce the ground-storey oak strips and sample the furnished room's directional reflections under the current sky, sun and installed lights. [Source bake](../scripts/blender-buildings/bake_beaver_floor_gloss.py). |
| `--house-dining-meter` / `--no-house-dining-meter` | Meter daylight on the ground floor using its measured sky return and visible window area. It corrects the dome-estimate meter; with the scene meter on (the default) the frame's own reading sets the exposure, and `--no-scene-meter` selects this meter. With `--blender-camera`, the furnished source camera and the calibrated white card set the interior exposure ceiling. [Dining measurements](../public/assets/buildings/beaver-terrace/finishes/patina/furniture/photo/downstairs-daylight.provenance.json). |
| `--house-downstairs-light` / `--no-house-downstairs-light` | Opt in to the furnished ground-floor lighting survey. The ceiling, stairs and furniture share the Cycles window and fixture measurements. Rebuild with the [room baker](../scripts/blender-buildings/bake_beaver_bedroom.py) and the `downstairs` product. Combine with `--house-dining-light` to resolve chair shadows on the oak. |
| `--house-dining-light` / `--no-house-dining-light` | Opt in to the furnished house with Cycles lighting on the ground-floor boards. The 19 W pendant casts the shadows of the installed chairs. Window light follows the city sky and sun. Bake the two pages in the packed house with the [floor light baker](../scripts/blender-buildings/bake_beaver_dining.py), passing an external output directory, `--install` and `--reference-key R G B` from a clear-noon capture. Measure with `--bench --segments house_dining`. |
| `--house-mission-roof` / `--no-house-mission-roof` | Fit scanned, two-piece clay tiles to the gable and rounded stair bay at 21 Beaver. This opts into the photo house. Rebuild the mesh and material pages with the [Blender roof builder](../scripts/blender-buildings/build_beaver_mission_roof.py) on the staged house, passing an external output directory, the verified source-scan directory and `--runtime`. The roof timing path is `--bench --segments house_roof`. Disabled by default. |
| `--blender-camera` / `--no-blender-camera` | Display scene-linear light through the measured sRGB response of the furnished house’s Blender camera. Applies to the full view in play and captures, including water optics, in place of the filmic display and the camera look (the `--look cinematic` and `--photo-finish` passes keep their own). The existing exposure meter and night adaptation remain active. Its shader code is compiled out without it (`SF_BLENDER_CAMERA`). Calibrate with the [camera chart](../scripts/blender-buildings/calibrate_beaver_camera.py). Disabled by default. |
| `--house-blender-bedroom` / `--no-house-blender-bedroom` | Opt in to the Blender bedroom on the photo house. Its quilt uses the cutting pattern and baked wrinkle normals. The upstairs diffuse light uses six hemispheres per probe under a unit sky and four solar directions. The game keeps the sun, weather, fixtures and shadows live. Rebuild both pages with the [bedroom baker](../scripts/blender-buildings/bake_beaver_bedroom.py) on the editable scene, once with `-- quilt` and once with `-- light`. Measure the occupied room with `--bench --segments house_bedroom` and the photo house loaded. Disabled by default. |
| `--house-photo-lod` / `--no-house-photo-lod` | With the optional furnished house enabled, use a reduced mesh for material parts more than 120 m from the camera. Foliage and architectural detail retain their full geometry at the house. Disabled by default. |
| `--no-interior-lighting` | Disable the baked window and pendant light contribution in the Beaver Street house. |
| `--play` | The player instead of the free camera |
| `--test-character ID` / `--no-test-character` | Opt in to a demo avatar in `--play`, or restore the standard avatar. See [Demo characters](#demo-characters). |
| `--test-clip NAME`, `--list-test-clips` | Preview a named animation on the selected demo avatar, or print the roster and clip names. |
| `--car-door-animation` / `--no-car-door-animation` | In local play with a main demo avatar, use the paired entry and exit clips and the sedan's driver-door hinge when pressing F. |
| `--ui` | The interface shell: title, loading, HUD, pause menu |
| `--connect ADDR\|local` | Online client (with `--name`, `--spawn x,z,heading`) |
| `--bench` | Offscreen timing run over scripted camera paths; prints and writes JSON to `bench-out/` |
| `--bench --play` | Scripted walk and drive paths with the player |
| `--capture-ui SCREEN` | Writes a PNG of one screen: `title`, `loading`, `settings`, `pause`, `map`, `hud` or `all`; also (not in `all`) `settings-hyper` (the settings panel's presets with Hyper real chosen and the "Lighting and detail" row with its note), `settings-world` (its World block), `pause-settings` (the pause sheet's graphics rows), `photo` (the photo mode panel's Camera page over a frame through its pipeline, focus peaking on) and `photo-look` (its Look page, monochrome) |
| `--ui-bench` | Interface cost over the street walk and each full-screen menu |
| `--audio-render all --out DIR` | Offline sound mixes; no GPU, no audio device |

### World and view

| Switch | What |
| --- | --- |
| `--city ID` | The city this process runs (default `sf`; as `EO_CITY`). An unknown city with no `public/data/<id>/` folder stops the program at start; see "The city" |
| `--time-of-day H` | Hour of the day, 0 to 24 (default 12) |
| `--weather KIND` | `clear`, `overcast`, `fog`, `drizzle`, `rain`, `storm`, `damp` (a street an hour after rain: the film and puddles, drying patches, no rain, a clearing deck), or `schedule` for the changing weather |
| `--weather-seed N`, `--world-time S` | Seed and clock of the weather schedule |
| `--moon-day D` | Day of the lunar cycle |
| `--sky-quality low\|medium\|high` | Cloud and atmosphere quality |
| `--cloud-depth-haze` | A low-deck cloud seen over the ground (below the horizon from inside or above the deck) takes the aerial perspective of its own depth and hides the haze behind it, instead of the haze of the whole path to the ground in front of it (a blue veil cut at the horizon). Not under a weather veil (fog, drizzle, rain, storm), where those frames stay as they were. Off by default until reviewed under the visual gate; `--no-cloud-depth-haze` restores the frame |
| `--agent-density N` | Multiply the traffic and pedestrian population (1 to 64) |
| `--width W --height H` | Frame size (default 1920 x 1080) |
| `--msaa 1\|4` | Multisampling |
| `--no-vsync` | Present without vertical sync |
| `--far M` | Camera far plane in metres (default 4200) |
| `--shadow-map N` | Sun shadow map size (default 3072) |
| `--quality low\|medium\|high\|hyper` | Quality tier (default `medium`, the street look: `--grime 1`, `--stand-ins`, `--surveyed-furniture`, `--tree-basins`); see [Quality tiers](#quality-tiers). A switch the tier sets, given anywhere on the line, wins over the tier |
| `--light-shadows [N]`, `--light-shadow-moving`, `--headlight-shadows [N]` | Shadows of the street lamps and headlights (eo-render `light_shadow.rs`, `light_shadow*.wgsl`; all off by default; a level left out is the `high` tier's). `--light-shadows N` (lamps, rounded up to a multiple of 16, at most 48): the N street lamps nearest the eye each keep a 512 px depth map, straight down from the luminaire over 72 deg from the nadir, drawn once (at most 2 new maps a frame, nearest first) from the city's objects at the level drawn, the props and the parked cars, and kept while the lamp stays selected; `--light-shadow-moving` draws the 4 nearest again every frame with every car and person; `--headlight-shadows N` (at most 8) gives the N nearest vehicles with their low beams lit a map each every frame, over both beams, from everything but the vehicle itself. One depth atlas (16 + 2: 2560 x 2048, 12.1 MB; 48 + 4 + 8: 4096 x 4096, 35.1 MB) at the look's group 1 binding 17, its table at 18; the lights' order and every light cluster's list become stable (nearest first, the same frame after frame and run after run); each lit surface's lamp light is multiplied by its occlusion and its map (four bilinear compares); the lit fog (`--lit-fog`) reads the maps too; `--light-shadows` also draws the street lamps in SF's 3000 K LED colour as a night-adapted eye sees it (eo-sky `lights::led_street_lamp_color`; 0xffc46a otherwise). Selected, culled and drawn on the GPU (no read-back), timed in the lighting set's `light_shadows` and `headlight_shadows` slots; nothing runs by day. `--no-light-shadows`, `--no-light-shadow-moving`, `--no-headlight-shadows` restore the frame |
| `--lit-fog [1\|2]` | Fog lit by the street lamps and headlamps (eo-render `lit_fog.rs`, `lit_fog.wgsl`; eo-sky `lit_fog`): a froxel volume on the light clusters' frustum (1: 160 x 90 columns x 64 log slices over the clusters' 0.5-300 m, 22.1 MB; 2: 240 x 135 x 96, 74.6 MB), filled between the sky's volume and its resolve with the volume's own fog at each froxel (the marine layer, the weather's veil, a continuous low deck, the haze, rain) and the light each clustered lamp sends toward the eye through the droplets' forward lobe (Henyey-Greenstein g 0.9, widening with the optical depth of the light's path; street luminaires with their tail out to the horizontal, so a lamp seen down the street is ringed by its glow), temporally blended at a low history weight with the history held near the new value (a moving beam leaves no trail), integrated front to back and added by the resolve at each pixel's depth; a light with a shadow map (`--light-shadows`, `--headlight-shadows`) lights only the fog it reaches, and the luminaires' own air light is not drawn where the volume draws it. Nothing by day or with no lamp lit (the passes skip, the slot is an empty span). Timed in the lighting set's `lit_fog` slot; the `high` tier sets 1 and `hyper` 2; `--no-lit-fog` restores the frame |
| `--cascade-blend` | The sun cascades hand over to the next over the last fifth of a cascade's slice (a smoothstep to the split) instead of switching at the split. The city, agents, landmark wires, CC0 decals and props take it; the far layer (past the cascades) has nothing to blend; the water and the shafts keep the switch (no visible change there) |
| `--far-shadows [1\|2]` | Sun shadows past the cascades' 160 m from a cached depth map round the camera: 1 one ring (2 km across round a street-level eye, growing with the eye's height to about 6.7 times it, up to the far plane: the far plane's 4.2 km from 300 m up), 2 a second ring out to the far plane (4096 px, Depth16, two layers a ring: 64 MB a ring). A ring is redrawn a quarter (one scissored tile) a frame, only after the key light has turned 0.05 degrees or the camera has moved an eighth of the ring from its fit; casters are each building's footprint prism or, while the far layer holds it, its cell's mesh, the terrain as drawn, the structures' coarse concrete and the landmarks' far items. Sampled in the cascades' fade (120-160 m) and past it by the city, agents, landmark wires, CC0, the far cells, far trees and lights, and the sea; each ring fades out with the ground distance from the eye. Props keep the cascades alone (Apple's shader compiler); the shafts end at 160 m as before |
| `--shadow-slope-bias` | The sun cascades' casters drawn with a slope-scaled depth bias (1.5 depth slopes a texel, at most 0.002 of the light range): surfaces the sun grazes (a viaduct's fascia, a wall nearly edge-on) no longer shadow themselves in stripes. The `high` and `hyper` tiers turn it on; `--no-shadow-slope-bias` |
| `--grime [1\|2]` | Surface weathering that reads at normal viewing distance (eo-render `weathering.rs`, `weathering.wgsl`; off by default, so the frame is as before): walks at an aged, soiled mid grey (LBNL weathered concrete 0.20-0.30, drawn at 0.225) with each scored slab its own pour and a few lighter replacement slabs, darker joints, a dense trodden-gum speckle that keeps its mean at any distance, blotchy stains and dirt along the kerb and (decals) the building line; kerbs grimy up the face with crumbled arrises and, at each corner on the vehicle approach side, the daylighting's red paint (`no-parking-crosswalk-daylighting`, 20 ft) faded and chipped; carriageways with a quilt of trench patches and repaved pieces in different greys with sealed saw cuts, cracks where the old concrete base's slabs meet under the asphalt (transverse a slab apart and longitudinal along the lanes, on a cell net stretched along the road; some sealed with a 2-3 in bead of binder and the squeegee's film, black fresh and dusty grey aged, the rest open hairlines with ravelled edges), more oil down the lane centres, darker gutter pans and worn thermoplastic markings (soiled, blackened in long tyre streaks along the line, worn through to the aggregate in fine specks, a few small chips; the scanned road-line mask's holes and marks kept at a third, since the scan repeats along the line); facades washed down below every sill line (some rust-stained), sooted under the roof edge and on old buildings' upper storeys, splashed at the foot, sun-faded on the walls the day's sun reaches most, each building its own age; and patterns that still read from a block away (50-200 m, where the sill streaks average out): soot and rust plumes down from the roof edge, damp patches with a tide line at the foot, and on painted fronts paint blocks repainted in a paint that does not quite match (most on the ground floor) or sun-faded; Blender-built buildings the plumes and damp, far buildings (the far layer) each their own tone; cars dusty on the lower body and grimy round the wheel arches, older ones' paint dull, each car its own; the kit buildings' windows (stage W5): a dirt film on the glass (haze that blurs and dulls the reflection, grime against the frame and in the bottom rail's tide band, run-off from the head, dried rain spots, more on old buildings and on their unwashed upper storeys, shop glass washed often and curtain walls on a contract, hand grease on shop doors; the lit room behind held back by it), old painted sashes and frames chalked and peeling to grey wood or an older coat, dirt on the trim's ledges and a dark drip edge under them. Albedo and roughness only (and the glass's metalness, clearcoat and opacity). Level 2 adds a second gum scatter and deepens the plumes and repaints. With `--structures` the freeway concrete weathers by each structure's era (eo-structures `Era`: the 1955-1971 viaducts and ramps heavily, the rebuilt Central Viaduct and Bay Bridge West Approach less, the Presidio Parkway hardly): soiling in water-stained blotches, run-off streaks down the fascia from the barrier top and on down the girder, down cap faces, walls and columns (some rust-coloured or white with efflorescence under joints and bearings), salts leaching from the soffit's joints, splash-back at column and wall feet, grime along the barrier toe; with `--tunnels` the bores' tile is sooted over the vault and in the grout, road-sprayed over the bottom metre, unevenly glazed with a few stained and replaced tiles (eo-render `structures.wgsl` `sx_weather`, `sx_tile_weather`). The kerb paint and building-line dirt are street decals and need the CC0 sets (`EO_CC0_ROOT`); the rest is procedural and needs nothing. The `medium` (default, since the owner's approval of 2026-11-20) and `high` tiers set 1 and `hyper` 2; `--no-grime` |
| `--street-life [1\|2]` | The small things that say people use a street (eo-render `street_life.rs`, `street_life.wgsl`; off by default, so the frame is as before), as street decals placed per tile by deterministic rules and drawn in the material of the surface they lie on: paper scraps, receipts, cups, wrappers, caps, napkins, cigarette butts and torn bits on the walks and against the kerb in the gutters, dead leaves under the surveyed street trees (DataSF street tree list), grit and sand drifts in the kerb corner and along the building line, cardboard and bags on neglected stretches; clusters metres long with a dark wet halo that still read at 30-80 m (drifts against the kerb and along the building line, a pile at each surveyed storm-drain inlet, a bin's spill at the stops and corners); heaps at the wall's foot (bags, a leaning sheet of cardboard, a stained mattress); on the ground floors at the building line (every kit material but glass) bold graffiti: fat-cap and marker tags (2.5-7 cm strokes, some two-tone) in a low and a high band, throw-ups 0.5-1.25 m tall with drop shadows, drips and overspray, on the hottest walls a field of old faded tags and multi-colour pieces with a 3D block, buffed-over patches and wheat-pasted posters; round the freeway columns' bases (`--structures`) the same, covered to 2-3 m. Densities by land use (the building-metadata packs' `use`, else the OSM tags: industrial and vacant fronts most, shops some, homes little, civic buildings none), foot traffic (the surveyed stops and shopfronts), corners, the street's class and the decks overhead; each block side its own care (some swept and buffed, some neglected). No letters, names or marks anywhere: tags are meandering strokes with curls and hooks on no alphabet, throw-ups and pieces merged blobs and random strokes, posters colour fields, bars and dots. On the kit buildings' glass (stage W5): stickers on shop doors and in a corner of other shop glass (opening-hours plates, card marks, an alarm firm's square: plain shapes and colour fields), tags scratched or acid-etched into ground-floor panes where the wall beside them carries tags (jagged tangles, no letters), paper, kraft paper, newspaper sheets, board or soaped-over glass inside vacant shops (dark at night), and potted plants on flats' sills seen in parallax behind the glass (more on older buildings; dark against the lit room at night). Level 2 is a step denser (more litter, tags, posters and heaps) and adds stickers, utility locate marks and pigeon droppings under the decks. Needs the CC0 decal grid (`EO_CC0_ROOT`). The `high` tier sets 1 and `hyper` 2; `--no-street-life` |
| `--stand-ins` | A street-prop kind whose GLB is absent from the checkout draws a procedural model of the San Francisco design at the GLB's size (eo-render `props_lib2.rs`, stage W2a) instead of a grey box; with every GLB present it changes nothing. On in the `medium` (default, since 2026-11-20), `high` and `hyper` tiers; `--no-stand-ins` |
| `--surveyed-furniture` | The street-furniture walk fills the gaps between surveyed items with what a San Francisco footway has (eo-props `furniture::surveyed_first`): a slot its hashed walk gives to a kind rare on SF footways (bollards, planters, barricades, scaffolding, newsracks) stays empty, and one it gives to a street-commerce kind (benches, bins, post boxes, bike racks, café sets, sandwich boards) stays empty unless the frontage there trades; the walk steps on as if the item stood there, with the same draw. Surveyed, observed and forced items are as before. On a citywide sample of 265 tiles: bollards 4,486 to 0, planters 1,588 to 0, newsracks 726 to 0, bins 1,717 to 179, benches 1,305 to 127, post boxes 1,045 to 131; trees, meters and signs unchanged; hydrants 1,508 to 1,250 (an emptied slot takes a placed item's step); parked cars 3,784 to 3,981 (fewer kerbside items in the way). Render-only (the props are not in the collision world or the server). On in every tier; `--no-surveyed-furniture` gives the JS walk as ported |
| `--tree-basins` | A street tree's basin under each tree and palm the furniture walk places on a footway (eo-props `basins.rs`, eo-render `props_lib.rs` `Model::TreeBasin`): a panel flush with the walk whose bed is drawn in the props shader (props_draw.wgsl `pr_basin`): the scanned CC0 `park_dirt` soil where the scanned sets are on (`EO_CC0_ROOT`), else drawn grain, clods and grit, under damp patches and the watered ground round the trunk, the root flare (five tapering roots, read from the trunk's place in the instance's `variant`), leaf litter piled against the cut edge, a cigarette end now and then, moss by the edge and the cut face's shade line; a fringe past the edge keeps only the crumbs and leaves spilled onto the walk (cutout pipeline); centred on the trunk and squared to the kerb, moved out to clear the curb top, laid at its highest corner's ground plus the street's marking lift and tilted with the street's grade along the kerb, so it is never buried on SF's slopes. Its size is the minimum basin of SF Public Works Director's Order 187,246 for the footway's surveyed width (`street-tree-basin-sf`: 3 x 4 ft from 7 ft 6 in, 4 x 4 ft from 12 ft, 5 x 5 ft from 13 ft; across the walk x along the kerb; a narrower footway's older planting the smallest). Trees off a footway (medians, parks) get none. On a citywide sample of 177 tiles: 1,644 basins for 1,643 trees and palms (3 x 4 ft 380, 4 x 4 ft 165, 5 x 5 ft 1,099). Three levels, drawn to 110 m, no shadow. Render-only. On in every tier; `--no-tree-basins` gives the trees standing on bare paving as before |
| `--probe-grid [1\|2]` | Reflection probes on the streets round the camera in place of the single cube at the viewer: 1 four probes of 128 px, 2 nine of 256 px (in an array with two spare slots: 7.1 / 49.5 MB with the face target and table). Anchors at every junction's centre and along every drawn street's centreline at most 32 m apart, 1.7 m over the street datum, none inside a building; the set is the probes nearest a point 24 m ahead of the eye, each captured once when it enters (one face a frame in all, the single probe's deferral rules) and again only when the clock's quarter-hour or the sky moves. A new probe fades in, a dropped one out, a recapture cross-fades from its old cube (0.6 s): no reflection changes in one frame. Every lit surface (city, glass with the canyon lift, agents, props, landmark wires, CC0, the sea) reads the two probes nearest it by distance (and the analytic sky past 250-600 m from any); the far layer reads the analytic sky. With it or `--far-shadows`, a camera jump starts a capture under way again (a cube's six faces under one camera's shadow fit). `--no-probe-grid` restores the frame |
| `--ambient-volume [1\|2]` | Large-scale sky visibility: narrow streets, courtyards and the ground under a deck get less of the sky's light than an open square, and what blocks the sky lights them instead (the rig's ground bounce), so nothing goes black. Baked on worker threads from the building prisms, the terrain and, with `--structures`, the decks, per 128 m tile round the camera (1: 4 m cells at least 430 m out; 2: also 2 m cells at least 170 m out; 24 layers to 80 m above the ground) and once over the whole city at 8 m, cached under `<cache>/ambient/`. Props and the far layer read the city-wide 8 m plane only (Apple's shader compiler does not take more in their shaders). Off by default; `--no-ambient-volume` restores the frame |
| `--ground-bounce` | With `--ambient-volume` (on with it unless `--no-ground-bounce`; nothing without it): light bounced up from the sunlit ground onto deck soffits, cap beam undersides, girder webs and walls facing a sunlit street. The volume's levels also bake the open ground's share of each cell's lower hemisphere (ground, roofs and deck tops with nothing over them; not the ground under a deck), weighted by how likely the ground round the cell is to be in the sun (its horizon of buildings and terrain: a narrow alley's floor bounces little); undersides read it shifted toward the sun by their deck's shadow. The shader takes the rig's ground lobe's sun part (it stands for a lower hemisphere of sunlit street) out of the lower hemisphere and puts the sunlit ground's exitance from the sun (albedo 0.20) x the cloud transmittance back over that share, so undersides read brighter towards an open edge and darker deep under (a lid over a closed yard keeps only the lobe's sky part); nothing changes facing up, with the sun down or in a cloud's shadow. Twice the volume's GPU memory. The city, the structures, agents and landmark wires take it; props and the far layer do not (Apple's shader compiler); past the volume's levels there is none |
| `--smooth-time` | The drawn hour follows the simulation's clock (eo-sim's fixed-step time, the server's with `--connect`; it starts at `--time-of-day` and stays there without a simulation, `--no-agents`), through keyframes of the look a clock minute apart blended each frame; the rig's quarter-hour rows through a monotone cubic; the moon takes the key over from the sun in a blend; vehicle lamps and the offices' morning share ramp instead of stepping; the exposure converges instead of snapping on a turn or a clock jump (a teleport still snaps it); the histories survive small weather steps. Off by default |
| `--rt-gi` | Ray-traced one-bounce diffuse light (a prototype; no tier turns it on). Inline ray queries (wgpu's experimental `EXPERIMENTAL_RAY_QUERY`) against the traced scene (eo-render `rt_scene`): acceleration structures built from the renderer's own vertex and index arena: the terrain, the street's flat far strips and plazas, the grade-separated roads' static level and the landmarks in 256 m cells, each resident kit tile's rung (the near rung where it is resident, else the mid one), and the hand-built models as they arrive, within 420 m of the camera (no agents, props, trees, water or the street's near packs: kerbs and paint). The city's opaque pass writes a thin G-buffer beside its colour (`rt_composite`: the indirect diffuse it added and what multiplied it, the vertex normal; the colour itself is unchanged); then, at half resolution, one cosine-distributed ray a texel from that surface: a ray that leaves the scene takes the rig's sky in its direction, a hit its Lambert radiance (the material's albedo, the kit paint and layer mean, the street class; lit by the sun through a shadow ray, the rim, and the rig's sky x 0.6 for the bounce beyond). Accumulated over up to 24 frames with reprojection and filtered by an edge-aware a-trous filter stopped by the surface's plane and normal and by the history's variance; a full-screen composite in the same frame puts it in place of the hemisphere light, the environment's diffuse (by the traced open share), the ambient volume and its ground bounce, and the screen-space bounce, with half the screen-space occlusion kept; it fades back to the rig's light from 260 to 340 m. The rest of the city pass (far layer, trees, props, agents, far shore, sky, glass) draws after the composite in a pass of its own and keeps the rig's light. Metal only (the one backend tested): on any other device it is off and the log says so in one line. `--no-rt-gi` (the default) leaves the shaders, the layout, the device and the frame as before. Tunables for experiments: `EO_RT_GI_*` (eo-render `rt_gi::RtGiConfig::from_env`; `EO_RT_GI_DEBUG=1` the traced light alone, `2` the open share, `3` the bounce) and the traced scene's `EO_RT_RADIUS`, `EO_RT_DROP`, `EO_RT_BUILD`, `EO_RT_KIT_NEAR`. The bench JSON's `lighting_passes_ms` times `rt_gi` (trace, temporal, filter; the acceleration-structure builds are outside it), `rt_composite` and `city_rest`, and `rt` reports what was traced. Cost (M5 Ultra, high tier, 1920 x 1080, a busy machine: load 15-30 with other sessions' GPU work; the lower of two interleaved runs' GPU frame medians against the frame without it): street_walk +0.7 ms, kit_street +0.0, drive +0.8, city_overview +0.4 (nothing is traced past 340 m there). Of it the trace and filter take 0.5-0.65 ms, the composite 0.6-0.8, and splitting the city pass so the rest draws after the composite 0.3-0.6; the city's early opaque draw is unchanged within the noise (stage R1 read the result in every lit pipeline, which cost that draw 1.0-2.5 ms). The bench's settle builds the traced scene round the camera before a capture is drawn |
| `--rt-reflect` | Ray-traced reflections (a prototype; no tier turns it on; with or without `--rt-gi`, one G-buffer for both). From the same G-buffer (the reflection the rig added, its Fresnel and occlusion weight, the roughness, the vertex normal), at half resolution, one ray a texel drawn from the surface's GGX lobe (the mirror direction below roughness 0.06) through the same traced scene: a hit takes its Lambert light, a ray that leaves the scene the analytic sky the rig reflects, scaled by the surface's environment class. Accumulated over a number of frames that grows with the roughness (none on a mirror, up to 12) and filtered as far as the roughness reaches; the composite puts it in place of the sky, probe and screen-space reflection on the streets, wet or dry, the buildings and their glazing, terrain and structures up to roughness 0.6, fading back to the rig's from 260 to 340 m. Not yet on car paint, props, the bay or the glazing's clearcoat (drawn after the composite: the rig's reflection), and what is reflected is lit diffusely, without props, agents, trees, water or emissive light. Metal only; `--no-rt-reflect` (the default) leaves the frame as before. Tunables: `EO_RT_REFLECT_*` (eo-render `rt_reflect::RtReflectConfig::from_env`; `EO_RT_REFLECT_DEBUG=1` the traced reflection alone, `2` its radiance, `3` the rig's reflection it replaces); the bench JSON's `lighting_passes_ms.rt_reflect`. Cost (as `--rt-gi`'s): alone street_walk +0.6 ms, kit_street -0.1, drive +0.7, city_overview +0.5 (the trace and filter about 0.2 ms, its composite 0.25-0.3, the split city pass as above); with `--rt-gi` street_walk +1.75, kit_street +0.6, drive +1.4, city_overview +1.1. |
| `--photo-finish [1\|2]` | A photographic finish (eo-render `photo.rs`, `look_photo.wgsl`; eo-look `tone`, eo-sky `photo`; off by default, so the post pass and the sky are as before): the post pass becomes a camera on the resolved frame. Its response keeps the old chain's neutral curve (middle grey lands where it did, so the exposure means the same) on each colour's brightest channel, keeps the colour's hue, pales bright colours toward white by as much as a per-channel curve would (a lamp's or a sunlit wall's core goes to white instead of clipping to a pure hue) and turns their hue a third of a per-channel curve's way in the shoulder; the grade adds no saturation or vibrance and rolls its brightness off to white instead of clipping. The sensor adds noise in the scene's units (shot noise and a read floor, by the ISO a phone camera at f/1.8 and 1/30 s picks for the scene's EV: base ISO by day, invisible; a few hundred on a lit street at night, a fine grain in the shadows), a new pattern each frame, after the TAA. The lens adds a residual fall-off (0.85 at the corners), lateral colour growing to about a pixel at the corners, and a bloom with a lower, softer threshold, more of a small source's light and less in the wide levels (a glow round lamps and glints, no veil). The sky's tables and the aerial perspective take San Francisco's measured air (IMPROVE's 50 km visual range row, an aerosol of albedo 0.9 under the 400 m marine inversion): a paler horizon and a warm-grey haze over the far city. Level 2 adds chroma noise and a smoother lateral colour. The `high` tier sets 1 and `hyper` 2; `--no-photo-finish` restores the frame |
| `--facade-clutter [1\|2]` | The things San Francisco fronts carry (eo-kit `clutter.rs`, stage W3; off by default, so the kit meshes and their cache key are as before): fire escapes on older multi-unit fronts (Tenderloin, Chinatown, Nob Hill, SoMa, the Mission most; one per stack of windows: slatted landings at each floor above the ground floor with picket railings, 60-degree stairs between them through a hatch, a raised drop ladder, knee brackets, a gooseneck over the parapet where it reaches; painted steel, mostly black, rusted by the building's wear; the port's own fire escapes are drawn this way in their place), awnings on shop and food tenancies without a shade (shed, dome, box and open retractable forms in the common fabric colours and stripes, sun-faded, a few torn), sign faces on the fascia boards and projecting blade signs (lit boxes or neon tubes on a dark board) carrying a generic word of the shop's category (stage S1: `SIGN_PHRASES`, CAFE, LIQUOR, DELI, LAUNDRY ...; never a name, a brand or a mark) in a bold, condensed, serif or script face found among the system's fonts at start (drawn in memory, never written to disk; with none installed, W3's colour fields and shapes), beside an emblem or in a border, painted, back-lit (letters over a dim face, or the face lit through under the tone curve's clip) or in neon tubes with their glow, faded by the building's wear; stacked letters on tall blades; lit by night where the shop is lit (`draw.wgsl` `fc_lit`: with `--shop-light` where the shop's own light is on, dimmed to its security level, else by the shops' lit share), roll-down security shutters (some down), bars over older ground-floor windows, downspouts at the party walls with their conductor heads and straps, meters, gas meter sets, conduit and the standpipe connection at the base, and on flat roofs chimneys with clay pots, vent stacks and flue caps, satellite dishes aimed at the south-south-east sky and TV aerials. Nothing passes through another piece or the plan's own parts, and nothing stands out over the walk past `sidewalk-width-sf-neighborhood-residential` less `sidewalk-edge-zone-sf` (the alley widths on a service way; awnings and signs also under the code caps and the 8 ft clearance). Near level all of it, mid level a simplified version, far level none. Level 2 adds window air conditioners (rare), dishes on fronts, pipe scaffolding and boarded shops. The kit tiles cook into their own cache folder with it. The `high` tier sets 1 and `hyper` 2; `--no-facade-clutter` restores the meshes |
| `--shop-light [1\|2]` | Lit shop windows that carry the night street (eo-render `shop_lights.rs`, sky_lights.wgsl `lights_shops`, rooms.wgsl `rm_shop_light`; eo-sky `shops`; off by default, so the frame is as before): behind every shop window the kit draws (the kit planner's shop bays, planned again on worker threads once the kit city is loaded, a few seconds) a light 0.3 m inside the glass at the window's middle height, aimed out and a little down with the window's lobe, in its trade's colour as a night-adapted eye sees it beside SF's 3000 K street lamps (bars ~2300 K, restaurants 2700 K, shops 3500 K, markets and laundromats 4300-5000 K), at its window's luminance (bars ~16, restaurants ~40, shops ~75, markets ~120 cd/m2) times its glazed area, lit by its trade's opening hours with a per-shop spread (most shops dark after 19:00-21:00, restaurants until 22:00-23:00, bars until 02:00, a few markets, pharmacies and laundromats round the clock, a share of fronts vacant, a share of closed shops keeping a dim display or security light), so a block is mixed. Through the frame's light list: clustered (after every street lamp and headlamp: a crowded cluster drops shops first, and the lamp shadows' stable order ranks them last), occluded with `--light-shadows` (no map of their own), lighting the fog with `--lit-fog`; the room behind a kit shop's glass reads its light (lit in its colour at its window's luminance, or dark when the shop is closed), giving way to the rooms' own rule at each room's own distance over the last fifth of the reach. Stage N2: that room is the shop's own, filled by its trade (eo-sky `shops::fit_of`; eo-render `shop_rooms.wgsl`, read through the fronts table at group 1 binding 19): gondola runs and wall shelving stacked with goods (markets, liquor, pharmacies, hardware, books, flowers), clothing racks and a display table, tables and chairs under pendants with a counter and a lit kitchen pass, a bar's counter, stools and back bar, salon chairs facing a mirror wall, washers and stacked dryers, a gallery's framed pieces, a clinic's reception, a cleaner's bagged rails, a gym's machines; a back wall in the trade's colour; ceiling strips, troffers, downlights or track spots, the light falling to the back and the corners; now and then a person; colour fields and plain shapes, nothing that reads. One room behind every pane of the shop (its door and windows); its lit surfaces where the night exposure shows them (about a tenth of the window's luminance), its fixtures blown out; by day the same room through the glass; a closed shop dim under its security light. One vacancy rule (eo-sky `shops::vacant`, per shop): a vacant shop's lights stay dark (a few keep a work light), its room is emptied and dark and `--street-life` papers its glass; a front `--facade-clutter 2` boards up is vacant and never lit. `EO_SHOP_INTERIORS=0` (a diagnostic) keeps N1's rooms and W5's own vacancy. 1: within 160 m of the eye, one light a window; 2: to the light clusters' 300 m, a light every 2 m of window. Nothing by day. The `high` tier sets 1 and `hyper` 2; `--no-shop-light` |
| `--car-detail [1\|2]` | The cars' detail (eo-agents `vehicles::far_body`, eo-render `agents::Tiers::with_car_detail`; off by default, so the frame is as before). Without it each traffic body has four levels from the browser build: the full body within 22 m for the 2 nearest cars, LOD 1 within 60 m for the next 10, LOD 2 to 160 m, then three stacked boxes (36 triangles) to 400 m. With it the far slot is the body's own LOD 2 simplified at load (each material and wheel part on its own, by meshopt's clustering, to 0.2 m: about a pixel where the slot starts; 1,080-1,800 of LOD 2's ~5,900 triangles over the shipped fleet), in the same mesh slots, so the people's mesh budget is unchanged; the library is cached under a key of its own. 1: the full body within 30 m for the 6 nearest cars, LOD 1 within 90 m for the next 24, LOD 2 to 220 m, the far body to 400 m; 2: 40 m (12), 120 m (40), 260 m, 400 m. Shadow casters follow the same distances (cascade 2 casts the far body). Levels still switch without a fade, and nothing is drawn past 400 m (the moving traffic lives within about 240 m of the camera). The bench JSON records the level and the tiers under `car_detail`. The `high` tier sets 1 and `hyper` 2; `--no-car-detail` |
| `--look default\|cinematic` | The look profile (the cinematic look plan, stage L0; eo-look `cinematic`, `LookOptions::look`, `SkyOptions::cinematic`, the shader constant `SF_CINEMATIC`): `default` is today's frame on its physical references; `cinematic` is a graded open-world look (punchier contrast, warm lights against cool shadows, a richer golden hour, mixed night lamp colours, wet reflections), built by stages L1-L7. Every value it takes that departs from a physical reference the default keeps is a named constant listed in `CINEMATIC_DEVIATIONS` (eo-look `cinematic.rs`) and in the bench JSON's `look_profile`. `high` and `hyper` turn it on; `--no-look` (the same as `--look default`) turns it off wherever it stands. At stage L0 nothing draws differently yet: the switch, the compile-out constant and the deviation table only |
| `--structures`, `--tunnels` | Grade-separated roads (`eo-structures`: freeways, ramps, road bridges) and, with `--structures`, their tunnels; off by default, no tier sets them. A world switch: it changes collision and traffic, so `eo-server` takes it too and the handshake refuses a client whose setting differs from the server's. With it the street is built again with the structures' joins (`eo_structures::build_joined`; eo-app and `eo-server` alike, so they stand on the same street): a structure end where a street passes through or meets a junction is a leg of that junction (no kerb across its mouth), a stub ending at a structure is capped, a short bridge's stub climbs an approach embankment to the height its clearance needs, and the Central Freeway's columns stand in 13th Street's overlapping parking lanes; the structures stand retaining walls where that street meets them (eo-structures `walls.rs`): a wall with a coping over each face the street draws round a leg's junction, a walled fill with a barrier where a stub is raised past what its bank carries, a concrete edge beam under a kerbless stub's edge over the ground; the kit tiles of that street cook into their own cache folder. The props keep clear of the decks (trees become a smaller species or go, signal masts become pedestals or go, sign posts move along the kerb, lamps, furniture, overhead poles and wires under a deck and parked cars on a column go) and the built freeway decks get barrier-mounted luminaires every 50 m on both edges. Drawn by the city pipeline (`eo-render` `structures.rs`): every 128 m tile is one LOD group of the street's kind, its far and coarse levels static and its near level streamed by distance like the street's; the deck is the street's asphalt, the concrete a light warm grey with form panels, board lines and stain streaks (the CC0 board-formed scan when present), casting sun shadows at the level shown. `--tunnels`: tunnels draw and collide: bores (roadway, raised walkways behind a kerb, walls and a vault lined in glossy small cream glazed tile in grout, a glowing linear luminaire along the crown, a centre wall between twin bores), approach cuts with retaining walls (with a coping; the stubs lowered into them walled too), portal headwalls with a coping and an arch round each bore's mouth (twin bores each their own, the centre wall kept); a building over an approach cut or a portal's canopy is left out (as a building a landmark claims); the terrain (`scene::build_scene_with_cuts`) and the collision heightfield leave out the ground the cuts go through and the portals' canopies; inside a bore neither the sun nor the open sky light anything (only the daylight a portal lets in, falling off over its first 12 m), its lamps every 8 m under the crown are lit round the clock (100 lux on the roadway by day, the approach road's level by night, 4000 K) with an even interreflection off the tile, by day brighter over the threshold zone in from each portal (CIE 88: about 6 times the interior over the first 30 m, falling to the interior about 80 m in), and the exposure adapts to the bore over its first 20 m. A car (or the player) inside a bore is lit as the bore's own surfaces are (eo-agents `feed::in_bore` marks it with `AGENT_IN_BORE` and its depth in from the portal; eo-render agents_draw.wgsl `agent_bore_fs`, pipelines of their own made only when the world has bores: the bore's lamps and headlamps, its interreflection, the threshold zone and the portal's daylight; no sun, sky, rim or environment; `EO_AGENTS_NO_BORE_LIGHT=1` lights them as before, a diagnostic). Without the switch nothing is reserved, attached or drawn and the frame does not change |
| `--city-landmarks` | The landmark set a city builds from its own data file (`eo_data::CityId::landmarks_file`; Sydney's: the harbour bridge, the viaducts, the Opera House, the quay edge). **Off by default, opt-in.** All four parts are built: the harbour bridge as its **pylons alone** (four towers, each on its base's whole mapped ring; walls of the collision world): the landmarks file **holds its deck and its arch** (`bridge.held`, after the final review of stage 6: the deck departs from the standards table and what holds it up is in no cleared source), so no deck, pier, line or rib is drawn or collided and its carried carriageways are not among the structures ("Fix round after the final review" under "The city"); and the viaducts (the grade-separated roads of the city's structures file that `eo-structures` solves: decks on bents, drawn, collided and carrying the simulation's traffic on their level, with the street built again with their joins; every chain the solve holds stays unbuilt, and so does a deck that is solved and then reads wrong over its whole width against the joined street or the buildings: 26 of the 84 chains of the file's viaduct segments are built), and the Opera House (a podium and the shell rings the data gives a rise, drawn in place of its record's kit block and far box; drawn only: the record's prism stays in the collision world), and the quay edge (the wharf outlines as solid decks, their tops floors and their sides walls of the collision world; its wall along Sydney Cove's shore edge is held out, none of it built, by the stated rule `eo_landmarks::quay::WALL_HELD`, because against the ground the engine draws it stood as a ridge over the walk with water behind it; no terrain press). Without it, or with `--city-landmarks --no-harbour-bridge --no-viaducts`, Sydney draws, collides and drives as before ("The harbour bridge" and "The road decks" under "The city" have the matched runs). With it the far level cooks once more under another key, and with a road part on the kit tiles of the joined street cook into a folder of their own (sizes under "The road decks"). `EO_CITY_LANDMARKS=1` is the same opt-in from the environment. Its parts have kill switches: `--no-harbour-bridge`, `--no-viaducts`, `--no-opera-house`, `--no-quay-edge` (see [Kill switches](#kill-switches)); `--no-landmarks` and `--no-landmarks2` turn the whole set off. A world switch: the three parts that change collision and traffic (the bridge, the viaducts, the quay edge) ride the handshake's structures byte (bits 4, 8, 16 beside `--structures` 1 and `--tunnels` 2), so `eo-server` takes the same switches and refuses a client whose parts differ, naming both sides' switches. The opt-in says one line at start, also when it came from the environment; on San Francisco or a city without such a file the line says it has no effect. No tier sets it. See "The landmark opt-in" under "The city" |
| `--pedestrian-streets` | The street contract's pedestrian streets: the segments of the highway classes the contract declares drawn flush (a paved pedestrian surface without a kerbed carriageway or junction paint). **Off by default, opt-in, pending the visual gate**; `EO_PEDESTRIAN_STREETS=1` is the same opt-in from the environment. Its kill switch `--no-pedestrian-streets` (or `EO_NO_PEDESTRIAN_STREETS=1`) always wins (see [Kill switches](#kill-switches)). Read before any contract is loaded (`eo_structures::contract`); every run says one line naming the state and where it came from. Sydney's contract declares `pedestrian` flush (127 segments of 35 width-tagged ways, Martin Place among them; the George Street mall and Pitt Street Mall have no width tag and are not in it; see "Pedestrian streets are not drawn by default"); San Francisco's declares none, so neither switch changes San Francisco. No tier sets it |
| `--cache DIR`, `--no-cache` | Cache folder, or cook everything fresh |

### Bench

| Switch | What |
| --- | --- |
| `--frames N`, `--warmup N` | Measured and warm-up frames per path (720 and 60) |
| `--segments a,b,...` | Which camera paths to run, for example `street_walk`, `elevated_sweep`, `city_overview`, `authored_street`, `kit_street`, `drive`, `turn_around`, `waterfront`, `bay`, `bay_dive`; with `--structures` and built decks also `freeway_drive` (1.5 m over a built Route 80 deck near the I-80 approach, 150 m) and `under_viaduct` (1.7 m on 5th Street under the I-80 approach, sweeping across the deck). A list that names no path the city has is an error that names the city's paths |
| `--capture` | Also write PNGs of each path to `bench-out/` |
| `--structures-shots` | Instead of the timing, the grade-separated roads' capture card (`capture-structures-<label>-<name>.png` and a JSON list): the I-80 approach, the Central Freeway, Selby Street under I-280 and the Presidio Parkway, each from the street and from above, at 15:00 under the clear preset (weather seed 7); the poses are placed on the structures (built for the poses alone without `--structures`), so runs with and without them match; `EO_STRUCTURES_SHOTS=a,b` keeps some, `EO_STRUCTURES_SHOTS_HOUR=H` takes them at another hour, `EO_STRUCTURES_SHOTS_HDR=1` also writes each card's scene luminance (`.lum`: `EOLM`, width, height, f32 a pixel); `EO_STRUCTURES_SHOTS` naming them adds stage A8's cards: `join-leg-214`, `join-leg-215`, `join-leg-service` (a junction where a structure end is a leg, from the street and from above), `join-raised-306`, `join-raised-132`, `join-raised-203` (a raised stub's approach), `thirteenth` (the Central Freeway over 13th Street), `tunnel-macarthur-south`, `tunnel-macarthur-north`, `tunnel-broadway-west`, `tunnel-broadway-east` (`-out` 45 m out on the approach looking at the portal, `-in` 40 % into the bore looking back at it), placed on the street datum and on a tunnel world built for the poses, so runs with and without `--structures` / `--tunnels` match |
| `--light-shots` | Instead of the timing, the lighting reference cards (`capture-light-<label>-<name>.png` and a JSON list): an alley and a plaza at noon and at golden hour, the skyline and a hill's shadow at low sun, a parked row and a junction at night, under the I-80 viaduct at noon and at golden hour, a dusk strip of the kit street, and (`far-*`) the `city_overview` path's first frame and the `elevated_sweep` path's first and quarter frames at golden hour; `EO_LIGHT_SHOTS=a,b` keeps some, `EO_LIGHT_SHOTS_HOUR=H` draws every card at hour H; `EO_PROBE_STRIP=path[,frames[,m a frame[,turn]]]` instead walks a street (default `kit_street`, 120 frames of 0.5 m, looking 45 degrees across) one frame a step, reads every frame back and writes a CSV of the probes' finished captures and the largest change of a screen cell a frame, with the frames round each capture. Every capture card (`--capture`, the cards here) first waits for `--probe-grid`'s set to be captured; `EO_CAPTURE_SETTLE_PROBE=1` waits for the single probe's capture too (matched pairs). `EO_LIGHT_SHOTS_WEATHER=fog` (any `--weather` preset) draws every card under that weather instead of clear; `EO_LIGHT_SHOTS` naming `night-kit` adds `night-kit-street-0`, `-mid` and `-260` (the night_kit_street path's frames at night); `EO_LIGHT_SHOTS` naming `shops` adds `shops-castro-18th` (Castro Street from the south-east corner of 18th, looking up the block), `shops-castro-walk` (12 m up it on the east walk) and `shops-mission-24th` (Mission Street 12 m north of 24th on the east walk), at night; with `--shop-light` each card's JSON carries the frame's lights by kind and the clusters' fill (`shop_lights`); `EO_HEADLIGHT_STRIP=frames` (default 60) instead waits at the props card `junction`'s street for a car passing at over 5 m/s, stands 11 m beside its path and writes every frame of it crossing the view (`capture-light-<label>-headlights-fNN.png`, at night, fog unless `EO_LIGHT_SHOTS_WEATHER` says otherwise) with a JSON (`--lit-fog`'s cards; `EO_HEADLIGHT_STRIP_VIEW=behind` stands 9 m behind the car looking along its heading instead). With `--light-shadows` or `--headlight-shadows` each card's JSON carries the selection (`light_shadows`); `EO_LIGHT_SHADOW_ATLAS=1` writes the atlas as a grey PNG beside each card and `EO_LIGHT_SHADOW_MAPS_OFF=1` draws the maps but lets no light read them (a pair that shows the shadows alone). `EO_LIGHT_SHOTS=hero` draws the six key views of the cinematic look plan (`hero-castro-night`, `hero-mission-wet`, `hero-downtown-golden`, `hero-viaduct-golden`, `hero-embarcadero-blue`, `hero-aerial-golden`; bench `hero_views.rs`), each at its own hour, weather and sky seed with the sky's clock held at `--world-time` and the water's fixed while it settles, so two runs give the same frame; the viaduct card needs `--structures`; `EO_HERO_TUNE` tries other cameras |
| `--cc0-shots` | Instead of the timing, the CC0 scanned sets' matched cards (`capture-cc0-<label>-<name>.png`): the kit street at noon, golden hour and night, a sidewalk walk, one close wall per finish class, the kerb, the walk and a wheel path up close, plazas, seawalls, a beach and the city from above; `EO_CC0_SHOTS=a,b` keeps some, `EO_CC0_SHOTS_HOUR=H` draws every card at hour H (the `--grime` evidence is taken at 15) |
| `--clutter-shots` | Instead of the timing, the facade clutter's cards (`capture-clutter-<label>-<name>.png`): the kit and authored street paths at two frames, fronts the planner dresses at level 1 whatever the run draws (fire escapes in the Tenderloin, Nob Hill and Chinatown, shop fronts in the Mission, the Castro and Chinatown, a blade sign, an awning and the services up close, an escape from 110 m) and a roof from above, and (stage S1) lettered signs close up in the Castro and Chinatown and neon signs in shop windows in the Mission and the Castro, so a run with `--facade-clutter` and one without stand at the same places; `EO_CLUTTER_SHOTS=a,b` keeps some, `EO_CLUTTER_SHOTS_HOUR=H` draws every card at hour H (default 15) |
| `--dusk-strip` | Instead of the timing, the drawn hour moving at one camera (the kit street, sky in view): 40 frames a clock minute apart across sunset and 40 across sunrise (`capture-light-<label>-dusk-<nn>.png`, `-dawn-<nn>.png`), a CSV each of the mean luminance and its step from the frame before, and a JSON summary. With `--smooth-time` each frame is reached through the soft path, without it through one `--time-of-day`-style set a frame; `EO_DUSK_STRIP=dusk` or `dawn` runs one |
| `--out DIR`, `--label NAME` | Output folder and run label |
| `--check-budget` | Exit 1 if a path's median frame reaches the budget (10 ms; the `--quality` tier's when one is given) |
| `--check-max` | Exit 1 if any path's median, p95 or worst frame reaches the budget |
| `--photo-bench` | Every path through photo mode at the depth of field's heaviest (f/1.4 focused at 0.5 m); first the photo passes' own GPU time at each path's start with and without the depth of field, into `photo-cost-<label>.json` (and, with `EO_PHOTOS_DIR` set, one 2x capture) |
| `--worst-frames N` | How many of the worst frames to report |
| `--pace realtime\|60hz\|all-60hz\|none` | How the bench paces its frames |
| `--shots FILE.json --out DIR` | Offscreen stills instead of the timing: one PNG per shot of the file, and `DIR/<name>.json` beside it (below) |
| `--scene-cards --out DIR` | The eight scene cards of [the visual gate](../Docs/VISUAL_QUALITY_GATE.md) at the Ferry Building and The Embarcadero, 2560 x 1440 unless `--width`/`--height` are given (below) |
| `--clip FILE.json --out DIR` | Moving clips along camera paths: every frame drawn at 60 Hz of wall time, every `60 / fps`-th written as `DIR/<name>/NNNN.png` with `DIR/<name>.json`; each clip is `{"name", "seconds", "fps", "time_of_day", "fov", "keys": [{"t", "eye", "look_at"}]}` in game metres (`bench/clip.rs`) |
| `--shots-only a,b` | Only the shots or cards whose name contains `a` or `b` |
| `--settle-timeout S` | The most a shot waits for streaming to settle (600 s) |
| `--card8-seconds S`, `--card8-fps N`, `--card8-speed M` | Card 8's length (30 s), frames written per second (10) and speed (the player's run, 5.6 m/s) |

Neither needs `--bench`. Every world switch and kill switch applies, and
`--time-of-day` and `--weather` set the hour and weather of a shot that
does not give its own.

**The report's city and the budget's paths.** On a city other than the
default the bench prints `city: <id> (<name>)` as the first line of its
output and writes `"city": "<id>"` into `bench-<label>-<stamp>.json`. San
Francisco's output and report carry neither, as before: a report with no
`city` key is San Francisco's. The budget check enforces the standard
paths the city has: San Francisco's five (`street_walk`, `elevated_sweep`,
`authored_street`, `kit_street`, `sidewalk_walk`), and `street_walk` and
`elevated_sweep` on a city without named places, whose budget line and
`budget_check.enforced_on` then list those two alone.

**Paths of a city without named places.** Such a city runs seven paths
(the fixture city), and two more where it has a tracked walk route
(Sydney, nine), none placed in code (`bench.rs` `city_segments`,
`bench/city_paths.rs`):

| Path | What |
| --- | --- |
| `street_walk`, `elevated_sweep` | The two standard paths, at the city's spawn; the budget check enforces them |
| `night_street_walk` | `street_walk`'s cameras at 21 h under the clear preset |
| `extent_overview` | Above the middle of the extent the city file names (`meta.detailBBox`; the bounds of its vehicle ways where it names none), almost straight down, turning once, at the height that holds the extent's diagonal in the frame's height (about 9.9 km for Sydney's first window) |
| `shore_walk` | 160 m along the shoreline nearest the spawn, 6 m inland of it, read from the shore field, looking out over the water. Left out where no water data is loaded or the field has no shoreline; a path run says so in one line, once, after the line that names the city's own paths (a `--shots`, clip or pose-file run says neither) |
| `rain_street_walk`, `fog_elevated_sweep` | The rain and fog variants every city's standard paths get |
| `route_walk`, `night_route_walk` | `street_walk`'s walk (1.4 m/s, the view turning once) along the longest stretch of the city's tracked walk route whose waypoints claim a drawn footway (`native/shots/<city>-walk.json`, "Tracked walk routes" below; Sydney: 213 m of George Street's footway north of Essex Street), by day and at 21 h under the clear preset. The eye is 1.7 m over the drawn street surface under it, and over the last drawn height where the surface has a gap; with `--no-streets` it stands at the same places over the terrain. `route_walk` runs right after `street_walk` and `night_route_walk` right after `night_street_walk` (`bench.rs` `route_place`): a run draws its captured frames one path after another and the exposure and the light probe carry over, so each path the city already had still follows a path of the look it followed before. With two more paths in the run the fog path's captures still move: its fog drifts with the run's clock. A city with no tracked route (the fixture) has neither path and says nothing; one whose route claims no footway says so in one line |

All but the two standard paths are measured and reported, not enforced by `--check-budget`
(`--check-max` reports every path). `--help` still lists San Francisco's
path names under `--segments`; `--segments` with a name the city does not
have is an error that lists the names it has.

**Shots.** The file is a JSON array; each shot has a `name` (letters,
digits, `-`, `_`, `.`; it names the files) and one pose:

```json
[
  { "name": "transamerica_oblique",
    "geo": { "lat": 37.7952, "lon": -122.4028, "alt": 110, "range": 800, "heading": 30, "tilt": 75, "fov": 35 },
    "time_of_day": 13, "weather": "clear" },
  { "name": "embarcadero", "eye": [2830.9, 4.5, -2366.9], "yaw": 314, "pitch": -2, "fov": 52 },
  { "name": "salesforce", "eye": [2830.9, 4.5, -2366.9], "look_at": [2475.1, 160.0, -1627.9] }
]
```

- `geo` is the look-at pose of the common web-globe URL convention:
  (`lat`, `lon`, `alt`) is the target, `alt` in metres above mean sea level;
  the camera stands `range` metres from it; `heading` is the compass bearing
  the camera faces (0 north, 90 east); `tilt` is the angle from straight down
  (0 looks straight down, 90 at the horizon); `fov` is the vertical field of
  view in degrees. The camera is `target - range * forward` on the WGS84
  ellipsoid, `forward = (sin tilt sin heading, sin tilt cos heading, -cos tilt)`
  (east, north, up). The same keys at the top level of a shot are read as a
  `geo` pose too.
- `eye` with `yaw` and `pitch` (degrees; yaw 0 looks north, -z, and 90 east,
  +x; pitch up positive), or `eye` with `look_at`, are game metres (x east,
  y up, z south).
- Optional: `fov` (degrees, default 52, the game camera's), `far` (metres;
  default `--far` if given, else 20000 m so a view across the city is not
  cut short), `time_of_day`, `weather` (`clear`, `overcast`, `fog`,
  `drizzle`, `rain`, `storm`), `what`, `photo`, `subject` (below), `person`
  (`{"feet": [x, y, z], "heading": degrees}`: the player's body standing
  there, the simulated people beside it hidden; `eo-landmarks`'
  `access_shots` example writes one such shot per landmark deck), and keys
  starting with `_` (comments).
- `photo` renders the shot through photo mode's pipeline: `focal_mm` (35 mm
  equivalent; it sets the field of view), `f_number` (none: everything
  sharp), `focus` (metres, `"look_at"` or `"subject"`), `grade` (`neutral`,
  `warm-film`, `cool`, `monochrome`), `strength` (0 to 2 of the grade),
  `filter` (monochrome's contrast filter: `none`, `yellow`, `deep-yellow`,
  the default, `orange`, `red`, `green`), `fade`, `ev`, `vignette` and
  `grain` (0 to 1), `letterbox` (an aspect), `frame_offset` (-1 to 1: the
  letterbox opening from the top to the bottom), `roll` (degrees), `blades`
  (0: a circle, else 3 to 16; default 9), `rounded` (default true), `cat_eye`
  (default true) and `peaking`. `subject` stands the player's
  body in the shot: `at` [x, z] game metres on the drawn street, `facing`
  (compass degrees; default toward the camera), `model` (an index into the
  people models), `walking`. With `--no-photo-mode` a shot keeps the lens's
  field of view and the subject and nothing else of photo mode.
  Any other key is an error.

Latitude, longitude and height go to game coordinates through
`eo_data::geo`: the city's projection (`sf-city.json` `meta`: centre and
metres per degree) times the ground-plan scale (below), and the height as
height above the surveyed ground kept over the drawn ground (the elevation
grid is NAVD88; mean sea level is game y -0.55; the drawn ground lifts
heights above mean sea level by the height scale, and buildings and
landmarks stand on it at their real size). On another city the projection
is that city's extract (`<id>-city.json`) and the datum is the one its
elevation header names (`verticalDatum`, `mslAboveDatumM`: AHD and 0 for
Sydney); the manifest's `frame.projection` and `frame.vertical` sentences
are written from the loaded city, and San Francisco's read as they always
did. Both the target and the camera
are converted and the game camera looks at the target, so the bearing is
kept and the tilt and distance change with the plan scale; the manifest
records both.

Before each PNG is written the hour and weather are set with the cloud and
water clocks held still, the traffic is rebuilt round the shot from the
simulation's seeded warm-up and stepped 2 s, streaming settles for that view
(the upload queue empty and every tile, model, far cell and prop the view
wants resident, up to `--settle-timeout`), and the temporal resolve is drawn
to convergence under the still camera (two frames one jitter cycle apart
under 0.5 RMS in 8-bit levels, or a difference that has stopped changing
over three comparisons: what is left changes every frame, such as the post
pass's display dither; 48 to 320 frames). `DIR/<name>.json` records
the input, the resolved eye and orientation in game coordinates (and the
eye's latitude, longitude and height), the commit the binary was built from
and the checkout's state, the full command line, the size, the hour, the
weather, every switch, the traffic, how the settle and the convergence went,
and notes (an eye inside a building or under the ground, a view against a
wall, a settle that timed out).

**Scene cards.** `--scene-cards` takes the gate's eight cards at the Ferry
Building / Embarcadero corridor, each placed from the data (the street
plan's runs and junctions by name, the shore field, the Ferry Building's
anchor): 1 Market Street's footway at noon; 2 the painted junction on The
Embarcadero where Market Street meets it, across the crosswalk; 3 California
Street among the towers at 18.5 h; 4 the Embarcadero promenade over the bay;
5 The Embarcadero by the Ferry Building in drizzle at 16 h; 6 card 1's
street at 21 h; 7 a third-person character standing, walking toward and
stopped at The Embarcadero's kerb (7a, 7b, 7c) with the on-foot camera rig;
8 the promenade south-east of the Ferry Building at the player's run,
rendered every frame at 60 Hz of wall time with streaming and traffic
running, written as `DIR/card8-traversal/0000.png`, ... and placed so a
128 m tile boundary is crossed halfway (the frames that cross it are in
`card8-traversal.json`). Each card's manifest is the shots manifest plus
the card's number, category and place, and `honoured: false` with the
reason when the run cannot give what the card needs (no people without the
optional people assets, so no pedestrians and no character; no traffic with
`--no-agents`).

```sh
EO_NATIVE_CACHE=... ./target/release/eo-app --shots views.json --out shots-out --width 1600 --height 900 --time-of-day 13 --weather clear
EO_NATIVE_CACHE=... ./target/release/eo-app --scene-cards --out cards-out
./target/release/eo-app --city sydney --shots shots/sydney.json --out bench-out/sydney-shots
```

**Tracked shot lists.** `native/shots/` holds the shot files that are
tracked, one per city that has one. Every pose in them is a `geo` pose
(latitude, longitude, metres above mean sea level), so a list still stands
where it stood after the city's extent or projection centre changes.
[`shots/sydney.json`](shots/sydney.json) is Sydney's, twenty views of
the first window: the whole window from above; the spawn at eye level at
noon, at 21 h and in rain; Sydney Cove from the air and from the quay;
Dawes Point from the air and at eye level (the harbour crossing, where no
bridge is built yet); Hyde Park; each of the four edges of the window
from inside, looking out across it; and seven at eye level along the
tracked walk route, looking the way it is walked (the drawn stretch south
of Martin Place, Martin Place, Hunter Street, the stretch between Bond
Street and Bridge Street, the drawn footway toward Alfred Street by day
and at 21 h, and the route's north end toward the quay). The walk views'
cameras stand 1.7 m over the surface the build with streets has there, so
with `--no-streets` the same cameras stand 0.5 to 1.4 m higher over the
terrain on the drawn stretches. An eye-level pose's `alt` was set from
the surveyed ground the manifest reports under the camera, so it moves with
a rebuilt elevation grid: read `geo.camera.surveyed_ground_msl_m` in the
manifest again after one. The test
`the_tracked_sydney_shot_list_parses_and_stands_inside_sydneys_grid`
(eo-app) holds the file to the parser, every target and camera to the
grid and every walk view's camera to the tracked walk route.
[`shots/sydney-landmarks.json`](shots/sydney-landmarks.json) is a second
Sydney list, fourteen views (names 21 to 34) of where the harbour bridge,
the Opera House, the viaducts over Circular Quay and the quay edge stand
or will stand: the quay promenade looking north by day and at 21 h,
Circular Quay West toward Bennelong Point and toward the pylons, the
Opera House forecourt, Mrs Macquaries Road, Milsons Point looking back
along the bridge, a pose over the Bradfield Highway's line above the
water, George Street under the Cahill Expressway link, Alfred Street by
day and at 21 h, 3 m over the harbour north-east of Bennelong Point, and
Sydney Cove from the north-east. It is a list of its own so that
`sydney.json` keeps its twenty poses. The pose over the Bradfield Highway
has a placeholder altitude (the terrain at the way's two ends,
interpolated): nothing is there yet and the camera hangs over open water;
it is re-seated once when a deck exists. The test
`the_tracked_sydney_landmark_list_parses_and_looks_at_its_anchors` (eo-app)
holds the file to the parser, every target and camera to the grid, every
camera to the extent and to the outside of every building outline, and
each pose to its anchors (the two pylon outlines, the Opera House record,
the station record, the Cahill link, the Bradfield Highway: within half
the field of view and 2,500 m, computed from the tracked city file).
`./target/release/eo-app --city sydney --shots shots/sydney-landmarks.json
--out bench-out/sydney-landmark-shots` takes them. San Francisco
has no tracked list. The shots are a record of what
the build draws, taken the same way each time; they are not a statement
about how it looks ([the visual gate](../Docs/VISUAL_QUALITY_GATE.md)
decides that, and its verdict is REJECT).

**Tracked walk routes.** `native/shots/<city>-walk.json` is a city's
tracked walk route, for a city that has one: one named street of the city
file chained end to end through a box, with a waypoint at every vertex
(`eo_player::walk_route`). [`shots/sydney-walk.json`](shots/sydney-walk.json)
is Sydney's: George Street through the walk corridor of
`scripts/world-data/cities/sydney.json`, south to north, 12 legs and 57
waypoints over 909 m. San Francisco and the fixture city have none, and
everything that walks keeps the route found from the data.

```sh
EO_CITY=sydney cargo run --release -p eo-player --example walk_route -- --street "George Street" --heading 0            # print the route
EO_PEDESTRIAN_STREETS=1 EO_CITY=sydney cargo run --release -p eo-player --example walk_route -- --street "George Street" --heading 0 --write    # and write the tracked file and its NOTICE
cargo test --release -p eo-player --test sydney_first_walk -- --nocapture                                                # hold both to that output, and walk the route
python3 -I scripts/verify/verify-city-data.py --city sydney                                                              # from the repository's root: the NOTICE's digests
```

The file is written by the second command and never by hand:
`the_tracked_route_is_what_its_generator_writes` generates it again from
the tracked city file and the contract's plan and compares the bytes. It
is written with pedestrian streets on (`EO_PEDESTRIAN_STREETS=1`), the
state its NOTICE records ("Plan state"), and the test generates it in that
state; in the default state it also holds the route the off plan gives to
the same bytes (Sydney's George Street route is the same 57 waypoints in
both states: none of its pedestrian legs has a width tag). A waypoint on a
drawn pedestrian street claims `pedestrian-street` (its centreline point,
on the paved strip). It
is a built file derived from OpenStreetMap, so the same command writes a
NOTICE beside it
([`shots/sydney-walk.NOTICE.txt`](shots/sydney-walk.NOTICE.txt)): the
extract the city file was built from (source, licence, attribution and
digest, read from the city file's `meta.sources`), the digest of each
tracked input (the city file, the contract, the street options, the city's
definition under `scripts/world-data/cities/`) and the route's own. The
test regenerates the NOTICE and compares it, and holds its digests to the
ones the Python builders wrote into the NOTICE files of the city file and
the contract; `verify-city-data.py` checks it as it checks the NOTICE files
of the data folder, and fails when a tracked route has none. eo-player has
no hashing dependency, so `eo-player/src/sha256.rs` is SHA-256 written
from the standard and held to the standard's examples. A rebuilt contract
changes the NOTICE (its digest is in it) even where the route's bytes
stay the same: run the second command again. The
chain is the street's at-grade records of a vehicle class or the class
`pedestrian`, each cut to its vertices inside the box, joined at the
vertices they share; where two records share none the shortest straight
line between them is a leg of its own, a **connector**, which is inferred
and not surveyed. Each leg names its OpenStreetMap way and says whether
the contract draws it. A waypoint says what it claims and carries the
centreline point it was placed from:

| Claim | Where the waypoint is | How far it may lie from its line |
| --- | --- | --- |
| `footway` | The middle of the footway the plan has beside the vertex (the plan entry's half width, the options' kerb top, half the rest of the footway); the footway further to the right of the heading where the entry has two | The middle of that footway from the way's plan centreline (Sydney: 4.96 m at most) |
| `carriageway` | The vertex, on a drawn way with no footway there (Sydney: none) | The file's rounding, a centimetre |
| `undrawn-centreline` | The vertex, of a way the contract does not draw | The same |
| `connector` | An end of a connector | The same |

Nothing is snapped to a surface: `every_waypoint_lies_where_it_claims`
measures each waypoint's distance from the line it claims and asserts it
against the column above.

`eo_player::walk_route::SurfaceKinds` says what a body stands on at a
step, from the street world's own surface query (`paved_layer_at`,
`paved_at`): `footway` (a sidewalk, kerb top or kerb ramp), `verge`,
`pedestrian_street_surface` (the paving of a street of the class
`pedestrian`, which is laid as a carriageway and is counted apart from a
footway; no city draws one, so the count is 0),
`vehicle_carriageway_in_crossing` (inside a junction of the plan: within
the longest trim of its legs plus its crossing band of the junction's
point), `vehicle_carriageway_outside_crossing`, each counted when the feet
are within 0.03 m of the drawn surface; `drawn_surface_not_stood_on` when
a drawn surface is under the feet and they are not on it; `terrain` when
no drawn street is under them. `--bench --play` on a city with a tracked
route walks it (`walk_player`, 10,800 frames at most) and writes these
counts by frame under `route` in `play.json`, with the largest change of
the feet's height between two grounded frames and every place where the
walker did not move a metre in 5 s and was carried to its next waypoint.
San Francisco's `play.json` has no `route` key.

### Kill switches

Every visual feature can be turned off from the command line, so a change
can be compared with and without it (A/B) and a fault can be isolated. A
selection:

| Area | Switches |
| --- | --- |
| Content | `--no-models`, `--no-kit`, `--no-streets`, `--no-props`, `--no-agents`, `--no-landmarks`, `--no-water`, `--no-farshore`, `--no-sky` |
| Water optics | `--water-optics` enables the preview, `--no-water-optics` restores the original water shading |
| Underwater habitats | `--underwater-habitats` adds the Bay and Pacific beds. `--no-underwater-habitats` removes them |
| Aquatic Park Cove | `--cove-detail` enables the beach profile, cobbles, pier parapet, distant wooded slope, fair-weather clouds and cove optics. `--no-cove-detail` restores the previous scene. The Bay dive-site starts enable the preview. |
| Black Point canopy | `--cove-canopy` enables the cove preview and resolves bark, branches and leaf cover from eight views of each park tree species. `--no-cove-canopy` restores the previous distant crowns. |
| Submerged cove sediment | `--cove-sediment` enables the cove preview with rough submerged sand and silt. `--no-cove-sediment` restores the previous seabed material. |
| Municipal Pier pile contact | The cove preview fits each support to the drawn seabed. `--no-cove-pile-contact` restores the previous fixed pile ends, and `--cove-pile-contact` enables the preview. The park describes the pier’s [piled construction and protection against scour](https://www.nps.gov/safr/learn/historyculture/aquatic-park-pier.htm). |
| Black Point intertidal | `--dive-site black-point` starts beside barnacle-covered rock and small algae at the west end of Aquatic Park beach. `--black-point-intertidal` adds this habitat to the map. `--no-black-point-intertidal` hides its geometry. The location follows the [National Park Service account](https://www.nps.gov/safr/blogs/a-hidden-community-in-aquatic-park-cove.htm). Individual rocks and organisms are modeled. |
| Black Point rockweed | `--black-point-rockweed` models forked blades with raised midribs and thickened tips on the rocky habitat. `--no-black-point-rockweed` uses the original ribbons. Blade margins transmit more backlight than the thicker rib. The geometry follows the form described by [Stanford’s Hopkins Marine Station](https://seanet.stanford.edu/brown) and the habitat reported by a [central Bay shoreline survey](https://escholarship.org/uc/item/8jt3v8mk). Individual plants are illustrative. |
| Cove daylight | `--cove-daylight` uses one depth-dependent bed-light model on both sides of the waterline. `--no-cove-daylight` restores the prior surface and underwater lighting. The regional reference is the median of 102 downwelling-light profiles at USGS station 20, about 2.9 km from Aquatic Park. The broadband coefficient is measured, while the RGB balance and caustics are modeled. [Measurements and attribution](../THIRD_PARTY_NOTICES.md#san-francisco-bay-underwater-daylight). |
| Dive exposure | `--dive-exposure` compensates for the loss of downwelling light at the eye. `--no-dive-exposure` restores the original exposure |
| Bridge detail | `--bridge-detail` enables the Golden Gate detail preview (a darker paint tone, ribbed tower legs, framed portal struts, full arch pylons, lamp standards), each part drawn only where the bridges' own passes (Bridges, below) leave it as exported; left out, the preview is off. `--no-bridge-detail` is not its off form: it is the bridges' own detail switch (Bridges), so with both the preview's legs and portal struts stand in for that pass |
| Landmark decks | `--no-landmark-access` (the decks, their lifts and the tower bands and tower tops they take over; the collision world without them; the rooms' camera meter and the player's deck occlusion, whose shader terms compile out, `SF_LANDMARK_ACCESS`) |
| People | `--no-rocketbox`, `--no-rocketbox-motions` (either one: no people) |
| Agents on the road ribbon | `--no-agent-ribbon` (a city without a street world: one with no contract, or Sydney under `--no-streets`: the simulated cars and the walkers crossing stand on the terrain under the plain road ribbon, as before, not on the ribbon. Nothing to switch on San Francisco, whose agents stand on its drawn streets, or on the terrain under `--no-streets`) |
| Demo player avatar | `--no-test-character` |
| Driver-door animation | `--no-car-door-animation` |
| Props | `--no-props2`, `--no-furniture`, `--no-eztree`, `--no-wires`, `--no-overhead`, `--no-lamp-sprites`, `--no-stand-ins`, `--no-surveyed-furniture`, `--no-tree-basins`, `--no-furniture-models` (a furniture kind whose GLB is not in the checkout draws as a 0.3 m box at its height, not its model drawn in code), `--no-street-props-v2` (the v1 street-prop files the JS lists, drawn as proxies or stand-ins where the checkout lacks them, as before the v2 models) |
| Bridges | `--no-bridges2` (all of these), `--no-bridge-scale`, `--no-bridge-paint`, `--no-bridge-detail`, `--no-bridge-wires`, `--no-bridge-night`; the second pass: `--no-bridges3` (all of its), `--no-bridge-air`, `--no-bridge-finish`, `--no-bridge-members`, `--no-bridge-floods`, `--no-bridge-curtain`; `--no-bridge-wire-sky` (the wire overlay reads its aerial perspective's sky colours per pixel, as before, instead of per vertex) |
| Harbours | `--no-floating-docks` (no floats along the harbours' pier lines, and so no berths or boats), `--no-boats` (the floats without the moored boats; `--no-props2` also leaves them out) |
| Buildings | `--no-facade-detail`, `--no-facade-age`, `--no-rooms`, `--no-room-frames`, `--no-room-dim`, `--no-room-lit-runs`, `--no-tower-night` (a far tower's lit floors as offices: ceiling glow and fixtures over the desks, tenants' own lamps, cleaners' floors, blinds), `--no-tower-crowns` (a tall tower's crown at night: a faint glow over its top storey and LED lines at the parapet), `--no-roof-colours`, `--no-roof-plant`, `--no-roof-parapet`, `--no-roof-patches`, `--no-roof-neutral`, `--no-wall-paint`, `--no-period-paint`, `--no-wall-chroma`, `--no-facade-typology`, `--no-room-blind-runs`, `--no-pane-transmittance`, `--no-far-facade`, `--no-far-roofs` |
| Landmarks | `--no-landmarks2`, `--no-towers2` (the five landmark buildings as the JS export's generators built them), `--no-skyline` (the named skyline towers back to the kit), `--no-towers3` (the landmark buildings' and skyline towers' third pass off: the lit band in place of the projector floodlights, the previous glazing, night windows and crown, base truss, Coit shaft, City Hall granite and Sutro lattice, and the groves), `--no-grove` (the tree canopy of Pioneer Park round Coit Tower and of Mount Sutro round Sutro Tower off), `--no-towers4` (the fourth pass off, the third's output: Salesforce's crown fins, sunshades and perforated panels with Day for Night's walkers, the facades' fin and reveal sun shadows, spandrel and pier finishes, 555 California's carnelian, the coated-aluminium spires and braces, City Hall's gold leaf and drum floods, and the groves' summit clearing, species forms, forest floor and Coit loop lamps) |
| A city's own landmark set (Sydney; behind the opt-in `--city-landmarks`, off by default) | `--no-harbour-bridge`: no bridge is drawn and no pylon is in the collision world (its deck and arch are held by the landmarks file with the switch off too, and its carried carriageways are not among the structures either way). `--no-viaducts`: none of the structures file's other roads is built, drawn, collided or levelled for traffic. Both together give the previous output (the report's `loaded` block, the kit and far-level keys, `structures.built: false` and the cache are those of a run without the opt-in; "The road decks" under "The city" has the matched runs). `--no-opera-house`: the Opera House's record keeps its kit block and far box and no podium or shell is drawn; with the bridge and the viaducts on it gives exactly their output (the report's `loaded` block and the far-level key of a run of stage 6's road decks; "The Opera House" under "The city" has the matched runs). `--no-quay-edge`: no wharf deck is drawn and none is in the collision world (the quay wall is held out with it on as well); with the other three parts on it gives exactly their output (the report's `loaded` block and the far-level key of a run of stage 6's Opera House; "The quay edge" under "The city" has the matched runs). Each of the four is read, named on the opt-in's start line and, for the first, second and fourth, clears its bit of the handshake's structures byte. `--no-landmarks` and `--no-landmarks2` turn the whole set off (and the opt-in's claim of the Opera House's record with it), also when the opt-in came from `EO_CITY_LANDMARKS=1`. Without `--city-landmarks` (or that variable) none of them does anything. Everything on: `eo-app --city sydney --city-landmarks` (the matched runs of the whole stage are under "Landmarks and structures: the stage as a whole") |
| Pedestrian streets (behind the opt-in `--pedestrian-streets` or `EO_PEDESTRIAN_STREETS=1`; off by default, pending the visual gate: AGENTS.md lets a feature that changes the look become the default only after a review under the gate, whose verdict is REJECT, so making it the default is the owner's decision) | `--no-pedestrian-streets` (or `EO_NO_PEDESTRIAN_STREETS=1`) wins over the opt-in: `eo_structures::contract::load_file` leaves every segment of the contract's flush classes out before it returns, so the street plan, the props, the joins, the agents and the player's ground see the segment list of the build before the switch existed. Sydney's contract declares `pedestrian` flush, and the strip removes its 127 segments; San Francisco's declares none and the strip removes nothing. In both cities the street, props and agents digests (`eo-structures --example street_digest`, `eo-render --example props_digest`, `eo-agents --example agents_digest`, built together by the one pinned command `cargo build --release -p eo-app -p eo-structures -p eo-agents -p eo-render --examples` so they parse the contract as the game does; each prints its `contract float parse` line) prove what the switch keeps. For San Francisco the three digests are the same in every state. For Sydney they are the same in the default-off state and in every killed state (with or without the opt-in), and equal there to the build before the switch existed. With `--pedestrian-streets` on, Sydney's street, props and agents digests all change (the plan, every mesh level, the props placement, overhead and kerb rules, and the agents lane and walker points), since the 127 flush segments are drawn and fed |
| Ground | `--no-ground-hills`, `--no-ground-green`, `--no-ground-contact`, `--no-ground-beach-fit` (the sand round a mapped beach spreads as the JS rule does: over lawns and paving mapped beside it and along a seawall's quay), `--no-terrain-lod` |
| Water | `--no-water` (the flat sea plane), `--no-water-instanced` (the pass needs multi-draw-indirect-count, as before; without it the flat sea plane), `--no-water-brdf` (the earlier Fresnel, roughness, sun lobe and reflection march), `--no-water-body` (the earlier body colour), `--no-water-foam-cover` (the earlier whitecap cover and foam sampling), `--no-water-glint` (the earlier hashed sparkle), `--no-water-turbid` (the earlier three-wavelength body), `--no-water-shore` (the earlier waterline, wall collar and the lift under piers), `--no-water-foam-lit` (the earlier whitecap shapes and foam light), `--no-water-ppr` (the reflection march alone), `--no-water-wind-texture` (no gust patches, tidal current or rotated chop; drawn from the `high` tier up, `--water-wind-texture` below it), `--no-water-grazing` (one mean Fresnel times the sky in one direction) |
| Waterfront corridor | `--no-ferry-building` (its record's plain box instead), `--no-tram-tracks` (no streetcar rails), `--no-quay-railing` (no guard on the Embarcadero quay wall), `--no-ferry-building-detail` (the Ferry Building's first pass: no ashlar course scale, rustication, deep reveals, modillions, granite plinth, weathering or tower balustrades), `--no-rail-finish` (one bare-steel rail head and a black groove), `--no-corridor-palms` (no Embarcadero palms), `--no-guard-detail` (the quay guard's first pass, on the JS crest: no kick plate, solid pickets), `--no-pier-sheds` (the Ferry Plaza's JS shed boxes), `--no-rail-polish` (the rails' worn band whole at roughness 0.4, no burnished strip or sealant joints), `--no-facade-relief` (the Ferry Building's second pass: one glazing pane an opening, the second pass's reveal tone and dirt under the cornices, no fanlight frames or voussoir tones), `--no-palm-detail` (the corridor palms' first pass: no tree well, root initials, scar lattice, senescent leaves or spear, and unsurveyed palms at the median size) |
| Scanned surfaces | `--no-cc0` (all), `--no-area-paint` (a lane-wide marking worn as coloured pavement, not as a line), `--no-cc0-street`, `--no-cc0-walls`, `--no-cc0-ground`, `--no-cc0-decals`, `--no-cc0-grime`, `--no-cc0-stains`, `--no-cc0-pom`, `--no-cc0-tiling` |
| Lighting and sky | `--no-shadows`, `--no-ao`, `--no-lamp-spread`, `--no-far-street-light` (past ~300 m the streets lit from a map of every lamp's pool), `--no-sky-vis`, `--no-contact-shadows`, `--no-atmosphere`, `--no-phys-sky`, `--no-ap-lut`, `--no-night-shaping`, `--no-fog`, `--no-clouds`, `--no-cloud-shadows`, `--no-cloud-depth-haze`, `--no-shafts`, `--no-moon-stars`, `--no-lights` |
| Lighting additions (opt-in) | `--no-cascade-blend`, `--no-far-shadows`, `--no-ambient-volume`, `--no-probe-grid`, `--no-light-shadows`, `--no-light-shadow-moving`, `--no-headlight-shadows`, `--no-lit-fog`, `--no-smooth-time`, `--no-ground-bounce`, `--no-shadow-slope-bias`, `--no-grime`, `--no-street-life`, `--no-photo-finish`, `--no-facade-clutter`, `--no-shop-light`, `--no-car-detail`, `--no-look` (each wins over `--quality`), `--no-rt-gi`, `--no-rt-reflect` (no tier turns `--rt-gi` or `--rt-reflect` on) |
| World additions (opt-in) | `--no-structures`, `--no-tunnels` (the last of a switch and its `--no-` form wins; `eo-server` takes them too) |
| Weather | `--no-rain`, `--no-wet`, `--no-wind` |
| Camera finish | `--no-taa`, `--no-bloom`, `--no-adaptation`, `--no-ev100`, `--no-filmic`, `--no-ssr` |
| Camera look and exposure | `--no-gg2-camera` (all three below), `--no-camera-look`, `--no-scene-meter`, `--no-lamp-photocell`, `--no-night-lift` (the darker night of 2026-11-17: unlit ground at 8/255, not 14) |
| Daylight and sky | `--no-gg2-daylight` (all of these), `--no-ground-albedo`, `--no-photo-date`, `--no-clear-sky-state`, `--no-cirrus`; reserved, nothing reads them yet: `--no-terminator-bias`, `--no-spectral-sky` |
| Golden Gate, fourth pass | `--no-bridges4` (all of these), `--no-bridge-shade2`, `--no-bridge-dielectric`, `--no-bridge-haunch`, `--no-bridge-bracing`, `--no-bridge-pylons`, `--no-bridge-arch2`, `--no-bridge-fender2`, `--no-bridge-crest`, `--no-bridge-collar` |
| Strait water | `--no-gg2-water` (all of these), `--no-water-exposure`, `--no-water-current`, `--no-water-lean` (drawn from the `high` tier up, `--water-lean` below it), `--no-water-ppr-blur`, `--no-beach-profiles`, `--no-water-streak-caps`, `--no-water-far-calm`, `--no-baker-surf`; reserved: `--no-swash-line` |
| Shore ground | `--no-gg2-ground` (all of these), `--no-beach-sand-limit`, `--no-sand-albedo`, `--no-rocks`, `--no-riprap`, `--no-pier-lines`, `--no-season-seam`; reserved: `--no-ground-steps` |
| Far layer | `--no-gg2-far` (all of these), `--no-far-fallback`, `--no-landmark-far-models`, `--no-far-tree-density`, `--no-presidio-rule`; reserved: `--no-far-paint` |
| Corridor traffic | `--no-corridor-traffic` (the whole layer), `--no-deck-walkers` |
| Coastal vegetation | `--no-gg2-vegetation` (all of these), `--no-coastal-trees`, `--no-ground-cover`, `--no-hill-rock` |
| Round 3, all tracks | `--no-gg3` turns every round-3 track's roll-up on (restores round 2's output) |
| Frame budget | `--no-gg3-perf` (all of these), `--no-draw-ranges` |
| Photo dates and sky | `--no-gg3-sky` (all of these), `--no-photo-season`, `--no-cirrus2`, `--no-sky-day-fade`, `--no-live-calendar` |
| Colour and camera | `--no-gg3-colour` (all of these), `--no-sun-spectrum2`, `--no-meter-highlights`; reserved: `--no-sky-calibration`, `--no-camera-style`, `--no-haze-visibility` |
| Terrain surface | `--no-gg3-ground` (all of these), `--no-facet-normal-fix`, `--no-terrain-detail`, `--no-terrain-materials`, `--no-sand-detail2`; reserved: `--no-bluff-soil`, `--no-bank-grade` |
| Scanned rock | `--no-gg3-rock` (all of these), `--no-scan-rocks`, `--no-cliff-dressing`, `--no-surf-rocks`, `--no-scan-riprap`, `--no-rock-geology` |
| Coastal vegetation, round 3 | `--no-gg3-vegetation` (all of these), `--no-naip-planting`, `--no-cliff-rock-cover`, `--no-far-species`, `--no-far-tree-light`, `--no-bloom-date`, `--no-grass-color-variety`; reserved: `--no-veg-scans` |
| Grass, second pass | `--no-grass2` (all of these: run 1's meadow), `--no-meadow-cover`, `--no-meadow-types`, `--no-blade-shading` |
| Grass, third pass | `--no-grass3` (all of these: run 2's meadow), `--no-scrub-mounds`, `--no-scrub-bloom`, `--no-bare-ground`, `--no-meadow-breakup` |
| Flora (scrub species, grassland season, chert, serpentinite, flowers) | `--no-flora` (all of these: the third grass pass's output), `--no-scrub-species`, `--no-grass-ramp`, `--no-bluff-scrub`, `--no-chert-ground`, `--no-serpentinite`, `--no-flora-flowers` |
| Flora 2 (Battery Spencer knoll, Baker bluff rock and boulders) | `--no-flora2` (all of these: the flora pass's output), `--no-knoll-ground`, `--no-knoll-relief`, `--no-bluff-rock`, `--no-boulder-surf` |
| Surf and bathymetry | `--no-gg3-water` (all of these), `--no-bathymetry`, `--no-surf-break`, `--no-swash-foam`, `--no-obstacle-foam`, `--no-water-body2`; reserved: `--no-ppr-dash` |
| Golden Gate, fifth pass | `--no-gg3-bridge` or `--no-bridges5` (all of these), `--no-paint-brdf2`, `--no-paint-weathering`, `--no-concrete2`, `--no-leg-cells`, `--no-cable-detail` |
| Visibility and streaming | `--no-occlusion`, `--no-view-detail`, `--no-upload-ring`, `--no-submit-pacing`, `--no-indirect-count`, `--no-count-emulation`, `--no-bounded-draws` (wins over the opt-in `--bounded-draws`; see [What is drawn](#what-is-drawn)), `--no-city-classes` (the city's opaque pass as one pipeline and one list pair, as before the split), `--no-motion-bounds` (the count emulation's late opaque lists always floored by their early lists' bounds and the early lists at their reserve, as before the motion-aware bounds) |
| Interface and sound | `--no-hud`, `--no-audio`, `--audio-null` (mix to a null output), `--no-settings-apply` (`--ui`: the settings file does not reach the renderer or the world) |
| Optional assets | `--no-external` (read each set only from the folder its variable names, not from `external/`: the output before that folder was read) |
| Online (`--connect`) | `--no-remote-bodies` (other players drawn as before: first walk style and idle, linear path, no emotes or phone, street people may wear a player's body), `--no-name-tags` (no tags, no tag depth probe), `--no-player-contact` (no ground contact under their bodies, and its shading compiled out of the agents' shaders: `SF_PLAYER_CONTACT`), `--no-shared-sky` (the client's own hour and weather) |
| Photo mode | `--no-photo-mode` (none of it: P does nothing, shots draw no depth of field or finish), `--no-dof` (photo mode without its depth of field) |

A new visual feature should come with its own switch, defaulting to on only
once it has been reviewed.

The lighting switches: `--no-phys-sky` keeps the browser game's light rig,
aerosol and dome anchor in place of the physical daylight (the sun, the sky
and the ground's light from the clear coastal atmosphere in `eo-look`
`atmosphere` and `phys`, the sky drawn at the sun's own scale, the city's
reflections read from the sky tables); `--no-ap-lut` keeps the haze toward
the horizon's colour in place of the aerial-perspective volume; `--no-filmic`
keeps the ACES fit with the post chain's shoulder, grade and finish in place
of the filmic curve, the daylight white balance and the chroma gain;
`--no-ev100` keeps the JS exposure curve in place of the incident meter's
EV100; `--no-sky-vis` keeps the occlusion pass's 4 m contact term in place of
the canyon-scale sky visibility and wall bounce; `--no-night-shaping` keeps
the rig's rim light on at night (without it an unlit wall at night is lit by
the night sky's fill and the practicals alone). All six together give the
previous output.

The camera switches. `--no-camera-look` keeps the filmic curve, its chroma
gain and the incident meter's +0.85 EV offset in place of the camera look.
The camera look is the daylight white balance, the ISO 12232 SOS placement
(the meter's grey at scene 0.18, sRGB 118 at 0.2215) and the ACES 2.0 output
transform for a 100-nit sRGB display, baked into a 65^3 table (eo-look
`tone::camera`); the submerged camera (`--water-optics`) finishes through
the same table. `--no-filmic` still keeps the older ACES-fit chain and turns
the camera look off with it. `--no-scene-meter` keeps the dome-estimate meter
in place of the reflected-light meter on the drawn frame: a
quarter-resolution, centre-weighted luminance histogram, K = 12.5, within 2
stops of the incident reading, holding the top 2 % under the shoulder.
`--no-lamp-photocell` keeps the sun-altitude lamp ramp in place of
street-lamp photocells (ANSI C136.10 levels, 1.5 +- 0.5 fc on, at most 1.5x
off) on the twilight illuminance. `--no-gg2-camera` turns all three off and
gives the previous output.

The daylight switches. A clear day's sky is cloudless, cirrus-only or fair
cumulus, drawn per game day of the world clock from San Francisco airport's
2014-2023 METAR shares for the month of the sun's date (the table is
`eo-look/data/ksfo-clear-day-sky.csv`, generated by `ksfo-clear-day-sky.py`
from the query it records; input through `EO_KSFO_METAR_CSV`,
digest-checked). The state fades with the weather's clear weight
(1 - smoothstep(0.1, 0.3, overcast)), with no jump. `--no-clear-sky-state`
keeps the fair-weather sky on every clear day; `--no-cirrus` keeps the 5.2 km
sheet in place of fibrous ice cloud at 9.5 km; `--no-ground-albedo` keeps the
city's ground albedo under the sky light everywhere in place of the land
cover's round the eye; `--no-photo-date` makes a shot ignore its
`day_of_year`. Shots can hold the sky (`sky`), the date (`day_of_year`) and
the game day (`game_day`). `--no-gg2-daylight` turns them all off.

The Golden Gate's fourth pass (`--no-bridges4`, read by eo-landmarks
`suspension`): `--no-bridge-shade2` keeps the JS's dark bake on the struts,
fins, bracing and floor beams and the baked occlusion in place of one paint
and the sky the deck and the opposite leg hide; `--no-bridge-dielectric`
adds the sea's light on top of the environment's ground share instead of
replacing it; `--no-bridge-haunch`, `--no-bridge-bracing`,
`--no-bridge-pylons`, `--no-bridge-arch2`, `--no-bridge-fender2` and
`--no-bridge-collar` leave out the portal struts' casings and haunches, the
bracing under the roadway, the pylons S1, S2, N1 and N2 with the tie-downs
and anchorage housings, the Fort Point arch's laced ribs, the south fender
at its published size, and the truss closed at the tower legs;
`--no-bridge-crest` keeps the roadway's sag in place of its surveyed crest at
midspan (the corridor traffic follows the deck either way).

The water switches (`--no-gg2-water`, read by eo-water `switches`):
`--no-water-exposure` leaves out the exposure field and the strait's
measured wind floor; `--no-water-current` the tidal current on the game's
clock; `--no-water-lean` the anisotropic cascade fade and sub-pixel slope
variance (left out below the `high` tier unless `--water-lean`: Quality
tiers); `--no-water-ppr-blur` the slope-blurred projected reflection;
`--no-beach-profiles` each beach's own foreshore slope and turbid bottom;
`--no-water-streak-caps` the measured afternoon wind and streaked
whitecaps; `--no-water-far-calm` the far calm and current lines;
`--no-baker-surf` the open coast's surf.

The shore-ground switches (`--no-gg2-ground`, read by eo-landmarks
`features::shore_ground`): `--no-beach-sand-limit` lets the beach sand run
past the berm and the cliff toe; `--no-sand-albedo` keeps the earlier sand
tone in place of measured dry and wet sand, the tide-keyed damp band, wrack
and footprints; `--no-rocks` leaves out the boulders; `--no-riprap` the
quarried-block revetment and the Fort Point seawall's coursed granite;
`--no-pier-lines` the decks built from the citywide map's pier lines
(Torpedo Wharf, the Coast Guard walkway); `--no-season-seam` keeps the city
terrain and the far layer on their own dryness curves.

The far-layer switches (`--no-gg2-far`, eo-render `far_city`):
`--no-far-fallback` keeps the far layer off where the adapter lacks
multi-draw-indirect-count; `--no-landmark-far-models` lets Fort Point's
authored model leave residency at its old range; `--no-far-tree-density`
keeps the old far park tree sampling; `--no-presidio-rule` keeps the
Presidio's buildings in the generic palette instead of off-white walls and
red tile roofs.

The corridor traffic (eo-app `agents::corridor`): through traffic on US-101,
CA-1 and Marina Boulevard and walkers on the bridge's east walk, from a flow
layer on the world clock (eo-sim `corridor`) at the published counts, with
the driver handbook's three-second gap. `--no-corridor-traffic` leaves the
whole layer out; `--no-deck-walkers` the walkers alone.

The coastal vegetation (eo-landmarks `vegetation`): coastal tree stands,
ground cover and hill rock on the props tiles. `--no-coastal-trees` keeps the
park species in the mapped woods; `--no-ground-cover` leaves out the grass,
tufts, flowers and scrub; `--no-hill-rock` the rock outcrops.
`--no-gg2-vegetation` turns all three off.

The round-3 switches. `--no-gg3` turns every round-3 track off at once and
gives round 2's output; each track also has its own roll-up.

The frame budget (`--no-gg3-perf`, eo-render `pace`): `--no-draw-ranges`. On
an adapter without multi-draw-indirect-count, the camera's opaque and glass
lists and each refreshed shadow cascade keep one slot per object, and the
cull pass writes instance count 0 or 1 into each slot. By default only the
blocks of 64 slots that this frame's cull can fill are issued, in slot
order. The renderer keeps a CPU copy of the object table and the far layer's
residency to decide this; a block written in the last 8 frames is issued
whole. The frame is the same either way. With `--no-draw-ranges` every slot
is issued as before: about 640 k Metal draws a frame and 26 ms of
render-thread time on golden_gate, plus wgpu's indirect-validation pass
before the water pass. The bench also reports `fixed_slot_lists` (slots
issued per frame), `gpu_serial_ms` (each pass's end minus the previous
pass's end, which adds up to the frame; begin-to-end pass windows overlap
on Apple GPUs), the PPR and scene-meter passes, the bridges' wire overlay
(`wire_overlay`, drawn after the bloom; untimed, its time was counted in
the scene meter's share), and a budget verdict of "not run" when no
standard path ran.

The photo-date sky (`--no-gg3-sky`, eo-look `season`): `--no-photo-season`
keeps round 2's season curve, read once at load, instead of the cited
grassland phenology the far layer reads every frame; `--no-cirrus2` keeps
round 2's one high deck and its streaks instead of the second cirrus deck,
which takes its METAR amount (FEW/SCT/BKN from KSFO, or a shot's
`sky_oktas`) and covers that share of the plane at every mip;
`--no-sky-day-fade` lets a clear day's sky flip at the game day boundary
instead of giving way to the next day's over the world clock's 21-24 h;
`--no-live-calendar` keeps the date on 22 September instead of advancing one
day each game day (the renderer's sky tells the calendar the world clock).

The colour and camera (`--no-gg3-colour`, eo-look `features`):
`--no-sun-spectrum2` draws the direct sun's colour from the atmosphere's
three channels instead of its spectrum; `--no-meter-highlights` restores the
scene meter's 2 % highlight hold and its centre weighting (by default the
meter averages the whole frame, ISO 2720's K = 12.5). `--no-sky-calibration`,
`--no-camera-style` and `--no-haze-visibility` are reserved and change
nothing. `EO_LOOK_DEBUG=10..17` (also read as `EO_AO_DEBUG`) draws one term
of a surface's scene radiance, log2-encoded over 2^-14..2^4: 10 all, 11 sun
diffuse, 12 sun specular, 13 sky diffuse, 14 sky specular, 15 bounce, 16
none (aerial in-scatter only), 17 unit white; decode with eo-look
`probe::decode_level`. (The colour track's ACES 1.3 option is not in this
build until its licence text is approved.)

The terrain surface (`--no-gg3-ground`, eo-landmarks `features::gg3_ground`;
the survey readers need `EO_SURVEY_ROOT`, and without it the ground draws as
round 2): `--no-facet-normal-fix` keeps round 2's two-sided flip of the
interpolated normal instead of orienting it by the triangle and bending it
toward the eye's horizon; `--no-terrain-detail` leaves out the 1-2 m relief
from the 1 m DEM (published through eo-data `detail_ground`, which the
plants and rocks sit on); `--no-terrain-materials` the ground materials on
the NAIP land cover; `--no-sand-detail2` keys the damp band, wrack and
footprints to round 2's constant slope instead of each beach's measured
foreshore. `--no-bluff-soil` and `--no-bank-grade` are reserved.

The scanned rock (`--no-gg3-rock`, eo-landmarks `rocks::scan`; the Poly Haven
scans under `EO_SURVEY_ROOT`, cooked under `EO_NATIVE_CACHE`): `--no-scan-rocks`
leaves out every scan (round 2's procedural rock); `--no-cliff-dressing` the
cliff band's rock faces; `--no-surf-rocks` the intertidal rock field from the
imagery and the bed; `--no-scan-riprap` the
revetment's armour as scanned stone; `--no-rock-geology` keeps round 2's
colours instead of tints from the mapped geologic units.

The coastal vegetation, round 3 (`--no-gg3-vegetation`, eo-landmarks
`vegetation::Gg3`): `--no-naip-planting` keeps round 2's placement instead of
scrub, trees and grass placed from the 0.6 m NAIP image; `--no-cliff-rock-cover`
lets plants stand on a cliff over a beach, mapped bare rock or a sand cliff;
`--no-far-species` keeps round 2's far tree forms instead of the near tier's
coastal species; `--no-far-tree-light` keeps round 2's far card light instead
of a leaf volume with transmission; `--no-bloom-date` leaves out the cited
bloom window and the flower heads' own colour; `--no-grass-color-variety`
keeps every grass bunch in the ground's tone (no meadow mosaic of green and
cured patches by aspect, slope and hollow, no grey-green or brown patches, no
lighter seed heads or flower-tinted tips, no olive to grey-green scrub).
`--no-veg-scans` is reserved.

The second grass pass (`--no-grass2`, eo-landmarks `vegetation::Grass2`):
`--no-meadow-cover` keeps the scattered bunches and tufts instead of a meadow
patch in every 1 m cell of grass, scrub and (inside the NAIP image) the bare
class, each a matted thatch and short-sward mat with blades over it, and keeps
the soil the terrain materials draw on the bare class; `--no-meadow-types`
makes every patch short sward (no wild oats, fescue tussocks, clover and
forbs, ice plant or thatch patches by slope, aspect, bluff edge and scrub, and
no low scrub mounds in the scrub's gaps); `--no-blade-shading` leaves out the
blades' leaf optics (transmission, keel and rolled-margin normals, clump
occlusion, waxy sheen).

The third grass pass (`--no-grass3`, eo-landmarks `vegetation::Grass3`; it acts
inside the second pass's meadow cover): `--no-scrub-mounds` leaves out the
lumpy coastal scrub mounds (coyote brush, sagebrush, bush lupine; leaf clumps
0.5-1.5 m tall) planted where the land cover and NAIP show scrub (including
the summer image's bright green) and on the Marin headland's seaward slopes;
`--no-scrub-bloom` leaves the lupine stands out of flower (coyote brush
there); `--no-bare-ground` gives the eroded ground (steep faces the NAIP shows
bare, red-brown soil, warm bare knoll tops) back to the meadow and the
terrain's bare class back to sward, instead of a red-brown soil mat with
sparse tufts; `--no-meadow-breakup` keeps the meadow's round type and cure
patches, the patch levels' fixed distances (a band across the view) and the
mats' full discs.

The surf and bathymetry (`--no-gg3-water`, eo-water `switches`; the CUDEM
tiles under `EO_SURVEY_ROOT`): `--no-bathymetry` keeps the geometric exposure
instead of the measured sea bed and the swell refracted and shoaled over it;
`--no-surf-break` the surf breaking where the depth says; `--no-swash-foam`
the bay beaches' thin swash line; `--no-obstacle-foam` the white water at
rocks, the fender and walls; `--no-water-body2` keeps round 2's constant
grey in the reflected sky. `--no-ppr-dash` is reserved. `--no-gg2-water`
turns these off too.

The Golden Gate's fifth pass (`--no-gg3-bridge` or `--no-bridges5`, eo-landmarks
`suspension`): `--no-paint-brdf2` keeps the fourth pass's paint instead of
the District's named colour match as a dielectric film; `--no-paint-weathering`
the chalking, touch-up patches, rust bloom at rivet rows and dirt on ledges;
`--no-concrete2` the pylons', housings', piers' and fender's weathered
concrete with its pour lifts and zero-mean staining; `--no-leg-cells` the
tower legs' cellular section and the portal casings' own shadow;
`--no-cable-detail` the cable bands, four-rope suspender groups, spacing
clamps and the lamp standards at the published 150 ft pitch.

### Quality tiers

`--quality` expands, once every switch has been read, to the settings
below; a switch it sets that is also given on the line (`--shadow-map`,
`--no-ssr`, `--sky-quality`, a lighting switch or its `--no-` form) keeps
its own value. Each tier has its own frame budget for `--check-budget` and
`--check-max` at 1920 x 1080; `--budget-ms` overrides it. The bench JSON
records the tier and budget under `settings` and every lighting option under
`lighting`. Every lighting addition draws (none is plumbing only any more).
A feature that is off at start has its shader code compiled out of every
pipeline (eo-render `look::ShaderFeatures`, chosen from the switches before
the renderer is made): the lighting additions, `--grime`, `--street-life`,
`--structures`, `--tunnels`, `--shop-light`, `--facade-clutter`,
`--look cinematic` (`SF_CINEMATIC`), the playable house (`SF_HOUSE`: its
terms, its varyings and its finishes' runtime branches), the sea bed's
habitats (`SF_SEABED`, with a seabed object in the world) and
`--cove-sediment` (`SF_COVE_SEDIMENT`). With none of them the frame costs
what it cost before they existed; with one on, its code is the code it ran
before, so its output is the same.

| Tier | Sets | Budget (ms) |
| --- | --- | ---: |
| `low` | `--shadow-map 2048`, `--no-ssr`, `--no-contact-shadows`, `--sky-quality low`, `--no-ao`, `--no-shafts`, `--no-bloom`, `--surveyed-furniture`, `--tree-basins` | 8 |
| `medium` (default) | the street look: `--grime 1`, `--stand-ins`, `--surveyed-furniture`, `--tree-basins` (made the default with the owner's approval on 2026-11-20, after the citywide street audit; `--no-grime --no-stand-ins --no-surveyed-furniture --no-tree-basins` gives the frame before it) | 10 |
| `high` | `--cascade-blend`, `--far-shadows 1`, `--ambient-volume 1` (with `--ground-bounce`), `--light-shadows 16`, `--headlight-shadows 2`, `--lit-fog 1`, `--smooth-time`, `--shadow-slope-bias`, `--grime 1`, `--street-life 1`, `--stand-ins`, `--photo-finish 1`, `--facade-clutter 1`, `--shop-light 1`, `--car-detail 1`, `--surveyed-furniture`, `--tree-basins`, `--look cinematic`, `--water-wind-texture`, `--water-lean` | 16.6 |
| `hyper` | `high`, then `--shadow-map 4096`, `--sky-quality high`, `--far-shadows 2`, `--ambient-volume 2`, `--probe-grid 2`, `--light-shadows 48`, `--light-shadow-moving`, `--headlight-shadows 8`, `--lit-fog 2`, `--grime 2`, `--street-life 2`, `--photo-finish 2`, `--facade-clutter 2`, `--shop-light 2`, `--car-detail 2`, `--surveyed-furniture`, `--tree-basins`, `--look cinematic` | 33.3 |

The sea's wind texture (`--water-wind-texture`: cat's-paw gust patches,
the tidal jet's rough water through the Golden Gate, the rotated re-read of
the chop cascade) and its lean (`--water-lean`: the anisotropic cascade fade
and sub-pixel slope variance) are drawn from `high` up; `low` and `medium`
leave them out of the water's shaders (each `--no-` form turns it off at any
tier, the positive form on at any tier). With the water's features compiled
in as constants, the two together cost the `medium` water pass about 0.5 ms
on `bay` (2.6 -> 3.1 ms of `water_and_glass` GPU time), 0.25 ms on
`golden_gate` and nothing measurable on `waterfront`.

The tiers are tuned to their budgets on the bench paths (stage T2). With
every feature compiled in, what a tier costs is mostly the lit shader's
code, not the features' own passes: `--probe-grid` (every lit pixel reads
two probes) cost the old `high` 4.9 ms on `city_overview` and 1.6 ms on the
street paths, so the grid is `hyper`'s alone (a bare `--probe-grid` still
takes 1); `--no-ao`, `--no-shafts` and `--no-bloom` (which have no positive
form, so `low` always drops them) take 0.3-0.6 ms off the street paths.
`low` cannot reach 8 ms on `city_overview`: about 4.8 ms of that path is
the CPU's draw encoding (Metal has no indirect-count draw, so each
compacted slot is a CPU draw call; see [What is drawn](#what-is-drawn)) and 3.9 ms the
city's draw, which no tier switch changes without drawing less of the
city. That is left to the owner (draw less in `low`, or a higher `low`
budget); the budget stays 8 ms. Frame total medians, ms, from
`--bench --check-max --quality TIER` on an idle Apple M-series machine
(1920 x 1080, 720 frames a path; worst frames over the budget are named
in the bench JSON):

| Path | `low` | `medium` | `high` | `hyper` | `hyper` `--structures --tunnels` |
| --- | ---: | ---: | ---: | ---: | ---: |
| `street_walk` | 3.2 | 3.9 | 6.0 | 7.9 | 10.7 |
| `city_overview` | 10.7 | 10.9 | 15.1 | 20.0 | 22.5 |
| `kit_street` | 3.3 | 4.0 | 6.1 | 7.9 | 10.3 |
| `drive` | 3.2 | 3.8 | 6.0 | 7.7 | 10.2 |
| `bay` | 5.2 | 5.5 | 7.4 | 8.9 | 9.9 |
| `rain_street_walk` | 4.2 | 4.8 | 7.7 | 9.9 | 12.1 |
| `fog_elevated_sweep` | 5.3 | 5.7 | 8.3 | 10.8 | 11.4 |
| `night_kit_street` | 3.6 | 4.2 | 6.7 | 9.0 | 11.2 |
| `night_waterfront` | 4.5 | 4.9 | 6.7 | 8.2 | 8.5 |

The settings screen (`eo-ui` `settings.rs`) has a "Lighting and detail"
row with these tiers (Low, Medium, High, Hyper real) and a "Hyper real"
preset beside High, Medium and Low; each preset sets the tier of its name.
A separate World block holds "Grade-separated roads" (off, on, on with
tunnels: `--structures`, `--tunnels`), which no preset touches. In the
`--ui` window the stored record applies at start as if `--quality TIER`,
`--no-shadows` (when "Sun shadows" is off) and `--structures [--tunnels]`
were written first on the line, so any switch on the line wins. A change in
the menu reaches the running renderer for the sun's shadows and map size,
the sky (with its shafts and bloom), the surface occlusion and the photo
finish, turns lamp and headlight shadows, the lit fog
and the smooth clock on and off when the game started with them, and turns
the far shadows, ambient volume and probe grid off; facade clutter,
stand-ins, weathering decals, street life, shop windows, the attached
features and the compiled-out lighting coming on and the roads take effect
after restart,
as the rows' notes say. A fresh install stores Medium (the street look);
a file written before the row existed takes the tier of the preset its
rows match (else Medium). The captures and `--ui-bench` never read the file, and
`--no-settings-apply` keeps the window to the line alone.

### The city

One city runs per process. `--city <id>` (eo-app in every mode, and
eo-server) or `EO_CITY` names it; the default is `sf`, San Francisco. The
build defines one more city, `sydney` (see "Sydney" below). An id is
lowercase letters, digits and hyphens. A city the build does not know is
accepted only when its data
folder `public/data/<id>/` exists; otherwise the program stops at start,
before reading any data, and names the id and the folder. The switch is
copied into `EO_CITY` before any thread starts, as the scale switches are.

What places a city comes from the city, resolved once at start (eo-app
reads another city's projection there and stops if its city file cannot be
read; San Francisco's needs no file):

- **Projection.** `eo_data::Frame::city()` is the process's city's frame
  (`Frame::load` for a named city): the `center` and `projection` of its
  city file's `meta`. San Francisco's is pinned to `Frame::sf()`, which
  differs from its city file in the last bit of the metres per degree of
  longitude; the land cover, the far shore and every placed latitude and
  longitude have always used the pinned one.
- **Vertical datum.** The elevation grid's header names the datum
  (`verticalDatum`) and mean sea level above it (`mslAboveDatumM`; San
  Francisco's header spells it `mslAboveNavd88M`). Mean sea level is game y
  -0.55 in every city, so the datum's zero is that far below it. Only a
  header of San Francisco's version may leave the offset out (it keeps San
  Francisco's); a city-neutral header without `verticalDatum` and
  `mslAboveDatumM` is refused.
- **Elevation container.** `ElevationGrid::decode` reads the `EOEL`
  container under the version strings in `ELEVATION_GRID_VERSIONS`:
  San Francisco's `sf-elevation-3dep-cudem-v2` and the city-neutral
  `eo-elevation-grid-v2`. The layout is the same under both.
  `ElevationGrid::load` takes each city's own: San Francisco's for San
  Francisco, the city-neutral one for every other city.
- **Sun, moon and stars.** `eo_look::sun::site()` is the latitude, longitude
  and clock offset from UTC the sun and the moon are computed for, and the
  latitude of the star field's pole. eo-app installs the city's at start:
  San Francisco's definition (37.7749 N, 122.4194 W, UTC-7), Sydney's
  (33.866 S, 151.2085 E, UTC+11), or for a city without one its
  projection's centre on the mean solar hour of its longitude.

- **Sea reach.** How far the sea is drawn past the terrain grid on each
  compass side is on the city's definition (`eo_data::city::SeaReach`,
  `CityId::sea_reach`). San Francisco's is 60 km to the west (the Pacific),
  the north and the east (the bay), none to the south, and 60 km to the
  south under the cinematic look only: the values the water shader always
  held, and its shader source is still the file byte for byte. Sydney and
  any other city have no reach on any side, so the sea ends with its grid and a grid
  edge clipped inland is not drawn as open water (eo-render `city_wgsl`
  writes the city's metres into `wg_reach` when the pipelines are built).
- **Network identity.** The handshake carries the city id (protocol 5,
  eo-net `proto::city_code`), checked before the ground plan and the
  structures: a server refuses a client built for another city
  (`DenyReason::City`) and tells it its own city, and the client prints
  both and the switch to match (`--city`). Bots and the offscreen client
  modes stop on that refusal with a non-zero exit (see "Online").
- **Street standards.** A city reads the cited table of its jurisdiction
  (`CityId::jurisdiction`; San Francisco's is California, read as before).
  A jurisdiction with no table of its own yet reads another's only under
  one approved blanket record of the type 'jurisdiction table not yet
  authored' (`eo_data::standards::TableNotYetAuthored` in
  `JURISDICTION_TABLE_DEVIATIONS`: the jurisdiction, the table borrowed,
  who approved it and when, the standard ids borrowed or all the game
  consumes, and a retire-by note); with neither, `CaStandards::load` is an
  error naming the city and the jurisdiction. One record exists: New South
  Wales ("nsw", Sydney's jurisdiction) borrows California's table, all
  consumed ids, approved by the repository owner on 2026-11-23, retired
  when a New South Wales table covers every id the game consumes. A
  city the build does not define names no jurisdiction and reads no table:
  `CaStandards::load` and eo-app's start are an error naming the city and
  `CityId::jurisdiction`. The one exception is the generated test fixture
  under its reserved id (`eo_data::fixture::CITY_ID`), which reads the
  default table as before; eo-app says so in one line at start.

**Sydney.** `--city sydney` runs the second city the build defines
(`eo_data::city::SYDNEY`): the CBD window from Central station north to
Milsons Point, read from `public/data/sydney/` (its files, builders and
sources are in [public/data/sydney/README.md](../public/data/sydney/README.md)
and [Docs/CITY_DATA_PIPELINE.md](../Docs/CITY_DATA_PIPELINE.md)). Its
definition in `native/eo-data/src/city.rs`:

| | Sydney |
| --- | --- |
| Projection | Its city file's `meta`: centre 33.866 S, 151.2085 E, equirectangular, x east, z south, metres |
| Ground plan | The surveyed one, 1.0 (no ground-plan deviation) |
| Site and clock | The projection centre on a fixed UTC+11 all year (`Site::SYDNEY`). The light rig is a table by clock hour solved for San Francisco on UTC-7; on the start day UTC+11 keeps Sydney's sun within 3.5 degrees RMS of the table's (largest 6.4), UTC+10 within 12.0 (largest 16.2). Daylight-saving switching is not modelled. The clock is therefore an hour ahead of Sydney's civil time on the start date (22 September, standard time), and the start line says so: `clock UTC+11 (pinned to the light table's clock; civil time on the start date is UTC+10)` |
| Credit | The title's credit line names the sources Sydney's NOTICE files require (`CityId::map_credit`): OpenStreetMap contributors, the Copernicus DEM notice, the Sydney Harbour seabed compilation (Wilson and Power, 2018, CC BY 3.0, resampled and cut) and ESA WorldCover (CC BY 4.0), then the avatars, walks and sounds every city shows. It is longer than a screen is wide, so it is broken between credits over a few lines at the foot of the title |
| Sea reach | None on any side (`SeaReach::SYDNEY`): the window's water is enclosed harbour, and the open sea is east of the Heads, outside it |
| Jurisdiction | `nsw`, reading California's table under the blanket record above |
| Content packs | None (`SYDNEY_PACKS`): every pack below is San Francisco's content |

So Sydney runs with its at-grade vehicle streets drawn from the contract
file of its own folder ("Where a city's drawn streets come from" and "The
first walk" below; `--no-streets` gives the plain ground and road ribbons
it had before), kit
buildings from the generic classifier, one extruded volume per building
record (building parts are in the file and not drawn; canopies, ships and
the Harbour Bridge's pylon outlines are not building records, so nothing
stands at the pylon sites until the bridge is built), no landmark set, no
pier decks, no street survey (the props rules place what they derive from
the streets themselves: signals, lamps and furniture, no tree and no sign
plate), no far shore, and a spawn found on its own
roads. Its ground is an estimate, not a survey. The named bench paths are
San Francisco's; `--bench` runs Sydney's own set (see "Paths of a city
without named places" under [Bench](#bench)): `street_walk` and
`elevated_sweep` at the spawn, `night_street_walk`, `extent_overview`,
`shore_walk`, `rain_street_walk` and `fog_elevated_sweep`, and
`route_walk` and `night_route_walk` along its tracked walk route.

**Measuring Sydney.** The defaults draw its streets; the first such run
cooks its kit tiles and far levels under their street keys (`--cache
<dir>` keeps that out of `native/cache`), and `--no-streets` measures the
state of the first boot. Time it with the defaults and nothing else, so two
runs compare: `./target/release/eo-app --city sydney --bench --check-max
--label <name> --out <dir>` (1920 x 1080, `--frames 720`, `--warmup 60`,
the `medium` tier). The report names the city, and the budget line lists
`street_walk` and `elevated_sweep`. Look at it with the tracked shot list:
`./target/release/eo-app --city sydney --shots shots/sydney.json --out
<dir>` (see "Tracked shot lists"). A timing from a machine that is doing
anything else is one measurement, not a frame-budget result; Sydney has no
recorded baseline yet, and no visual-quality claim is made for it. The
tests that hold this are
`cargo test --release -p eo-data --test sydney_real_data` (the files
through the loaders, with no San Francisco file in reach) and
`cargo test --release -p eo-app --test sydney_city` (the simulation
network, the kit, the water and the binary on Sydney), and the two boot
tests under "First boot" below.
`python3 -I scripts/verify/verify-city-data.py --city sydney` checks every
data file against the digest in its NOTICE and the raw inputs present
against the sources lock.

**Content packs.** Content this build holds for one city only is listed on
the city's definition as content packs (`eo_data::city::Pack`,
`CityId::packs`). San Francisco has every pack and behaves as it always
did. Sydney and any other city have none, and get none of San Francisco's content:
each item below is empty, off, or on the neutral value named. A non-default
city prints the packs it lacks on one line at start.

| Pack | Without it |
| --- | --- |
| `DistrictEraPrior` | No district and era prior: the kit classifies each footprint from its own record |
| `Landmarks` | An empty landmark set (no bridge, landmark building, skyline tower, grove, waterfront, pier, promenade, tram track, corridor palm or plaza), no claimed or excluded building record, no landmark deck in the grade-separated roads, no walkable deck, no corridor traffic |
| `HandBuiltBuildings` | No hand-built (Blender) building, an empty kit exclusion list; the ground plan moves no record whole. `--beaver-house` and the `--house-*` switches stop at start with an error naming the city and the pack |
| `RecordFixes` | No footprint record is dropped by a hand list |
| `GroundPlanDeviation` | The ground plan and the heights are the surveyed ones (1.0); `--ground-scale` and `--height-scale` still apply |
| `StreetSurvey` | The street survey tables compiled into eo-props are empty: trees, signs, meters, racks, surveyed points, light and distribution ways, wires, tracks, hydrants, stops, frontages, closed ways, turn lanes, observed blocks. The placement rules still run |
| `StreetContract` | No drawn street: the contract beside eo-street (`data/street-city.json.gz`) is San Francisco's, so the city runs as with `--no-streets` (the ground is the terrain, the kit buildings stand on it, the roads are plain ribbons, a player and a server stand on the elevation grid). One line at start says so; `eo_street::StreetCity::load` is an error naming the city. The simulation runs no lane on a bridge or tunnel way, which nothing draws or builds there (`NativeSource::without_unbuilt_structures`, called by the game's own simulation, a server and `sim_bench` alike): the streets those ways met end there, and one line says how many ways carry no traffic. The simulated cars, and the walkers while crossing, stand on the road ribbon, `meta.streetDesign.roadSurfaceLift` over the terrain (`--no-agent-ribbon`: on the terrain under it); the player still stands on the terrain. A city with a contract file of its own (Sydney) does not hold this pack either and draws that file's streets instead ("Where a city's drawn streets come from"): the rest of this row is then its `--no-streets` state |
| `SoundPlaces` | No placed sound (cable slot, streetcar, subway, foghorn, ship's horn) and no distant siren, whose one recording is the United States pattern; beds, traffic, weather and footsteps play |
| `WindowOracle` | eo-sim's simulated-window oracle is an error, not San Francisco's window. `sim_bench` says one line, skips its window comparison and goes on to its RESULT line; `compare_js` stops with that error |
| `Viewpoints` | No fast-travel viewpoint |
| `NamedPlaces` | The spawn is the vertex nearest the map origin among the vehicle ways at grade (no bridge or tunnel way: `eo_data::spawn_at_grade`), found when the city is loaded; a server puts a client that names no spawn there (`eo_server::city_spawn`, read at the join); the bench runs `street_walk` and `elevated_sweep` there, then the paths found from the city's data (`night_street_walk`, `extent_overview`, `shore_walk`), and skips the named paths with one line; the budget check lists those two standard paths alone; no dive site; no card set, fixed capture view or offline audio scene (see "Modes on a city without a pack") |
| `RoofSurvey` | No measured roof colour and no ground-green table (`EO_ROOF_COLOURS=<path>` still names one) |
| `FarShore` | No far terrain and no outer ring (as `--no-farshore`); no survey relief patch |
| `Lithology` | Every rock is the default type (sandstone) |
| `NamedAreas` | No point is in a named area (the Presidio rules for buildings and vegetation are off); land outside the city's rings is not planted |
| `StraitWaters` | One sheltered sea everywhere (no bay and ocean split, no ocean surf strip), no tidal jet, and the strait's water parts off as with their switches (`--no-water-exposure`, `--no-water-current`, `--no-water-streak-caps`, `--no-baker-surf`, `--no-bathymetry`, `--no-obstacle-foam`) |
| `OffshoreFogBank` | No offshore fog bank; the marine layer is the weather's alone |
| `Climatology` | Every clear day is cloudless, and a held cirrus sky without its own amount takes the least |

**Where a city's drawn streets come from.** Which drawn-street contract a
city has is part of its definition (`eo_data::CityId::street_contract`),
beside its jurisdiction and its site, and is one of three things:

| Contract | Cities | What follows |
| --- | --- | --- |
| `Exported` | San Francisco | The export frozen beside eo-street (`data/street-city.json.gz`), which the `StreetContract` pack names and nothing else does. It is in eo-street's source hash, so the caches that stand on the street surface are keyed by it as they always were. The grade-separated roads can be built (`CityId::structures_built`) |
| `CityFile(kind)` | Sydney | A file of the city's own data folder, `public/data/<id>/<id>-<kind>` (`<id>-street-city.json.gz`), written by a tracked builder in the schema `eo_street::StreetCity::load_gz` reads. Streets are on by default and `--no-streets` turns them off. No grade-separated road is built over it. The kit tile key takes the file's name and bytes and the option tag below; the simulation runs traffic only on the ways it draws |
| none | The generated fixture, any other id | No drawn street, as the `StreetContract` row above says |

Every host that builds a street world starts at
`eo_structures::contract::load` (eo-app, the player's and the server's
ground in eo-player, eo-props' loader): it reads the contract the
process's city has, through `StreetCity::load_gz` and
`apply_ground_scale`, and refuses a city without one in the words
`StreetCity::load` uses. `contract::load_file` reads a contract by its
path, for a test or a tool. The defaults of the `streets` switches and the
start line ask `eo_data::city::drawn_streets`; `--structures` and
`--tunnels` ask `structures_built`. No source outside eo-street calls
`StreetCity::load` or `StreetCity::available`, which mean San Francisco's
export alone (`cargo test --release -p eo-app --test street_contract_seam`
scans for it).

The street options are the ones compiled into eo-street, for every city. A
city whose contract needs a highway class left undrawn or unpainted gets an
edit in `eo_structures::contract::option_edits`, and
`contract::option_tag` names what the edits changed
(`street-options-v1:<field>=+<class>,...`). eo-app appends that tag to the
street tag of the kit tile key (`eo_render::kit::inputs_key_with`). No city
has an edit today, so the tag is empty and every key is as it was.

With a contract file and its streets drawn, a city's simulation leaves out
every vehicle way the contract does not draw
(`NativeSource::without_undrawn_ways_of`, called beside
`without_unbuilt_structures` by the game's own simulation, its props'
signal junctions, a server and `sim_bench`): once a street world exists no
ribbon is drawn for a way without a segment, so a lane there would run
over bare ground. A way's segments name it in `sid`, `<prefix>-<way id>`
(`eo_data::street_contract`), the OpenStreetMap way id. A city file can
hold one way as several road records (Sydney's builder names the further
pieces of a way cut at the extent `<way id>-p<n>`): a record belongs to
the way `eo_data::sim_source::way_of_road_id` gives for its id, and every
record of a drawn way keeps its traffic. With `--no-streets` the ribbons are back and
every way keeps its traffic. San Francisco and a city without a contract
are not touched, and no file is read for them.

**Building a city's contract.** San Francisco's contract is a frozen
export whose exporter is gone, so a contract for another city is written
from that city's city file by
[`scripts/world-data/build-streets.py`](../scripts/world-data/build-streets.py)
(`eo_citydata/streets.py`; Python 3 standard library, run with `-I`):

```sh
python3 -I scripts/world-data/build-streets.py --city sydney --write          # public/data/sydney/sydney-street-city.json.gz and its NOTICE
python3 -I scripts/world-data/build-streets.py --city sydney --out <folder>   # the same bytes and a build report, in a scratch folder
python3 -I scripts/world-data/build-streets.py --score-sf --out <folder>      # the same core on San Francisco's city file
python3 -I scripts/verify/score-street-contract.py <built> eo-street/data/street-city.json.gz --json <out.json>
cargo run --release -p eo-structures --example street_contract_check -- <built> eo-street/data/street-city.json.gz
python3 -I -m unittest discover -s scripts/world-data/tests
cargo test --release -p eo-data --test sydney_street_contract -- --nocapture
cargo test --release -p eo-structures --test sydney_contract -- --nocapture
```

`--write` writes a city's tracked contract and its NOTICE; `--out` writes
the same bytes into a folder outside `public/` (one under it is refused),
and `--out --all-ways` the core's output for every way of the city file,
which is no city's contract. `--city` checks the city file against the
digest its NOTICE records and the extract it names against the city's
sources lock before reading it; the NOTICE of the contract carries that
extract's digest as its source, and the sources lock is not changed (a
contract is a built file, not a raw input). Two runs give the same bytes.

**Sydney's file.**
`public/data/sydney/sydney-street-city.json.gz` is tracked with its NOTICE,
and `verify-city-data.py --city sydney` checks it. Sydney's definition
names it (`CityId::street_contract` is `CityFile("street-city.json.gz")`),
so `--city sydney` builds its street world from it and one line at start
says so: `city: sydney draws its streets from its own contract
public/data/sydney/sydney-street-city.json.gz (--no-streets turns them
off)`. The two tests above read the file by its path, the second through
`contract::load_file` and `build_plan`. It holds
20,575 segments of 4,684 ways and 411 junction records, and plans to
13,236 paved stretches, 3,105 nodes and 404 signalised nodes.

**What the estimated carriageways run into.** The builder reads its own
contract back (`streets.measures`, tolerances under `joins.measure` of the
rules file) and writes what it finds to the report and the NOTICE. It
narrows and moves nothing for any of it. Every segment is sampled every
2 m on both sides, whether or not it has a footway (the footway rule's
own counter, 384 sides, only ever tested a side with a footway and was no
measure of this):

| Measure | Whole extent (333.1 km drawn) | Walk corridor (15.2 km drawn) |
| --- | --- | --- |
| Estimated kerb line inside a building outline | 16.09 km, 1,224 segment sides of 969 segments (4.8 %) | 0.32 km, 36 sides of 31 segments (2.1 %) |
| Carriageway 1 m or more inside one | 5.96 km | 0.09 km |
| Centreline itself inside one | 0.12 km | none |
| The same kerb-line figure counting the 12 outlines below ground | 16.30 km | 0.43 km (centreline 0.11 km) |
| Another way's carriageway overlapping by more than 0.5 m, the ways sharing no vertex | 12.60 km | 0.97 km |
| ... more than 30 m from a vertex they share | 2.53 km | 0.24 km |
| ... within 30 m of a vertex they share (two streets meeting) | 5.64 km | 0.66 km |

An overlap is counted from both ways. 12.2 km of the kerb line inside
buildings is on ways with no `lanes` tag (6.4 % of their length), 3.3 km on
the `lanes=1` ways written with two lanes, 0.5 km on ways written as
tagged; 12.0 km of it is on service ways. The overlaps away from a shared
vertex are the two halves of dual roads (Oxford Street, Parramatta Road,
Broadway) and, in the corridor, the at-grade pieces of the Western
Distributor, the Bradfield Highway on-ramps and the York Street off-ramp,
which carry California's ramp shoulders and State-route lane width; those
corridor places are where the fighting probes of
`sydney_streets::no_two_surfaces_fight_in_the_corridor` sit. No rule holds
one carriageway back from another or from a building: a narrowed
carriageway would be a width that is in no table, which is the owner's to
approve.

The held-back footways already are such widths: 3,007 segment sides carry
a footway width that is no entry of the table and no surveyed value (403
distinct widths from 0.5 m to 4.57 m). The one "jurisdiction table not yet
authored" record borrows California's table whole and does not name them,
and no other record of `CALIFORNIA_STREET_DEVIATIONS` does. Whether they
stand as a recorded deviation, or the builder writes a table width or no
footway and nothing between, has not been decided by the owner.

**The first walk.** The streets are held to one stretch first, the walk
corridor of `scripts/world-data/cities/sydney.json` (George Street from
Martin Place to Circular Quay and the blocks beside it, York Street to
Macquarie Street). Its tests take every denominator from the city file,
so a way the builder leaves undrawn stays in the count; they read the
tracked contract by its path in a process that runs Sydney. Every bar is
the one stated before the first run (2026-11-25). Stage 5 held each unmet
bar to a regression pin, the count of that run; since the
pedestrian-streets stage the walk and coverage tests hold the bars as
stated, with pedestrian streets on (each fixture sets the opt-in for its
own load, as `EO_PEDESTRIAN_STREETS=1` would): a bar that is not met is
printed as NOT MET with its causes and the test fails on purpose (listed
under "Known failing tests"). The George Street walk also runs with
pedestrian streets off and must reproduce the stage 5 run exactly.

```sh
cargo test --release -p eo-props --test sydney_streets -- --nocapture    # coverage, surface, props
cargo test --release -p eo-agents --test sydney_traffic -- --nocapture   # lanes, junctions, walkers
cargo test --release -p eo-player --test sydney_walk -- --nocapture      # a kerb, Pitt Street's footway and Martin Place on foot
cargo test --release -p eo-player --test sydney_first_walk -- --nocapture   # George Street's tracked route on foot, by kind of surface
cargo run --release -p eo-agents --example street_traffic_probe -- eo-street/data/street-city.json.gz   # the same counts for San Francisco
```

| Bar | Corridor | Met |
| --- | --- | --- |
| Every at-grade vehicle way of the city file has a drawn street | 301 of 390 ways; the 89 without (2.3 km) are listed by way id in the test | No |
| Every George Street street record has a drawn street (with pedestrian streets on) | 6 of 11 records, 572 of 1,093 m; the 5 without are the mall (class `pedestrian`, ways 83074980, 169913458, 762585943, 843338821, 1131909515, 521 m): **NOT MET, the width hold**: they have no width tag, so the builder holds them (rule `no-width`; the standards table has no width for a pedestrian street, a mall or a plaza) and they are not drawn even with pedestrian streets on. The width is the owner's decision. The connector between Bond Street and Grosvenor Street has no record at all | No |
| Every pedestrian way of the corridor drawn or held with a reason the builder's rules give (with pedestrian streets on) | 5 of 63 ways drawn (Martin Place, 378 m of 3,315 m); of the 58 held, every named one is in the street NOTICE's `no-width` list and 24 unnamed ones are held by rules the NOTICE counts and does not name | Reasons: yes. All drawn: no |
| No crosswalk, limit line, marking or facing signal head on a flush leg at a junction on Martin Place or in the corridor | 0 junctions to hold: Martin Place's 9 flush runs meet Pitt, Castlereagh, Elizabeth and Phillip Streets with no junction of the plan (the contract writes no junction record for a pedestrian way), and no other flush run of the corridor ends at a plan node | Vacuous |
| No hole in the drawn carriageways and footways (San Francisco's ratio, 1 probe in 1,000) | 0 of 4,949 carriageway and 0 of 817 footway probes on the ways with a street; 1,645 of 6,594 with the 89 undrawn ways counted | On the drawn ways only |
| No ground over the street (12 in 10,000) | 0 of 4,949 | Yes |
| No two surfaces fighting (25 in 10,000) | 25 of 4,949. The test fails, as San Francisco's own does ("Known failing tests") | No |
| A signal head only at a signalised junction of the plan, and every such junction has one | 35 of 35 junctions; 237 vehicle heads | Yes |
| No parking meter, and a parked car only on a way with a parking band | 0 meters; 51 parked cars, each on such a way | Yes |
| Every lane point inside its own way's drawn carriageway | 6,126 of 6,149; the 23 outside are outer lanes of two-way ways with an odd lane count, whose centre is on the kerb line | No |
| Every lane point on the side the contract's lane layout gives its direction | 3,255 of 3,262 (2,864 more are on a centre lane and have no side) | No |
| Every signalised plan node has the simulation's controller within `JUNCTION_NODE_MAX_M` (25 m) | 31 of 35 | No |
| No walker between crossings on a drawn carriageway after the feed's rule | 872 of 942 points; 502 of them are on a footway and 289 are off the drawn street altogether | No |
| A drawn kerb is climbed and stood on, and is the table's height | Pitt Street: 0.150 m drawn, 0.152 m in the table | Yes |
| Pitt Street's footway is walked from Martin Place to the end of its vehicle street without a stall | 697 m, no stall | Yes |
| ... with a drawn surface under every step, stood on (with pedestrian streets on) | 26,099 of 26,306 steps (99.2 %); 9 steps at 5 places have nothing drawn under them and 138 grounded steps are more than 0.03 m off the surface (kerb and ramp transitions). On to Alfred Street the last 35 m are a service link without a footway and the pedestrian stretch 3997098, which has no width tag and is not drawn: 792 more steps with nothing drawn | No |
| Martin Place walked on its centreline from George Street to Macquarie Street (pedestrian streets on): finishes, never held, no height step over 0.182 m, a drawn surface under every step, stood on | 16,416 steps, 429 m walked; held once at (246.0, 189.9), at Martin Place's join to Phillip Street: the drawn surface rises 0.307 m from the flush strip onto Phillip Street's west footway (sf-street-3188362, footway edge at x 246.4), with no plan node within 114 m. A held walker is carried on to its next waypoint, so the walk does not finish on foot: it was carried 48.5 m to (290.2, 209.9), over the stretch east of Phillip Street where nothing is drawn (x about 260 to 289), and then walked the east record (sf-street-524527024) to Macquarie Street. Largest height step 0.244 m at (179, 183); 16,151 steps stood on, 203 grounded steps off the surface by up to 0.25 m. Gaps between its records at the cross streets: 18.4 m at Pitt Street (Pitt's footways, kerb top and carriageway drawn across), 13.2 m at Castlereagh Street and 20.9 m at Elizabeth Street (their carriageways), and 47.4 m at Phillip Street, whose drawn cross-section (footways, kerbs and carriageway) takes about x 246 to 260 of it, with nothing drawn east of it to x 289. The control stands within 0.03 m of the strip at 9 of 17,879 steps | No |

The walk's control is the same route in the world `--no-streets` gives:
it finishes, and the feet stand on the drawn surface at no step. Over the
whole extent the same counts are printed and not asserted (274 of 102,126
lane points outside, 74 of 61,627 on the other side, 16 of 404 signalised
nodes without a controller, 1,748 of 25,713 walker points on a
carriageway; fights 223 of 89,782 probes with a surface). San Francisco
misses the four traffic bars by more on its own surveyed contract (lane
points outside 5,865 of 261,034, on the other side 3,934 of 92,574, nodes
without a controller 145 of 1,073, walker points on a carriageway 7,443 of
82,467): the bars are stricter than what either city does today. The trees
of the props rules are 0 in the corridor: street trees come from a survey
Sydney does not have. No test here says how a street looks, and the visual
gate's verdict is unchanged.

**George Street on foot.** The corridor's own street is walked along its
tracked route (`native/shots/sydney-walk.json`, "Tracked walk routes"):
909 m from just south of Martin Place to the corridor's north edge at
Circular Quay, in Rapier at a walk (`sydney_first_walk`), and at a sprint
by the binary (`eo-app --city sydney --bench --play`, with and without
`--no-render`). The contract draws 252 of the route's 891 m of legs, in
two stretches: the service way south of Martin Place (way 1245722036,
51 m) and the vehicle street from Essex Street north (ways 252445027,
554563599, 949554948, 83240759, 201 m). It does not draw the mall (ways
169913458, 762585943, 843338821, 1131909515 and 83074980, class
`pedestrian`, 521 m) or the two stretches with no record (114 m between
Bond Street and Grosvenor Street, 4 m where the mall's line and the
vehicle street's do not meet). So **the corridor's bar, George Street on
a drawn surface from Martin Place to Circular Quay, is NOT MET**, and the
walk proves only the vehicle-street parts, where it finds more that is
wrong. The bars were stated before the first run (2026-11-25). Since the
pedestrian-streets stage they are held as stated (stage 5's regression
pins are gone) with pedestrian streets on, the state the tracked route is
written in; the default state (off) must give the stage 5 run exactly, and
does. Pedestrian streets on change nothing the walk can reach on this
route: the mall is held for width, so no leg of the route is drawn that
was not, and the only new surface under the feet is Martin Place where the
route crosses it (623 steps). Each unmet bar is printed as NOT MET with its
causes and `sydney_first_walk` fails on purpose:

| Bar | Measured (headless, at a walk, pedestrian streets on) | Met |
| --- | --- | --- |
| The tracked file is what its generator writes, and every waypoint lies within its claim of its line | Byte for byte, in both states (0 waypoints differ off); 27 footway waypoints at most 4.96 m from their way's centreline, the 30 others on their own centreline points | Yes |
| Every footway waypoint has a drawn footway under it | 21 of 27; 4 stand over a hole of the footway's surface (waypoints 1 and 7 of way 1245722036, 40 of 252445027, 55 of 83240759), 2 on the carriageway of a junction (38 and 47 of 252445027) | No |
| The walker is never held (5 s without moving a metre) | Held 4 times and carried on: in three holes of the drawn footways, 0.43, 0.58 and 0.72 m deep, which it falls into and cannot step out of (ways 1245722036 at (-133, 263), 252445027 at (-20, -525), 83240759 at (8, -585)), and at the Bond Street to Grosvenor Street connector, which has no record, where a drawn street crosses 0.45 m above the terrain, at (-92, -259) | No |
| The feet's height never changes between two grounded steps by more than the table's kerb (0.152 m) plus the standing tolerance (0.182 m) | 0.689 m, the fall into the hole of way 252445027 at (-20, -525) | No |
| Between two footway waypoints no step is on the terrain | 1,024 of 9,758 steps at 6 places (the three holes, held 5 s in each, and three gaps beside them) | No |
| ... and none on a vehicle carriageway outside a crossing | 0; 917 steps are on a carriageway inside a junction of the plan | Yes |
| ... and every step stood on a drawn surface | 8,612 of 9,758 (1,024 on the terrain, 122 on a drawn surface not stood on: kerb and ramp transitions and the falls) | No |
| The whole route is on a drawn surface (no step on the terrain) | 22,376 steps on the terrain: toward the mall's five legs (1,427, 5,742, 1,739, 3,626 and 4,395 steps: no width tag, held for width), toward the connector with no record (4,423) and between footway waypoints (1,024) | No |
| Every George Street record of the route is drawn, and on a drawn leg of the class `pedestrian` the walker stands on its surface and never on the terrain | 5 of 10 records with a way (the 5 mall records are held for width; the 2 connectors have no record); no pedestrian leg of the route is drawn, so the second half cannot be shown here | No |
| With pedestrian streets off the walk is the stage 5 run, exactly | 34,020 steps, held 4 times, 0.689 m, between footway waypoints 7,695 / 917 / 122 / 1,024 (footway / carriageway in a crossing / not stood on / terrain), elsewhere 598 / 73 / 421 / 337 / 358 / 22,475 (footway / verge / in a crossing / outside one / not stood on / terrain) | Yes |
| Never under the ground collider, never inside a building, grounded | Smallest gap -0.002 m, grounded 99.4 % of 34,255 steps (876 m) | Yes |
| The control: the same walk in the world `--no-streets` gives fails the surface bar, and stands on no pedestrian street | It finishes without being held (896 m, largest change of height 0.010 m), stands on a drawn surface at no step between footway waypoints and on a pedestrian street at none | Yes |

The causes, in one place: the mall's five records have no width tag (the
owner's width decision; until then George Street is not drawn from Martin
Place to Essex Street); the connector has no OpenStreetMap way; and the
drawn footways of ways 1245722036, 252445027 and 83240759 have holes (the
terrain and the streets do not share a datum).

Under the feet between footway waypoints, by kind: footway 7,695 steps,
vehicle carriageway inside a crossing 917, pedestrian-street surface 0 (a
footway is counted apart from it), a drawn surface not stood on 122,
terrain 1,024, in both states. On the undrawn legs the walker also
crosses the drawn streets that cross the mall, which have no junction with
it: 598 steps on their footways, 421 on a carriageway inside a junction of
the plan and 337 on one outside any.

The drawn surface stands above the terrain all along the corridor: 0.5 m
south of Martin Place, 0.6 m at Alfred Street and 1.4 m at the route's
north end. The terrain is an estimate from a 30 m surface model with
buildings in it (`public/data/sydney/README.md`), the streets take a
smoothed profile over it, and the ground beside and under them is pressed
down, so a gap in a footway's surface is a pit and the edge of a drawn
street is a step a walker cannot climb.

**What the streets cost.** Matched `--bench --check-max` runs of one
session, 1920 x 1080, `medium`, three rounds of four configurations run
one after another (2026-11-25; the machine was not idle and slowed
through the session, so these are single measurements, not frame-budget
results). Median frame, ms, the range of the three runs:

| Path | `--no-streets` | Streets | Streets cost, per round | Without props (`--no-props`) | Without agents (`--no-agents`) |
| --- | --- | --- | --- | --- | --- |
| `street_walk` | 7.3 to 7.4 | 8.5 to 9.4 | 1.2, 2.0, 1.9 | 7.5 to 8.3 | 7.9 to 8.7 |
| `elevated_sweep` | 8.3 to 8.5 | 9.7 to 11.3 | 1.4, 2.4, 2.8 | 8.6 to 9.8 | 9.6 to 10.7 |
| `night_street_walk` | 8.3 to 9.9 | 9.8 to 11.2 | 1.5, 1.2, 0.8 | 9.2 to 10.0 | 8.2 to 9.0 |
| `extent_overview` | 6.0 to 6.6 | 6.4 to 7.1 | 0.5, 0.5, 0.5 | 6.7 to 7.2 | 6.4 to 7.0 |
| `shore_walk` | 8.0 to 8.9 | 9.3 to 10.0 | 1.4, 1.1, 0.9 | 8.9 to 9.2 | 9.3 to 10.0 |
| `rain_street_walk` | 9.5 to 11.2 | 10.8 to 12.2 | 1.3, 0.9, 1.0 | 10.1 to 11.4 | 9.0 to 9.6 |
| `fog_elevated_sweep` | 13.3 to 14.4 | 14.5 to 15.7 | 1.3, 1.3, 1.5 | 14.5 to 15.8 | 14.5 to 15.2 |

With its streets on, Sydney's median frame is over the 10 ms budget on
`elevated_sweep` and `night_street_walk` in two of the three runs, and
on `rain_street_walk` and `fog_elevated_sweep` in all three; the last
two were over it without streets in the same session, and
`fog_elevated_sweep` always was. `--no-streets` gives the first boot's
cost back (within 0.4 ms of its recorded runs in the first round, before
the machine slowed). The run-to-run spread of one configuration is up to
1.6 ms, so the two right-hand columns resolve little: the props on the
streets cost 1 to 2 ms of `street_walk` and `elevated_sweep` (1.0, 1.0,
1.9 and 1.1, 1.1, 2.4 by round) and are not resolved elsewhere; the
agents cost 1 to 3 ms of the night and rain street walks (0.8, 2.9, 2.4
and 1.2, 2.1, 3.3) and are not resolved elsewhere. Nothing in this stage
reduces the cost of the streets.

**The streets are on by default ahead of two conditions.** AGENTS.md lets
a new feature become the default only after matched captures and, where it
changes the look, a review under the visual gate, and asks for a cost per
path from matched runs on an idle machine. The matched captures exist. No
review under the visual gate was held for Sydney's streets (the verdict
stays REJECT and no visual claim is made), and no timing of this stage is
from an idle machine: every round above and below, and the two the final
review took, ran at a load average of 2 to 12. With streets the median
frame is over 10 ms on `fog_elevated_sweep` in every round (as it is
without them) and within 0.6 ms of it on three more paths in the quietest
rounds; in the review's two loaded rounds it was over on three and on six
of the nine paths, and the binary's own budget check failed in one of
them (`elevated_sweep` 11.0 ms). Two more rounds after the review, same
binary, load average 3.6 to 6.5: over on two and on six of the nine
paths, the budget check failing in the second (`elevated_sweep` 11.2 ms);
without streets only `fog_elevated_sweep` was over in all four. Whether
Sydney keeps its streets on by default before both conditions are met, or
they wait behind an opt-in switch, is the owner's decision and has not
been made; `--no-streets` gives the first boot's world and cost.

**The route paths, and the same measurement again.** With `route_walk`
and `night_route_walk` in the run, three more rounds of two
configurations, matched and one after another (2026-11-25, later the same
day; load average 2 to 4, so single measurements again, not frame-budget
results). Median frame, ms, the three runs:

| Path | `--no-streets` | Streets | Streets cost, per round | Worst frame, `--no-streets` / streets |
| --- | --- | --- | --- | --- |
| `street_walk` | 7.38, 7.40, 7.38 | 8.60, 8.69, 8.56 | 1.2, 1.3, 1.2 | 13.1 to 16.4 / 15.9 to 17.5 |
| `route_walk` | 7.13, 7.13, 7.17 | 8.84, 8.44, 8.31 | 1.7, 1.3, 1.1 | 11.7 to 12.1 / 14.3 to 16.2 |
| `elevated_sweep` | 8.91, 9.35, 9.20 | 10.32, 10.99, 10.71 | 1.4, 1.6, 1.5 | 13.6 to 14.1 / 20.1 to 31.3 |
| `night_street_walk` | 9.50, 9.36, 9.57 | 10.45, 10.40, 11.30 | 1.0, 1.0, 1.7 | 17.3 to 18.3 / 16.3 to 22.3 |
| `night_route_walk` | 8.55, 8.29, 8.78 | 9.79, 9.73, 10.11 | 1.2, 1.4, 1.3 | 17.0 to 17.7 / 17.3 to 18.7 |
| `extent_overview` | 6.49, 6.66, 6.47 | 6.72, 6.86, 6.97 | 0.2, 0.2, 0.5 | 10.8 to 11.7 / 11.0 to 11.2 |
| `shore_walk` | 8.86, 9.18, 8.91 | 9.61, 9.72, 10.43 | 0.7, 0.5, 1.5 | 15.2 to 15.3 / 15.3 to 16.6 |
| `rain_street_walk` | 9.77, 9.86, 10.15 | 10.96, 11.23, 11.00 | 1.2, 1.4, 0.9 | 17.6 to 20.8 / 20.5 to 22.4 |
| `fog_elevated_sweep` | 14.41, 14.12, 14.34 | 15.43, 15.60, 16.04 | 1.0, 1.5, 1.7 | 21.8 to 22.9 / 22.8 to 23.5 |

On the tracked route the drawn streets cost 1.1 to 1.7 ms of the median
frame by day and 1.2 to 1.4 ms at night. With streets the median is over
the 10 ms budget on `elevated_sweep`, `night_street_walk`,
`rain_street_walk` and `fog_elevated_sweep` in all three runs, on
`night_route_walk` in one and on `shore_walk` in one; without them on
`fog_elevated_sweep` in all three and on `rain_street_walk` in one. The
worst frame of every path is over the budget in every run, with and
without streets, so `--check-max` fails on Sydney either way, as it does
on San Francisco on this machine ("Known failing tests"). The budget
check, which holds `street_walk` and `elevated_sweep` to a 10 ms median,
fails with streets (on `elevated_sweep`) and passes with `--no-streets`.
Nothing in this stage reduces any of it.

Two more matched rounds on the stage's last code (2026-11-26, load
average 2 to 7, single measurements again): the streets cost 0.7 to 1.2
ms of the median on `street_walk` and `route_walk`, 0.7 and 1.2 on
`elevated_sweep`, 0.5 to 2.3 on the two night paths, 0.1 to 0.3 on
`extent_overview` and 0.4 to 1.4 on the others. Every median but
`fog_elevated_sweep`'s (14.0 and 14.2 ms with streets, 12.9 and 13.3
without) was under 10 ms in both rounds, with `elevated_sweep` at 9.5 ms
and `rain_street_walk` at 9.9 ms with streets, so the budget check passed
with and without streets in these two rounds and failed with them in the
three above: Sydney's `elevated_sweep` sits at the budget, and which side
it falls on is the machine's load. The worst frame of every path was over
10 ms either way, but for `extent_overview` (9.5 to 10.3 ms).

The walk itself (`--bench --play`, rendered, 1920 x 1080): the player's
step has a median of 0.045 ms with streets and 0.035 ms without (budget
0.5 ms), and its longest step is 1.66 ms and 0.33 ms (budget 2 ms): both
pass. The walker reaches the route's end in 7,985 frames with streets
(held once, at the drawn street that crosses the undrawn stretch; at a
sprint it runs over the three holes the walk falls into) and in 7,326
without; no frame has the feet more than 5 cm under the ground collider.
Under the feet with streets, by frame: footway 2,082, verge 19,
pedestrian-street surface 0, vehicle carriageway inside a crossing 309 and
outside one 107 (the drawn streets that cross the mall), a drawn surface
not stood on 194, terrain 5,274; the largest change of the feet's height
between two grounded frames is 0.417 m. The drive keeps the route found
from the data: 811 m, all four wheels down in 3,585 of 3,600 frames with
streets and in all of them without.

The first run with streets cooks Sydney's kit tiles and far levels again
under their new keys: 608 packs of 7,961 buildings (49 s of worker time)
and 110 far cells (33 s) while the bench ran, 2.5 GB and 0.25 GB on disk,
beside the 2.5 GB and 0.24 GB of the `--no-streets` keys, which stay
valid.

A client and a server agree on Sydney's streets because both build them
from the same tracked file: the handshake carries the city, the ground
plan and the structures switch, and no digest of the contract, so a
client built from a different contract file is not refused (as a San
Francisco client started with `--no-streets` never was).

**Which ways get a street.** A city's tracked contract holds its at-grade
vehicle streets. `selection` in the rules file lists the rules that leave
a way undrawn, tried in order; the NOTICE counts each, with the at-grade
vehicle road it takes. That road is drawn as a plain ribbon for a city
with no contract and no ribbon is drawn once the city has one
(`eo-render/src/scene.rs`), so it is road the city shows without streets
and loses with them. For Sydney, of 19,787 ways (5,564 of them at-grade
vehicle ways, 356.5 km):

| Rule | Ways | At-grade vehicle road it takes |
| --- | --- | --- |
| `class`: not a vehicle way (footways, paths, steps, cycleways, corridors, pedestrian streets, bus-only ways, tracks) | 13,853 | none |
| `structure`: a bridge or a tunnel, of every class | 370 | none (never a ribbon) |
| `enclosed`: tagged indoor, or on a level other than the ground's | 21 | 0.85 km |
| `inside-buildings`: a passage through a building, or half its centreline inside building outlines | 101 | 2.57 km |
| `sliver`: shorter than the node snap | 2 | 1 m |
| `structure-only`: controlled-access ways joined only to bridges, tunnels and each other | 33 | 2.58 km |
| `driveway-stub`: a driveway with an end that meets no other drawn way | 723 | 17.37 km |
| drawn | 4,684 | (333.1 km drawn) |

Inside the walk corridor of `scripts/world-data/cities/sydney.json`
(George Street from Martin Place to Circular Quay and the blocks beside
it) the rules take 1,772 m of at-grade vehicle road: 104 m enclosed, 228 m
inside buildings, 493 m of expressway between structures and 947 m of
driveway stubs. All of it would lose its ribbon, so the bar "no road is
lost inside the corridor" is not met; what is lost is service ways (two
of them named lanes: a level of Wynyard Lane and the passage of Bridge
Lane through a building) and pieces of the Cahill Expressway, the
Bradfield Highway and the Western Distributor, and no other named street. A way with a layer tag and neither bridge nor
tunnel is drawn on the ground (72 ways; the NOTICE lists them): the tag
alone moves nothing. `covered=yes` is not a rule: George Street under the
railway at Circular Quay is a street on the ground.

**Pedestrian streets are not drawn by default**, in any city. Since the
pedestrian-streets stage, a contract may declare classes drawn flush
(`flushHighways`), and the engine draws them as a kerbless paved strip with
no junction paint behind `--pedestrian-streets` (off by default;
`--no-pedestrian-streets` wins and strips them on load). Sydney's contract
declares `pedestrian` and writes the 35 pedestrian ways (127 segments,
2.217 km) that carry a width tag, Martin Place among them; the 217 with
none (13.61 km, every George Street mall record and Pitt Street Mall among
them) are held by the builder's rule `no-width`, because the standards
table has no width for a pedestrian street and its placeholder is a
vehicle lane clearance (public/data/sydney/README.md and the street
NOTICE).

With pedestrian streets on, every consumer decides by the flush bit
(eo-street `Entry::flush`, `Approach::flush`), never by the class or the
city: eo-props places no vehicle signal head and no pedestrian crossing
for a flush leg and keeps a flush run out of the signal rules' carriageway
clearance (`signals.rs`); no parking stall is planned on one (the class is
not parkable, and Sydney reads no lot frontage); eo-agents' feed takes a
flush run for no carriageway (`feed::Carriageways`); eo-player counts a
flush run's strip and ramp as `pedestrian_street_surface`, and the route
generator gives a waypoint on one `Claim::PedestrianStreet`; eo-render's
wear decals (`cc0_decals.rs`) place nothing on one (1,032 carriageway wear
decals lay inside flush strips before). eo-sim is unchanged (it reads the
contract's vehicle classes, not the plan). Measured over the 89 flush runs
(2,217 m; 13 segments, 378 m, in the walk corridor) by eo-props
`sydney_pedestrian_streets` and eo-render `pedestrian_decals`: no crosswalk
planned on a flush approach, no head or crossing for a flush leg, no car
planned for a flush run, no tactile pad inside one (38 at the junctions
where one meets a kerbed leg), no carriageway wear decal inside one, and
at all 16 junctions with a flush and a kerbed leg the kerbed legs'
crosswalks and limit lines equal the off state's. **NOT MET** (a test
written to fail): 2 marking triangles lie within a flush run, a secondary
street's own lane paint (Macquarie Street's, segments 3848 and 19216) under
the 17 m edge of Martin Place's last 2.2 m segment (20690) at (340.9,
229.8); the test lists 6 places where a flush strip lies on a vehicle
carriageway away from any junction. Measured one by one
(`bench-out/sydney-mall/fix-final/six_places.py`), the causes are the
engine's, not the contract's: for 20690, 20577 (Martin Place, 34 m) and
20633 (The Goods Line, 7.2 m) the strip's width reaches a carriageway its
centreline does not (20690's centreline stays 9.7 m from Macquarie Street's,
half-width 6.1 m; 20577's free end, joined to nothing, is only 0.1 m
inside Castlereagh Street's carriageway); for 20607, 20631 and 20646 a kerbed run continues as a
flush run through a shared segment end of only those two segments (20631
from living street 17983's dead end), where the engine draws no
transition. Two street-plan choices keep the overlap and its paint:
`plan_carriageway_yield` lets a flush run and a kerbed run never yield to
each other (`any_flush && flush[e.owner] != flush[order[mine]]`), and its
probe walks a run's centreline only, so a wide strip's edge is never
tested. The builder's `crossing-off-node` rule also tests centrelines
only, and another contract build would not remove these places. Letting
the strip yield to, or be trimmed by, a kerbed carriageway it overlaps, and
a kerbed-to-flush transition, are eo-street changes put to the owner (they
move San Francisco's street key again). With pedestrian streets
off (the default, or killed) the street, props and agents digests are
byte-equal to the build before the switch existed, the George Street walk
is the same 34,020 steps (held 4, worst 0.689 m), and the play numbers
are equal.

**The walk bars with pedestrian streets on** are held as stated, no pin
(`sydney_first_walk`, `sydney_walk`, eo-props `sydney_streets`; "The first
walk" and "George Street on foot" give every number). Met: the default
state reproduces the stage 5 George Street walk exactly; the control
stands on no pedestrian street; 623 steps of the George Street route stand
on Martin Place's surface; the corridor's held pedestrian ways each have a
builder's reason. NOT MET, each test failing on purpose with its causes:
George Street 6 of 11 records drawn (the mall's 5 held for width, the
owner's decision), the walk held 4 times with a 0.689 m fall (the
connector with no record at (-92, -259) and the footway holes of ways
1245722036, 252445027 and 83240759), the terrain under 22,376 steps of the
route, and every step stood on (George Street 8,612 of 9,758 between
footway waypoints, Pitt Street 26,099 of 26,306). Martin Place, walked on
its centreline, is held once at its join to Phillip Street, where the
drawn surface rises 0.307 m from the flush strip onto Phillip Street's
west footway (a failed join to a drawn vehicle street, not a hole), is
carried 48.5 m over the stretch east of Phillip Street where nothing is
drawn (x about 260 to 289), steps 0.244 m once, and meets Pitt,
Castlereagh, Elizabeth and Phillip Streets with no junction of the plan (a
footway, kerb top or carriageway across its line), so the junction bars at
Martin Place have no junction to hold.

**What pedestrian streets cost.** One binary (HEAD of the stage), one
scratch cache, three rounds of `--bench --check-max` off then on and the
rendered `--bench --play` route off then on, interleaved (2026-11-27,
1-minute load 4.6 to 24.7, swap nearly full: **a busy machine, not a
budget result**). Median frame total, ms, the three runs; the on-off
difference is of the medians of the three:

| Path | Off (default) | On (`--pedestrian-streets`) | On - off | Worst p95 off ; on | Worst frame off ; on |
| --- | --- | --- | --- | --- | --- |
| `street_walk` | 8.94, 12.58, 10.66 | 8.93, 11.62, 9.97 | -0.69 | 16.5 ; 14.9 | 20.2 ; 25.6 |
| `route_walk` | 9.10, 12.55, 10.40 | 9.23, 11.87, 11.49 | +1.09 | 14.5 ; 14.8 | 39.2 ; 28.7 |
| `elevated_sweep` | 11.29, 15.77, 12.01 | 11.90, 13.28, 12.05 | +0.04 | 32.0 ; 16.9 | 476.3 ; 58.1 |
| `night_street_walk` | 11.00, 14.80, 11.62 | 16.47, 13.04, 12.05 | +1.43 | 19.4 ; 19.6 | 65.3 ; 54.9 |
| `night_route_walk` | 10.47, 12.21, 11.26 | 18.42, 12.65, 11.47 | +1.39 | 14.4 ; 25.2 | 63.8 ; 48.6 |
| `extent_overview` | 6.92, 8.38, 7.97 | 16.73, 8.16, 9.65 | +1.68 | 9.5 ; 28.7 | 59.4 ; 140.1 |
| `shore_walk` | 9.40, 12.23, 11.19 | 34.42, 11.54, 12.54 | +1.35 | 15.5 ; 143.1 | 50.0 ; 911.2 |
| `rain_street_walk` | 10.93, 13.55, 12.68 | 40.66, 14.20, 14.24 | +1.56 | 17.5 ; 116.2 | 39.8 ; 509.8 |
| `fog_elevated_sweep` | 16.42, 19.69, 19.26 | 35.88, 19.40, 20.42 | +1.17 | 24.4 ; 57.2 | 84.9 ; 461.9 |

The first "on" run ran at a load of 24.7 and is several times slower on
four paths; without it the on-off differences are within the spread of
one configuration (up to 4 ms between runs of the same state), so the
cost of pedestrian streets is **not resolved** by these runs. Every path
but `extent_overview` is over the 10 ms budget in the median of at least
one run in both states, and the binary's budget and max checks fail in
all six runs: the frame budget is not met for Sydney on or off on this
machine, as before the stage. The play route: frame CPU median 1.65 to
2.07 ms off and 1.55 to 1.86 ms on, player step median 0.044 to 0.074 ms
in both, no difference resolved. The table and the script are in
`bench-out/sydney-mall/S5/` (`cost-table.txt`, `frames.py`).

**San Francisco's street key has moved; its recook is pending.** The
pedestrian-streets edit is under `eo-street/src`, which is hashed into
`STREET_SOURCE_HASH`: it moved from `b81034a4dd00c73d` (the reference of
the landmarks stage, quoted further down) to `b93bbdb9d3274748`. San
Francisco's kit-tile and far-level (HLOD) keys move with it, so the next
San Francisco run cooks a new kit-tiles key and a new HLOD key into
`native/cache` (about 13.3 GB and 2.5 GB, about 15.8 GB together, measured
from the current keys `b23680bc52e6a5ae` and `3474eb86557faa35`). The one
approved recook, with matched San Francisco captures, scene cards and
bench images before and after, **has not run**: free disk stayed under
the gate set for it. Until it runs, that San Francisco is unchanged rests
only on the street, props and agents digests (the same in every switch
state) and on San Francisco's contract declaring no flush class; it is
NOT VERIFIED by captures. Also in `native/cache` from this stage: a
Sydney cook with `--city-landmarks` (pedestrian streets off) at the moved
key, kit-tiles `52a32bde248b5b03` (partial, 1.5 GB) and HLOD
`ed0c8a13161a25de` (253 MB), written 2026-11-27 15:04 to 15:09 by a run
that used the default cache; it is not San Francisco (its HLOD covers
Sydney's grid). `cargo test --release -p eo-app` itself cooks San
Francisco into `native/cache` (`frame_budget` and `occlusion_check` run
the San Francisco bench on the default cache): run after the key moved
(2026-11-27, 17:51 to 17:58), it wrote San Francisco's new HLOD key
`f4c0ea98c77b6023` in full (5,418 cells, 2.5 GB) and part of its new
kit-tiles key `79ee46557ded0781` (2,138 files, 4.4 GB). That partial cook
is not the recook's proof: it has no before and after captures.

What follows is the scout that found why the class could not be
drawn before that stage, kept as the record. The street options
leave the class out of the paved classes, and a scout
(`cargo run --release -p eo-props --example pedestrian_street_probe --
<contract>`, on a scratch contract with all 281 of Sydney's pedestrian
ways written, the class taken out of `exclude_highways` and put into
`unmarked_highways` through the options' public fields) shows what
drawing it would give. The lane rules behave: no lane paint and no parking
term on any of the 576 stretches, and within their width no rule-placed
prop but seven tactile pads, with one parked car on or beside one. The junction and surface code does not read the
class (the counts below are taken from the built tile mesh and the placed
props, not from a copy of the mesh's rules):

- `mesh.rs` `emit_approach_paint` paints a limit line on every approach
  that traffic can arrive by at a junction that earns paint, and a
  crosswalk where `plan.rs` marks the leg (`crossing_painted`, which a
  signalised junction sets on every leg): the built mesh holds a limit
  line on 15 legs of the class and a crosswalk across 6 (14 and 5 of them
  at a mouth onto another street, one of those on George Street). The only options that would stop it
  (`stop_bar_depth`, the crosswalk depths) are one value for every street.
- The stretch is laid as a carriageway between kerbs (`Layer::Carriageway`
  at its centreline), not as paving flush with the footways.
- At each of the 6 signalised junctions with a leg of the class the
  signal rules hang vehicle heads that hold the mall's traffic (11 heads
  in all), beside the pedestrian heads.
- `eo-agents` `Carriageways` takes every stretch of the plan for a
  carriageway, but moves a walker only onto a footway the stretch has.
  Written without footways, as the scout writes the class, a mall keeps
  its walkers (`cargo run --release -p eo-agents --example
  pedestrian_carriageways_probe -- <contract>`: the rule leaves 1,721 of
  1,728 points asked on the 576 stretches alone), standing on a surface
  laid as carriageway.

Zero paint at a mall mouth cannot be reached through `StreetOptions`'
public fields or a contract field (writing a mall as one-way streets
flowing away from each junction would stop the limit lines and would be a
false survey value). So the class stayed undrawn until an edit under
`eo-street/src` (the pedestrian-streets stage). What it cost Sydney before
that stage, and still costs it by default: George Street between Martin Place and
Alfred Street, Martin Place and Pitt Street Mall have no drawn surface,
and the vehicle streets that cross them meet no junction there, so 15 of
the 72 signalised junctions a first prototype placed in the walk corridor
have no junction record (35 records are in it). Drawing the class needs an
edit under `eo-street/src` (see "What the later stages need"), which
changes San Francisco's cache keys.

George Street between Bond Street and Grosvenor Street has no highway line
in OpenStreetMap: the mall is mapped there as an area, with the light
rail's track through it. A connector record inferred from that geometry
would be a pedestrian street with no width tag; none is written.

Every edge of every way is one two-point segment with the 30 keys the
frozen file has; keys are unique and the file is sorted by them. A value
comes from one of three tiers, which the build report counts by segment
and by kilometre:

| Tier | What | Where from |
| --- | --- | --- |
| survey | lanes (only where the count written is the tag's), one-way, maxspeed, sidewalk, parking and cycleway sides, a footway's width | The way's own OpenStreetMap tags in the city file |
| borrowed | every width and every default speed | An entry of the street-standards table, named by id in `eo_citydata/street-contract-rules.json` (for Sydney the California table, under the one "jurisdiction table not yet authored" record) |
| INFERRED | the lane count of an untagged way, a lane count that is not the way's tag (a two-way way tagged `lanes=1` is written with two), a footway on an untagged street, a class's street type, an unstated parking orientation, a footway held back to the building line or to the other carriageway of a dual road, no footway inside a roundabout, a signal moved onto its junction, which ways are streets at all where geometry decides it, the width of a way that carries no traffic and has no width tag | A rule of the builder, where the survey says nothing or where the builder writes something other than the survey's value |

So **a kerb-to-kerb width is an estimate**, lanes times the table's lane
width plus the tagged bands, never a measured carriageway. There is no
street dimension in the builder's Python: a test reads its tokens and
allows a few structural integers only. The rules file holds the table ids,
the class rules and, under `mirrors`, the engine constants the builder has
to repeat (the speed parser's units, the State-route lane rule, the
simulation's untagged lane count and its signal-to-junction distance);
`tests/test_streets.py` asks the engine itself for each
(`cargo run -p eo-data --example street_standards_probe`) over every
table id, highway class and maxspeed of both city files and fails on a
difference, or on a vehicle class the engine knows and the rules do not.
The node snap, the narrowest drawn footway and the unpaved classes are
read from `eo-street/data/street-options.json` at build time.

What the builder does that the frozen file does not:

- **Lanes are the simulation's.** The `lanes` tag, else two on a two-way
  way and one on a one-way way, a two-way way carrying (n + 1) / 2 forward
  and at least one back (`eo_sim::native`), so the drawn lanes are the
  driven ones. The frozen file draws one shared lane on a narrow two-way
  way; `lanes:forward`, `lanes:backward` and centre turn lanes are not
  read. A two-way way tagged `lanes=1` therefore gets two lanes and twice
  the width its tag gives. That count is the builder's, not the survey's:
  its tier is inferred, and the report (`lanesTagNotWritten`) and the
  NOTICE count it by class. On Sydney it is 539 segments of 155 ways,
  12.4 km, mostly service lanes and residential laneways, and the
  estimated kerb line is inside a building outline on 26.8 % of their
  length against 0.4 % on ways written as tagged. Drawing them one lane
  wide needs the simulation's lane count to agree and is not done.
- **Ends are not moved.** A way's vertices stay where the city file has
  them. Where two paved ways cross, or one ends on another's edge, with no
  vertex in common, both are cut at one point (an existing vertex within
  the node snap, else one computed point given to both), because the
  street plan joins segment ends only.
- **No street is upgraded.** A class has one street type; `alley` is never
  inferred.
- **Sides.** `sl`, `pl`, `cl`, `shl` are the negative-lateral side, which
  is OpenStreetMap's right of the way's direction; the frozen file is the
  same.
- **Signals.** One junction record per vertex where three or more paved
  segment ends meet and a signal lies on it or within the simulation's
  junction distance; a signal moved there is inferred, one with no such
  vertex is left out. Each record says which (`tier`, `moved`; the loader
  reads neither). Sydney: 1,016 signal nodes, 15 on a vertex, 897 moved
  (median 12.6 m), 104 left out. Seven of the 411 records mark no node of
  the plan: each is where a ramp or slip lane joins a street, which the
  plan draws as a mouth and not as a junction
  (`eo-structures/tests/sydney_contract.rs` lists them).
- **Dual roads and roundabouts.** A footway is held back to the other
  carriageway of a dual road (a one-way way of the same name running the
  other way) and left out on the inside of a roundabout. On San
  Francisco's data the dual-road rule moves footway presence by side from
  97.95 % to 97.71 % of all the frozen file's segments: the frozen file
  more often keeps that footway. It was not tuned.
- **Footways stop at buildings.** A footway is no wider than the ground
  between the kerb and the nearest building outline of the city file,
  sampled along each segment (`--no-footprint-clamp` leaves the table
  width).
- **Angled parking** has no depth in the table and gets no band; a
  one-way way whose `cycleway` tag names no side gets none either. Both are
  counted.

Measured against the frozen file (the builder on San Francisco's city
file read as OpenStreetMap alone, without the city's street survey, which
Sydney has nothing like): 90,539 of its 90,541 edges are built; 87 % of its
segments have a built segment on the same edge with both ends within 1 m
(95 % within 3 m). Over its 40,453 vehicle-class segments: class, name,
separation and maxspeed tag 100 %, one-way 98.9 %, footway presence by side
95 %, cycle presence 96 %, parking presence 61 % (the frozen file took
parking from the city's census), lane count 66 % (86 % on the street
classes; 21 % on service ways, the shared-lane difference above), and
**kerb-to-kerb width exactly equal on 29 %**, footway widths on 34 % (3 %
on the street classes: the frozen widths are not the table's). Through the
engine's loader and `build_plan` the built file gives 43,870 paved
stretches, 14,864 nodes and 1,642 signalised nodes against the frozen
file's 38,824, 10,521 and 1,073. The scorer has no pass mark and nothing
was tuned to these numbers; they say how far an OpenStreetMap-only
contract is from a surveyed one. The loader check loads and plans; it
draws nothing, and none of this says how a built street looks.

The title, the Start tile, the HUD objective and the pause map's plate name
the city (`eo_data::city::display_name`). The title's credit line starts
with the city's own map-data credit (`eo_data::CityId::map_credit`): San
Francisco's is the line it always was (OpenStreetMap contributors and
DataSF), Sydney's names the sources its NOTICE files require, and a city
this build holds no credit for shows the OpenStreetMap attribution alone.
The avatars, walks and sounds follow on every city
(`eo_ui::screens::SHARED_CREDIT`). A bench report and a shot manifest name
the city too (see [Bench](#bench)).

**Modes on a city without a pack.** A mode whose content is San
Francisco's does not run on another city with San Francisco's poses or
names. It says one line and ends, or stops with an error that names the city
and the pack. San Francisco has every pack: none of this changes what it
runs, writes or prints.

| Asked for | On a city without the pack |
| --- | --- |
| `--cc0-shots`, `--clutter-shots`, `--sky-shots`, `--structures-shots`, `--light-shots`, `--dusk-strip`, `--so-shots`, `--gs-shots`, `--far-shots`, `--hlod-shots`, `--scene-cards`, `--capture-props2` (`NamedPlaces`) | One line, `<switch>: city <id> has none of these cards (their poses are San Francisco's named places); none written`, before the world is loaded; exit 0; no file. `--shots FILE.json`, `--clip` and `EO_CAPTURE_POSES` carry their own poses and run |
| `--capture` (`NamedPlaces`) | The frames of the city's own bench paths are written. The fixed landmark, water, kit-street, facade, street, prop and finish views are not, with the same one line |
| `--segments` naming only paths the city does not have | An error naming the city, the names asked for and the names it has (exit 1). San Francisco gets the same error for a name it does not have |
| `--audio-render` (`NamedPlaces`) | One line, no scene rendered, exit 0. The gate is the pack, not a street's name: Sydney has a Market Street of its own |
| `--dive-site`, `--start-underwater` (`NamedPlaces`) | An error at start naming the city and the pack, in the window and in the bench |
| `--beaver-house`, `--house-*` (`HandBuiltBuildings`) | An error at start naming the city and the pack |
| `--structures`, `--tunnels` (`StreetContract`) | One line, `city: <id> has no street world: --structures and --tunnels are off`; the run goes on without them, and a server and its clients agree on none in the handshake |
| `--ui`, `--capture-ui`, `--ui-bench` (`NamedPlaces`) | The street behind the interface is seen along the road nearest the city's own spawn |
| `--bench --play`, `--connect ... --net-bench`, `eo-server predict` (no pack: the city's size) | These walk and drive the city's walk route, the steepest named street chained to 2 km through 21 intersections (`eo_player::routes::find_walk_route`). Sydney has one. A city of a few blocks, as the fixture, has none: one error names the city and says so, exit 1, before a server is started or a frame drawn. The walk of `--bench --play` (`walk_player`) is the city's tracked walk route where it has one (Sydney; "Tracked walk routes"); the drive, the client bench and `eo-server predict` keep the route found from the data |

**First boot.** Every mode of `eo-app` and `eo-server` that ends by itself
starts, runs and ends on Sydney and on the fixture city with the exit code
below, prints no panic, and says each thing the city leaves out once, at
the lengths and sizes the tests and the hand matrix ran. One mode does not
at its defaults: `--connect local --net-bench` loses the GPU device at
1920 x 1080 and 300 frames on this machine, on either city ("The local
client bench at its default length" below). Two
test files hold the rest by running the built binaries, each city in a temporary
root that holds that city's data alone:
`cargo test --release -p eo-app --test sydney_boot` (the bench, a San
Francisco path name, the play bench, the interface captures and bench, the
shot lists, the card sets, the offline audio scenes, the local client
bench; the drawing ones need a GPU) and
`cargo test --release -p eo-server --test city_boot` (the server with bots
of its own city and of another, the server and its bots with
`--structures --tunnels`, `bench`, `bandwidth`, `predict`). They
assert exit codes, files and lines, not what a frame costs or how it looks.

| Mode | Sydney | Fixture | Says |
| --- | --- | --- | --- |
| `--bench` (also `--quality low` and `hyper`, night rain, `--photo-bench`, `--capture`, `--no-external --no-cache`) | 0 | 0 | At start, once each: the packs the city lacks, where its streets come from (Sydney: its own contract file; the fixture: none, streets off), where the street standards are read. With the world, once each: no far terrain, no beach slope, no ground-green table (the fixture: no lots-and-parks file, no ground cover). Once: the named paths are skipped and the city's own run. Once: the unbuilt bridge and tunnel ways carry no traffic. Sydney, once more: the ways its contract does not draw carry none either (not with `--no-streets`) |
| `--bench --structures --tunnels` | 0 | 0 | Also, once: no street world, so both are off |
| `--bench --segments` with San Francisco's names, or a name no city has | 1 | 1 | One error naming the city and its own paths |
| `--bench --occlusion-check` | 1 | 1 | The check's own verdict, not a start failure: no visible object is left undrawn, and it fails on pixels that are not bit-equal with occlusion on and off. San Francisco's check fails on this machine too (the recorded baseline) |
| `--scene-cards` and the eleven card sets of `--bench` | 0 | 0 | One line, no file |
| `--audio-render all` | 0 | 0 | One line, no file |
| `--dive-site`, `--start-underwater`, `--beaver-house`, `--house-*` (bench or window) | 1 | 1 | One error at start naming the city and the pack; no window opens |
| `--agents-bench`, `--agents-capture`, `--people-capture`, `--people-capture --people-lineup` | 0 | 0 | The world's lines and the structure ways' line, once each |
| `--bench --play` (with or without `--no-render`) | 0 | 1 | The fixture has no walk route: one error |
| `--capture-ui all`, `--ui-bench` | 0 | 0 | The world's lines, once each |
| `--shots FILE.json` | 0 | 0 | As the bench, without the path line |
| `--connect local --net-bench`, short or small (`--frames 120`; 640 x 360 with `--frames 60` in the test and `--frames 300` by hand) | 0 | 1 | The fixture has no walk route: one error, no server started |
| `--connect local --net-bench` at its defaults (1920 x 1080, 300 frames) | 1 or 101 | 1 | Sydney, on this machine: `gpu: device lost`, then one error (1) or a wgpu panic (101); San Francisco the same. See below. The fixture ends on its missing walk route before a frame |
| `--connect local --net-capture` | 0 | 0 | The world's lines and the structure ways' line, once each |
| `eo-server` with `eo-server bots` of the same city | bots 0 | bots 0 | Every bot admitted, snapshots arrive; the server runs until stopped |
| `eo-server` with `eo-server bots` of another city | bots 1 | bots 1 | The bots say the refusal once and end; the server logs it once and stays up |
| `eo-server --structures --tunnels` with `eo-server bots`, with the same switches or without | bots 0 | bots 0 | The server, and each bot process given the switches, says once that there is no street world and both are off; every bot admitted |
| `eo-server bench`, `eo-server bandwidth` | 0 | 0 | The structure ways' line, once (each bot process prints its own start lines) |
| `eo-server predict` | 0 | 1 | The fixture has no walk route: one error |

`eo-server bots` stops when its input closes (its parent stops it that
way), so from a script give it an input that stays open
(`sleep 10 | eo-server bots ... --seconds 6`); with its input closed it
ends after a fraction of a second with a handful of snapshots.

The windows are not run by any test: `eo-app --city sydney` (the
fly-through), `--play`, `--ui` and `--connect` without a bench switch have
no frame limit and no scripted exit. Check them by hand: each should open
at the spawn on Pitt Street with the lines above printed once, the title
and the pause map should name Sydney and show its credit, walking, entering
a car and driving should work on the drawn streets (with `--no-streets`, on the plain ground), `--connect
127.0.0.1:47800` should join an `eo-server --city sydney` and be refused by
an `eo-server` of San Francisco (`Refused` in the objective chip), and
closing the window should end the process with exit code 0.

**The local client bench at its default length.** `eo-app --city sydney
--connect local --net-bench` with no size or length (1920 x 1080, 300
frames) did not end cleanly in any run on this machine: the log says
`gpu: device lost (Unknown): Unexpected error variant (driver
implementation is at fault)` and the run ends with one error line, exit 1,
or with a wgpu validation panic, exit 101. Counted runs on Sydney: 8 of 8
of this stage's build (3 panics) and 6 of 6 of the build before the stage
(2 panics). San Francisco at the same defaults lost the device too in the
one run made of it (a panic), and in 3 of 4 further San Francisco runs of
the local client bench on the two builds, whose lengths were not written
down. The same command exits 0 with `--frames 120`
at full size (2 runs) and with `--width 640 --height 360 --frames 300`
(2 runs), which is what the table's first row and the test show. The cause
is not found; no eo-render source changed in this stage, and the test and
its length are as they were. Until it is found, the stage's "ends cleanly
in every mode" holds for this mode only at the short length or small size.

**First start from an empty cache.** With `--cache` on a new folder,
`eo-app --city sydney --shots shots/sydney.json` starts, cooks what it
needs and ends with exit code 0.
One run on a machine that was doing other things (so a measurement, not a
budget result): the first frame after 1.1 s, the thirteen shots after 110 s
in all, 85 s of that the settle while the optional CC0 texture sets were
compressed. The folder then held 2,844,414,693 bytes in 1,464 files: kit
tiles 1,435 MB, the CC0 sets 629 MB and the people 358 MB (both the same
for any city), the far building layer 251 MB, kit maps 169 MB, the water
field 2 MB. The same command again took 24 s and wrote nothing. Sydney's
kit tiles, far layer and water field are under keys of their own; no San
Francisco cache entry is read or written.

**What a player still sees wrong on Sydney.** None of this is hidden by the
first boot; each item names what it waits for.

- **George Street cannot be walked on a drawn street.** Its mall from
  Martin Place to Essex Street is bare ground with scrub on it, the
  vehicle streets that cross it stand up to half a metre above that
  ground with no kerb ramp onto them, and the footways of its drawn
  stretches have holes a walker falls into ("George Street on foot").
  Waits for a width for the mall (it has no width tag, so it is not drawn
  even with `--pedestrian-streets`: the owner's decision), for the
  connector, and for the terrain and the streets to share a datum. In the seven walk views of
  `shots/sydney.json`, taken with and without `--no-streets`: the mall at
  Martin Place and Hunter Street is bare ground between the buildings,
  with shrubs and dry grass on it once the streets are on (the park-tree
  and ground-cover rules run only with a street world and take the mall
  for open ground); between Bond Street and Bridge Street the same, with a
  patch of grass where the plaza is; on the drawn stretches the footway
  and the carriageway stand on a pale bank above the ground beside them
  (0.5 m south of Martin Place, 1.4 m at the route's north end, where the
  bank falls to a lawn), buildings stand with their bases below the
  footway or on a mound above it, a tactile pad lies tilted on a broken
  corner where the mall meets the vehicle street, and a bus fills the
  3 m service way south of Martin Place. Nothing stands where the railway
  and the expressway cross above Alfred Street: the view runs through to
  the harbour.

- **No bridge, tunnel or elevated road.** The 370 bridge and tunnel ways a
  vehicle drives (the Bradfield Highway over the Harbour Bridge, the Cahill
  Expressway, the Harbour Tunnel, the Eastern and Western Distributors and
  their ramps) are not drawn and carry no traffic. The harbour between
  Dawes Point and Milsons Point is open water, and the pylon sites are bare
  ground. Streets that met those ways end there.
- **No pedestrian street by default, and no mall even with them on.**
  With pedestrian streets off (the default) George Street between Martin
  Place and Alfred Street, Martin Place and Pitt Street Mall are bare
  ground between the buildings. With `--pedestrian-streets` Martin Place
  is drawn (a flat slab strip wall to wall, its end toward the undrawn mall
  a raised edge onto the ground, and no junction where it meets Pitt,
  Castlereagh and Elizabeth Streets: the walk is held at a 47 m gap east of
  Elizabeth Street), but the George Street mall and Pitt Street Mall have
  no width tag and stay bare ground (the width is the owner's decision).
  George Street cannot be walked on a drawn surface from Martin Place to
  Circular Quay in either state; Pitt Street, one block east, can.
- **Roads the rules leave out are gone.** In the walk corridor 89 at-grade
  vehicle ways (2.3 km: driveways, car-park and loading ways, two named
  lanes, and at-grade pieces of the Cahill Expressway, the Bradfield
  Highway and the Western Distributor) have neither a street nor a ribbon.
- **Every street width is an estimate** from lane counts and California's
  table, so a kerb can stand metres from where it is. Where a carriageway
  as wide as its tags say reaches a building, the footway is held back to
  the building line or is missing, and where the estimated footway is
  narrower than the real one a band of bare ground lies between it and
  the buildings (Pitt Street near Hunter Street).
- **The street furniture is San Francisco's.** Hydrants, mailboxes, news
  boxes, cobra-head lamps and United States signal heads are placed by the
  rules written for San Francisco. There is no street tree and no sign
  plate (both come from a survey Sydney does not have), and the benches,
  bollards and bus stops of Sydney's own city file are read by nothing.
- **Surfaces fight** where two streets overlap with no junction between
  them (25 of 4,949 probes in the walk corridor, at the Conservatorium Road
  end of Bridge Street, on Shakespeare Place, on the at-grade ramps of the
  Western Distributor and at the top of George Street), and the footway
  has gaps a step wide at five places along Pitt Street.
- **Some traffic is off its lane.** On a two-way street with an odd tagged
  lane count the simulation runs one more lane than is drawn, with the
  outer lane's centre on the kerb line; four signalised junctions of the
  corridor's 35 have no controller near enough and their heads are not
  driven by the simulation; some walkers are on a carriageway
  ("The first walk" below has the counts).
- **Traffic keeps to the right**, by California's rules, under the blanket
  standards record.
- **Buildings are the generic kit on extruded outlines.** The facades are
  San Francisco's vocabulary. The Opera House is a block of its outline
  (behind `--city-landmarks`, a podium and inferred shells). A
  tower on a podium is drawn over the whole podium. Building parts,
  canopies and the museum ships are in the data and not drawn.
- **No quay wall or pier deck.** The ground slopes into the harbour as a
  sandy apron and wharf buildings stand in the water.
- **Park trees are rule-placed** (with streets on; none with
  `--no-streets`), from the land cover, not from a survey. Small plants
  of the same rule stand on the bare ground of the undrawn pedestrian
  streets.
- **The world ends on a straight line** on all four sides. Beyond the
  extent the land is bare ground with no building, and there is no far
  shore or open sea.
- **A regular field of white dots lies on the water** in views from above
  (the Dawes Point shot of the tracked list shows it). Its cause is not
  found.
- **The ground is an estimate**, not a survey, and tower heights are
  OpenStreetMap figures only.
- **The clock is an hour ahead of Sydney's civil time** on the start date,
  and the light is a table solved for San Francisco.
- **No placed sound** and no siren.

**Fix round after the final review of stage 6: the harbour bridge's
deck and arch held.** The final review found the bridge built wrong and
against the standards table: each pylon base had the transport corridor
cut out of it from the ground up, so 75 to 80 % of every tower's plan
stood over open air; the deck (42 to 50 m wide) stood on piers as wide as
one carriageway (14.6 m), and the main span's north half had no member;
its soffit was under the table's local clearance over Argyle Street
(3.27 m) and Fitzroy Street (4.18 m) across their paved width; four
buildings stood in its closed ends; and its grade (0.3657 against the
table's 0.06) was still a floor a car drove. The brief prefers a
structure left out and counted to one built wrong, and a departure from
the table waits for the owner (AGENTS.md, Stop and ask). So the landmarks
builder now writes `bridge.held` (rules file `held`: words only; the
NOTICE's WHAT IS HELD paragraph has the figures) and the engine builds
nothing a held part names (`eo_landmarks::arch_bridge::Parts::as_built`):

- **The deck is held**: no deck top, soffit, side, fill, barrier, line or
  approach pier is drawn, none is in the collision world
  (`arch_bridge::floor` gives none), and its 102 carried segments are not
  among the structures (`city_set::bridge_deck_built`,
  `CityStructures::of_process`): the structure world is the one a run
  with `--no-harbour-bridge` gave before (84 chains, 26 built, 58 held, 36
  ways levelled, 20 dead ends). Held with it: 1630.6 m of centreline, 25
  approach piers, the seven crossed streets' floors.
- **The arch is held**: no chord and no panel member is drawn (its
  members stood on the deck; its longest stretch without a member was
  394.3 m against the deck's longest mapped span, 139.7 m; its lower
  chord's depth rule is the builder's assumption).
- **The pylons are built** on their whole mapped bases: each base from
  the ground to the towers' floor on its mapped ring (no corridor: nothing
  passes through it while no deck does), so every tower stands on its
  base (`eo-landmarks` `city_bridge_sydney_process` bar 10: 76 tower
  triangles, none outside their base's ring). Near and far model: 112
  triangles each; six walls of the collision world (four towers, two
  bases); a body let go over the deck's line falls through to the floor
  under it (`eo-net` `city_bridge_sydney_process`), and nothing is within
  a metre under the deck's top in the game world (`city_decks_sydney_process`).
- The deck's lines take the file's `paintLift` (the engine's
  markingLift) in place of a typed lift; `MIN_DECK_BARRIERS` stays a
  typed rule of the held deck.
- `--no-harbour-bridge` now leaves out the pylons alone; the handshake's
  bridge bit (4) still rides (the pylons are walls).

The rebuild (`build-landmarks.py --city sydney --write`, once) changed
the landmarks file (sha256 4d8ead9d...) and its NOTICE; the structures
file's bytes are unchanged. The passages below that describe the
bridge's deck, piers, ribs or lines as built, its deck as a road, its
eight pylon walls, or the census with the bridge (91 chains, 6 on the
deck, 59 held, 19 dead ends, 28 ways unlevelled), and their matched runs
and costs, describe the build before this fix round. The bars the held
deck does not meet are still measured on its whole form
(`eo-net` `city_bridge_not_met_sydney_process`, failing as before).

**The landmark opt-in.** Sydney's harbour bridge, Opera House, viaducts
and quay edge are built by generators from its own cleared data, not
from a content pack, and behind one opt-in. The bridge's pylons are
built, its deck and arch held ("Fix round after the final review" above,
"The harbour bridge" below), and so are the viaducts ("The road decks"
below) and the Opera House ("The Opera House" below) and the quay edge
("The quay edge" below):

```sh
./target/release/eo-app --city sydney --city-landmarks        # everything of the landmark stage on
EO_CITY_LANDMARKS=1 ./target/release/eo-app --city sydney     # the same, from the environment
./target/release/eo-server --city sydney --city-landmarks     # a server for such clients
```

It is off by default because AGENTS.md lets a visual feature become a
default only after matched captures and, where it changes the look,
review under the visual gate. The matched captures exist for the bridge,
the road decks, the Opera House and the quay edge; no blind review was held and no cost table from an
idle machine exists, and the conditions are not waived for Sydney. Making it the default is
the owner's decision, after those. The first command above is everything
of the landmark stage that exists, turned on.

| Switch | Part | Today |
| --- | --- | --- |
| `--city-landmarks`, `EO_CITY_LANDMARKS=1` | The whole set, for a city that names a landmarks file and holds no landmark pack (Sydney) | the harbour bridge's pylons, the road decks, the Opera House and the quay edge |
| `--no-harbour-bridge` | The harbour bridge: its pylons (its arch, deck and approach spans are held by the landmarks file: none built) | the pylons built; the switch leaves them out (with `--no-viaducts`: the output without the opt-in) |
| `--no-viaducts` | The grade-separated road structures the street contract left out | built where the solve builds them; the switch leaves them out |
| `--no-opera-house` | The Opera House's podium and shells in place of its record's block | built (drawn only); the switch gives the block back |
| `--no-quay-edge` | The wharf decks (the quay wall is held out, none built: `quay::WALL_HELD`) | the decks built (drawn and collided); the switch leaves them out |
| `--no-landmarks`, `--no-landmarks2` | Turn the whole set off, as they turn San Francisco's off (eo-app builds and claims its landmarks under both) | as before |

How it is wired, so the next step only fills it:

- `eo_data::CityId::landmarks_file()` and `structures_file()` are `Some`
  for Sydney alone (`sydney-landmarks.json.gz`,
  `sydney-structures.json.gz`). Both files are built and tracked
  (`scripts/world-data/build-landmarks.py`;
  [public/data/sydney/README.md](../public/data/sydney/README.md),
  "Landmarks and structures"). The landmarks file's `bridge` and
  `operaHouse` are read (`eo_landmarks::city_set::load`) and the
  structures file's segments (`eo_structures::contract::load`); the
  landmarks file's `quay` is read by `eo_landmarks::quay`.
  `structures_built()` and `SYDNEY_PACKS` are unchanged, so
  `--structures` and `--tunnels` keep their Sydney behaviour and line:
  Sydney's roads are built by the landmark set's switches, never by
  `--structures`.
- `eo_landmarks::features` holds the opt-in and the four parts
  (`city_landmarks_in`, `city_feature_in`, and the process-wide forms):
  false by default, false for a city with `Pack::Landmarks` or without a
  landmarks file, false under `--no-landmarks` / `--no-landmarks2`.
  `apply_city_switches` reads a command line; eo-app (`city_flag`, for
  every mode) and eo-server call it before any thread starts.
- `LandmarkSet::build_with` and `set::claimed_records_with` go to
  `eo_landmarks::city_set` only for such a city with the opt-in on; it
  returns the bridge, the Opera House and the quay edge as one landmark
  each (none with `--no-harbour-bridge`, `--no-opera-house`,
  `--no-quay-edge`) and, while the Opera House
  is built, its record as the one claimed record
  (`city_set::claimed_records`; eo-app claims under `--landmarks` and
  `--landmarks2` as for San Francisco). `eo_net::game::landmark_decks` goes to
  `city_landmark_decks`, which returns the bridge's eight pylon walls and
  its deck as drawn (a floor and its solids), and one part per drawn
  pier of the quay edge (`city_set::quay_parts`; no wall part: the wall
  is held).
- The handshake's structures byte carries three new bits (harbour bridge
  4, viaducts 8, quay edge 16; `eo_net::proto::world_structures_code`).
  `structures_code`, `structures_switches` and their strings are as they
  were, and a world without the set carries none of the new bits. A
  mismatch is refused as other structures are, and the refusal adds a
  second clause naming both sides' landmark switches
  (`proto::structures_refusal`). The bits follow the switches, so a client
  with `--city-landmarks` and a server without it refuse each other: with
  the bridge or the viaducts on their collision worlds and traffic
  differ (with the quay edge on, its pier decks). The Opera House has no bit: it is drawn by each client
  and changes neither collision nor traffic.
- One line at start whenever the opt-in is asked for, by the switch or by
  the environment: `city: sydney landmark set on (--city-landmarks): the
  harbour bridge on, the viaducts on, the Opera House on, the quay edge
  on (its pier decks; its wall held out); all four are built`, the last
  clause counting the parts that are on (`three of the four are built`,
  ..., `none of the four is built`); under `--no-landmarks` or
  `--no-landmarks2` that it is asked for and off; on San Francisco or a
  city without such a file `city: sf has no landmark set of its own data:
  --city-landmarks has no effect`. The part switches alone say nothing.

```sh
cargo test --release -p eo-data --test city_landmark_files                                              # the two file names, on three cities
cargo test --release -p eo-landmarks --test city_landmarks --test city_landmarks_sydney_process          # off by default; nothing with the pack; no bridge on a ground that is not the file's
cargo test --release -p eo-net --test city_landmark_bits --test city_landmark_bits_sydney_process        # the old codes and words; the new bits; the refusal's words; the eight pylon walls and the deck part
cargo test --release -p eo-server --test city_landmarks_line --test city_landmarks_handshake             # the one line; a Sydney server with the opt-in holds its decks and levels and refuses a client without
cargo test --release -p eo-app --test city_landmarks_line                                                # the one line, by the switch and by the environment
cargo test --release -p eo-landmarks --test city_opera_house_sydney_process                              # the Opera House: switches, claim, 90 rings accounted, plans, heights, rebuild
cargo test --release -p eo-app --test city_opera_house_walk_sydney_process                               # its record still stops a walker, opt-in off and on
cargo test --release -p eo-landmarks --test city_quay_sydney_process                                     # the quay edge: switches, pieces and piers accounted, feet, crests, plans, rebuild
cargo test --release -p eo-net --test city_quay_sydney_process                                           # its collision parts, the quay bit, rays on the pier tops, piers listed unreachable
cargo test --release -p eo-app --test city_quay_walk_sydney_process                                      # FAILS today: a walk along the quay edge (bars NOT MET)
cargo test --release -p eo-app --test city_landmarks_acceptance_sydney_process                           # stage 6's pins with every part on: 10,773 buildings drawn, decks built, census, 36 levelled ways, bits 4|8|16
```

What was checked when the seam went in (2026-11-26, one machine, not
idle; scratch under `bench-out/sydney-landmarks/s1/`). The proof that the
opt-in changes nothing is structural: the set behind it is empty by
construction and held so by tests. The runs agree with it:

- `--city sydney --bench --capture` on one copy of the cache, the build
  before the seam once and this build twice without the opt-in and three
  times with it (twice by the switch, once by the environment): the
  report's `loaded` block is equal in all six (13,650 static objects,
  2,725,257 triangles, 10,774 buildings, 957 terrain tiles, 1,918 road
  objects), as are 923 kit tiles, 3,378 props tiles planned, the far-level
  key `0b66d6252f2d9c9b` and `structures.built: false`. Of 569 fields of
  the report's world blocks 484 are equal in all six; 83 are streaming
  counts and timings that already differ between the three runs without
  the opt-in; the other two are a count-emulation peak (950 once, else
  951) and `hlod.cells_evicted` (816 without, 817 with), which reads 816
  in 8 and 817 in 9 earlier runs of the build before the seam on the same
  key, so it is not the opt-in's. No kit pack and no far-level cell
  cooked, and no file was added to the cache by this build with or
  without the opt-in.
- Both tracked shot lists, three runs each of the build before the seam,
  this build without the opt-in and this build with it, interleaved: two
  runs of one build already differ in up to 33 % of sampled pixels (the
  edges of everything, by a pixel, and the people and cars), so a picture
  cannot show equality here. Per view, the median difference between a run
  with and a run without the opt-in is above the largest difference
  between two runs of one build in 1 of 20 views of `sydney.json` and 0 of
  14 of `sydney-landmarks.json`, by 0.15 points (9.36 % against 9.21 %);
  the build before the seam against this build without the opt-in, two
  builds with no difference in what they draw, gives 2 of 20 and 1 of 14.
- San Francisco, `--bench --capture` on a copy of its cache: the build
  before the seam, then this build with `--city-landmarks`, then without
  it. The `loaded` block (202,990 static objects), the far-level key
  `3474eb86557faa35`, the kit's tile, building and palette counts and the
  far level's cells are equal in all three; nothing cooked and no file of
  the cache copy changed; the opt-in run says its one no-effect line.
- Frame time: the opt-in adds no object and no pass. GPU frame medians of
  the six Sydney runs are in `frame-times.txt` there; they are single runs
  on a machine with a 1-minute load of 2.8 to 12.1, so they are not budget
  results, and one run without the opt-in failed the budget check under
  that load. Sydney's frame time is still not shown under 10 ms.


**The landmark and structure data.** The two files the opt-in reads
are built and tracked. The landmarks file's `bridge` is read ("The
harbour bridge" below); the rest of it and the structures file are read
by nothing yet:
`public/data/sydney/sydney-structures.json.gz` and
`sydney-landmarks.json.gz`, written with their NOTICEs by
`python3 -I scripts/world-data/build-landmarks.py --city sydney --write`
([public/data/sydney/README.md](../public/data/sydney/README.md),
"Landmarks and structures", has the rules, the counts and what is wrong
in them). No engine source changed for them and no cache key of either
city moved.

*The engine gate.* Before the files were written, the structures census
(`cargo run --release -p eo-structures --example census`) was run in
scratch on the builder's segments, with an uncommitted edit that loaded
them onto Sydney's at-grade contract (`eo_structures::contract::load`,
then `StreetCity::load_gz` of the structures file and its segments
appended) and an uncommitted landmark deck in
`eo-structures/src/landmark.rs` fed the builder's deck table. Both edits
were reverted; San Francisco's census was byte-identical before and
after. The record is `gate` of
`scripts/world-data/eo_citydata/landmark-rules.json`, printed in the
structures NOTICE; scratch is under `bench-out/sydney-landmarks/s2/gate/`
(`DECISIONS.txt`, the census outputs, the reverted edits as a diff). What
it settled for the steps that build:

- **The loader works as it is.** A structures file in the contract's
  layout loads with `StreetCity::load_gz`; all 683 segments join a road of
  the city file (none unjoined, none degenerate). Segment ids are
  `sydney-structure-<n>`, apart from the contract's.
- **What the engine builds of it** (one run, with the bridge as a
  landmark deck): 91 chains, 48 built (7.48 km), 6 landmark decks
  (5.43 km), 37 held (5.34 km: end too low for clearance 16, grade 15,
  unknown crossing 5, no bent room 1). The Cahill Expressway viaduct and
  ramps: 8 chains built (1.52 km), 3 held (0.56 km). The Western
  Distributor: 20 built (4.59 km), 11 held (3.17 km). Street bridges: 9
  built, 9 held. A held chain stays unbuilt and unlevelled; nothing is
  rescued.
- **The at-grade pieces** of the street contract's `structure-only` rule
  (30 kept) are separated segments whose road is neither bridge nor
  tunnel: `chains.rs` `level_of` makes each a deck on layer 1 that
  follows the ground and is held at a paved end.
- **The harbour bridge can be a landmark chain.** `landmark.rs` `specs`
  is the seam: a spec with the carried ways, a chainage along the deck
  table's centreline and the table's top turned all 28 carried
  carriageways into landmark chains (collision, no mesh of their own) and
  let five more neighbouring chains build. It needs a `LandmarkDeck`
  variant and a spec for a city without the pack; neither file is hashed
  into a San Francisco cache key. Their segments are in the structures
  file for that, and **must never be solved as ordinary decks**: without
  the spec the engine built two of their chains on bents and held four
  for want of a navigation clearance.
- **No traffic on the bridge deck.** The deck table's steepest grade is
  0.3657 against the table's 0.06 at most (`bridge.deck.overTheGradeLimit`
  in the landmarks file), so no way the bridge carries is to get a level
  from `StructureWorld::way_levels`, and the deck's ends are closed by
  the barrier. The cause is the estimated ground: a drawn street is
  crossed 27.6 m from a touch-down.
- **The deck's `surfaceStrip` stretches are not on the ground.** They are
  the 193 m at the two ends where the deck top is less than one deck
  depth above ground + road lift, so the data has no soffit and no pier
  there (4 piers dropped). Measured on the tracked file, the deck top is
  up to 4.08 m (south, mean 2.06 m) and 4.93 m (north, mean 2.34 m) above
  ground + lift inside them. The landmarks NOTICE and the rules table
  call this "the deck lies on the ground as a strip"; that wording is
  wrong and is corrected only by the builder at the next rebuild of the
  two files. Required of the bridge generator: fill or a closed side
  under the deck over these stretches, or the deck left out there and
  the length logged and counted; and a test that no deck surface of a
  strip stretch is drawn with open air under it.
- **A clearance floor under the Circular Quay station** cannot be asked
  of the solver today: its floors are the ground, the drawn streets and
  the lower chains, and the list is closed inside `solve::build`. One
  more list of obstacles, empty for a city with none, would not move San
  Francisco's census; that edit is in `eo-structures/src/solve.rs`. The
  landmarks file hands the record over as `stationFloor`.
- **Dead ends.** A kept way's end whose continuation is left out (22
  ends) is closed by the deck's barrier, and the simulation ends the lane
  there as it ends one where a drawn street meets an undrawn way today: a
  way without a level carries no lane (`without_unbuilt_structures`).
- **Tunnels stay out** (162 ways, 23.777 km), by the builder's rule.

*What the generators get, and what they do not.* The bridge's outlines,
axis, four tower prisms and two corridor-cut bases, 46 carried ways with
widths, a deck top of four rows, two chords of three points each, three
panel members and 25 approach piers; the Opera House podium top and 86
rings with a base and a rise (4 left out); one shore run with a crest and
a foot at each sample and 14 piers, 5 with a deck height; the station
floor. Every height that is not an OpenStreetMap tag is INFERRED on the
estimated ground. Not in the data, because no cleared source has it: a
deck level, the arch's real crown and chord depths, a panel count, any
bracing, a pylon's taper, a shell's profile or ridge height, a wharf's
deck level. The data README names the public source that would give each;
none is cleared.

*What was run when the data went in* (2026-11-26, one machine, not idle;
scratch under `bench-out/sydney-landmarks/s2/`). Nothing reads the
files, so equality with and without the opt-in is structural (the set
behind the opt-in is empty, and no code opens either file); the runs
agree with it and are no proof of it:

- `--city sydney --bench --capture`, twice without the opt-in and twice
  with it, interleaved, on step 1's copy of the cache: the report's
  `loaded` block and the pinned fields are those of the reference in all
  four (13,650 static objects, 2,725,257 triangles, 10,774 buildings, 957
  terrain tiles, 1,918 road objects, 923 kit tiles, 3,378 props tiles
  planned, far-level key `0b66d6252f2d9c9b`, `structures.built: false`);
  nothing cooked and no file of the cache copy changed. The opt-in says
  its line, which still ends "none of them builds anything yet".
- Both tracked shot lists, three runs each without and with the opt-in,
  interleaved. Two runs of one setting differ in up to 34 % of sampled
  pixels (people, cars and edges), so a picture cannot show equality.
  Per view, the median difference across the two settings is above the
  largest difference within one in 0 of 20 views of `sydney.json` and in
  2 of 14 of `sydney-landmarks.json` (the Opera House forecourt, 6.56 %
  against 6.56 %, with one pair of runs across the settings pixel-equal;
  Alfred Street, 8.59 % against 8.37 %). The pictures are the stage 5
  city: no bridge between the two points, the Opera House a
  five-storey block with office windows on bare ground, no viaduct over
  Alfred Street and no street drawn under it in that view, a sand shore
  with no quay wall, and bare ground past the extent. No visual-quality
  claim is made; the visual gate's verdict is REJECT.
- San Francisco, `--bench --capture` on step 1's copy of its cache,
  without and with `--city-landmarks`: the `loaded` block (202,990 static
  objects), the far-level key `3474eb86557faa35`, the kit's tile, building
  and palette counts, the far level's cells and the structures block are
  those of the build before the seam; nothing cooked, no file of the
  cache copy changed, and the opt-in run says its one no-effect line.
- Frame time: nothing is drawn, so nothing is added. The four Sydney
  runs' GPU frame medians per path are in `frame-times.txt` there (single
  runs under a 1-minute load of 2.0 to 2.9: not budget results; the
  second pair failed the budget check on `elevated_sweep`, 10.46 and
  10.48 ms, without and with the opt-in alike). Sydney's frame time is
  still not shown under 10 ms.

```sh
python3 -I -m unittest discover -s scripts/world-data/tests -p test_landmarks.py   # 42 tests: the rules, the partition, the two tracked files
cargo test --release -p eo-data --test sydney_landmark_samples                     # the builder's ground samples through the engine's sampler
python3 -I scripts/verify/verify-city-data.py --city sydney                        # nine NOTICEs
```

**The harbour bridge.** With `--city-landmarks` Sydney's harbour bridge
stands where its data puts it, as one landmark with a near and a far
model and with its pylons as walls of the collision world.
`--no-harbour-bridge` (and no opt-in, `--no-landmarks`, `--no-landmarks2`)
gives the previous output where the viaducts are off too. **Its deck is
a floor of the collision world, walked and driven, and carries no
traffic of the simulation** ("The road decks" below): a player is
stopped by its piers, fill, sides and barriers and stands on its top.
The four bars below that it does not meet are still not met, with the
deck now collided. No visual-quality claim is made for it; the visual
gate's verdict is REJECT.

It is built by `eo_landmarks::arch_bridge` from the `bridge` of
`public/data/sydney/sydney-landmarks.json.gz` and nothing else
(`eo_landmarks::city_set::load`). The file's heights are metres above the
elevation grid's datum; the reader turns them into the game's y from the
file's own 434 ground samples (-0.55 m on Sydney's grid) and refuses any
ground on which those samples disagree by more than a centimetre, so the
bridge cannot be built on another grid or in a process whose city is not
Sydney. Every level, width and position of the bridge is the file's or
the table's. **Five rules are typed** in `city_set.rs` and
`arch_bridge.rs`, figures of the generator's author from no source, each
a named constant: a centimetre as the tolerance on the file's ground
samples (`CM_A_METRE`) and on its plan figures (`CM`), the lines two
centimetres over the deck (`PAINT_LIFT`), the far model's sections ten
lanes apart (`FAR_STEPS`), no barrier on a section narrower than four
barrier widths (`MIN_DECK_BARRIERS`). `tests/city_bridge_source.rs` holds
the two files to them: no float literal, no integer but 0, 1, 2, 3
outside a constant the test lists, every constant listed. It reads
tokens, so it cannot see a ratio written in an expression (the ribs'
inset of a barrier width and one and a half member widths is one); it is
not a proof that nothing else is typed. **Five colours are typed** too
(`arch_bridge.rs` `colours`): neutral greys for steel, asphalt, concrete,
stone and paint, from no source.

| Part | Rule | From |
| --- | --- | --- |
| Deck plan | Cross-sections along the centreline at every mapped vertex, table row, pier and ring vertex, and one lane (3.66 m, table) apart: 577. Each is as wide as the outline holding its middle (the main span's or an approach's ring, to the nearest crossing either side), as wide as the pylon base's corridor between the outlines, and where no outline holds it (about the last 130 m in the north and the first few metres in the south) as wide as the carriageways it crosses plus a barrier each side | file: `outlines`, `pylons.bases[].corridor`, `carried` |
| Deck top, depth | The file's four-row table, straight between rows; 5.587 m deep | file: `deck.stations`, `deck.top`, `deck.depth` (INFERRED there) |
| Closed stretches | 196.6 m of the deck has no soffit and its sides and ends go down to the ground less the road lift: the file's two `surfaceStrip` stretches (193.0 m, where the deck top is in the air, up to 4.9 m) and 3.7 m more where a soffit would be under the ground at an edge | file; the elevation grid |
| Barrier | 0.61 m by 1.067 m on both edges; none across a step of the edge, none where a carriageway leaves the deck through its edge | file: `deck.barrier` (table) |
| Lines | An edge line each side and a broken line between lanes of each of the 28 carriageways, where the line lies on the drawn deck, 2 cm over it | file: `carried[].lanes`, `width`; table line width and broken-line pattern |
| Piers | 25 walls, one at each `approachPiers` entry, as wide as the profile way whose mapped vertex it is (14.64 m), one barrier width thick, from the ground to the soffit | file; INFERRED width rule (the file gives a point, not a pier) |
| Towers | 4 prisms on their part rings, from pylon ground + `min_height` to + `height` | file (OpenStreetMap tags on INFERRED ground) |
| Bases | 4 prisms on the two bases' corridor-cut rings, down to the ground under their corners where that is lower than the file's bottom | file |
| Ribs | Two, 23.33 m either side of the axis (inside the main span outline's narrower side by two and a half barrier widths), each a top and a lower chord: the parabola through the file's three points, in one-lane segments. One member at each of the file's 3 panel points a rib. All strips 0.61 m square. **No bracing, no web between the chords** | file: `arch` |
| Far model | The same with sections ten lanes apart, no barrier, no line: 2,684 triangles against 25,284 | |
| Collision | The 4 towers and 4 base pieces as walls, and the deck as drawn: its top as a floor; its barriers, sides, soffit, closed fill and piers as solids (`eo_net::game::city_landmark_decks`, from `arch_bridge::guards` and `arch_bridge::floor`), on a server and every client alike, under bit 4 of the handshake. They follow `--no-landmark-access` in the modes that have it, as San Francisco's decks do | |

The bars, each held by a test in a Sydney process with its denominator
printed (`eo-landmarks/tests/city_bridge_sydney_process.rs`,
`eo-net/tests/city_bridge_sydney_process.rs`). **Four bars are NOT MET.**
They are held, as written, by a test that fails today and is meant to
(`eo-net/tests/city_bridge_not_met_sydney_process.rs`, in "Known failing
tests"); it goes green when the landmarks file or the generator is
changed so that the bridge meets them.

| Bar | Found | Met |
| --- | --- | --- |
| Tower footprints equal their part rings of the city file | 4 of 4; 6 pylon parts accounted (4 towers, 2 bases in 4 pieces) | Yes |
| The main span's deck is its outline | 27,620.7 of 27,632.5 m2 (0.043 % short), no corner outside it; tolerance 1 % | Yes |
| The arch is its mirror image about the axis | 14,688 vertices, none unmatched within a millimetre (true by construction: the ribs are placed either side of the axis) | Yes |
| Nothing within the table's clearance (5.029 m) over any carried way's centreline | 6,006 samples on the deck (carriageway 3,133, rail 1,499, footway 852, cycleway 522), 251 inside a pylon outline, 2,379 between the pylons: none obstructed. 488 samples are off the drawn deck (471 of rail, north of the outlines) | Yes |
| **The same over the carried ways' whole width** | 109,663 samples 0.3 m apart across: carriageway 90,386 and rail 8,664, none obstructed; **footway 260 of 6,607 and cycleway 134 of 4,006 obstructed**: footways 1579152742, 142518149, 173190540 and cycleway 142518156 reach under the deck's edge barrier over their outer 0.26 to 0.52 m (378 samples), and footway 142518149 and cycleway 142518156 touch a rib at their very edge (16 samples) | **No** |
| **The soffit clears every drawn carriageway under it by the file's clearance (4.572 m), over the street's paved width** | 496 spans with a soffit sampled 0.5 m apart, 8,188 samples on a drawn carriageway (the engine's street surface). **Argyle Street: 550 of 1,588 under the clearance, the lowest 3.27 m** (station 25, soffit 40.20 m over the street at 36.93 m). **Fitzroy Street: 496 of 1,422, the lowest 4.18 m** (station 1,425). Cumberland Street, George Street (two crossings), Hickson Road and Olympic Drive clear (11.3 m and more). The file's profile gives the clearance where a street's centreline crosses the deck's centreline and nowhere else; the deck is 43 to 72 m wide and both ends are ramps, so most of each street's width passes under lower stations | **No** |
| No drawn carriageway is buried in the closed fill | 80 closed spans, 71 samples on a drawn carriageway: the deck top is at most 0.166 m over the street there (tolerance 0.182 m) | Yes |
| No barrier on a carriageway | 12,276 barrier corners, none within half a carriageway's width of its line | Yes |
| The towers clear the deck | They overhang the corridor in plan (the mapped rings do). Lowest tower bottom 63.20 m against deck top + clearance 52.65 m | Yes |
| Pylon bases outside the corridor in plan | 0 corners inside | Yes |
| No soffit, barrier top or pier top below the tracked ground outside the closed stretches; no soffit or pier inside them | 2,480 points, 25 piers, 80 closed spans: none | Yes |
| No open air under the deck in the closed stretches | 480 edge points, none with the side ending over 5 cm above the ground | Yes |
| **No building of the city stands in the bridge** | 10,774 buildings against 609 solids: **4 intersect** (1069460235, 1069460237, 1441556448 beside the highway in the northern closed stretch; 152762463 in The Rocks, whose top at 46.9 m is over the soffit at 41.2 m) | **No**. `eo-landmarks`'s test holds the list to these four so a change is seen; the bar itself is in the failing test |
| No pier in a building outline or on a drawn carriageway | 25 walls, none | Yes |
| Soffit above the sea over water | 760 points, lowest 41.53 m against -0.55 m | Yes |
| A second build is bit for bit the first | 2.4 MB of mesh | Yes |
| **The deck's ends meet the drawn street's surface (built without the bridge) at the touch-down point within the kerb height + 3 cm (0.182 m)** | South: -0.072 m. **North: +0.627 m** (deck 31.378 m, the street's surface 30.752 m: there is no paving at the point, so the surface is the ground carpet) | **No** at the north end |
| The same read against the nearest paved carriageway within one lane (the passing test's own reading, not the bar) | North: 0.25 m away, -0.140 m | Yes |
| A body walked at each pylon face is stopped | 35 faces of 8 parts, on a test floor at each part's mid height | Yes |
| A body walked along each carried way through a pylon outline is not stopped | 15 passages (8 of carriageways, 4 rail, 2 footway, 1 cycleway), on a test floor at the deck's level | Yes |
| With the bridge off nothing stops the same walks; the set is the default one | 35 of 35 go through; 0 landmarks, 0 walls | Yes |

The cycleway 169914141 is not among the ways the file carries, so nothing
is tested for it.

```sh
cargo test --release -p eo-landmarks --test city_bridge_source --test city_bridge_sydney_process -- --nocapture   # the typed rules; the bridge against its data
cargo test --release -p eo-net --test city_bridge_sydney_process -- --nocapture                                   # the pylon walls, the carried ways, the street at the deck's ends
cargo test --release -p eo-net --test city_bridge_not_met_sydney_process -- --nocapture                           # FAILS today: the four bars that are not met
./target/release/eo-app --city sydney --city-landmarks --shots shots/sydney-landmarks.json --out bench-out/sydney-bridge-shots
```

*What was run* (2026-11-26, one machine, not idle; scratch under
`bench-out/sydney-landmarks/s3/`). Three settings of one build,
interleaved: no opt-in ("off"), `--city-landmarks` ("on") and
`--city-landmarks --no-harbour-bridge`.

- **Exact, off and with `--no-harbour-bridge`.** `--bench --capture` on
  the unchanged copy of the cache, three runs off and one with
  `--no-harbour-bridge`, against the reference run of the build before
  the seam: the report's `loaded` block is equal in all (13,650 static
  objects, 2,725,257 triangles, 10,774 buildings, 957 terrain tiles,
  1,918 road objects), as are 923 kit tiles, 3,378 props tiles planned,
  the far-level key `0b66d6252f2d9c9b` and `structures.built: false`; the
  fields that differ are the streaming counts and timings that differ
  between runs of one setting. No file of that cache copy changed over
  3 off and 1 no-bridge bench runs and 12 shot runs.
- **On.** 13,710 static objects (+60) and 2,753,225 triangles (+27,968).
  The far-level key is `b424fb0a2a097630`: the landmark's four materials
  enter the material table the key hashes, so the far level cooks again
  under it, 638 cells, 253 MB, once; the cells hold the same buildings
  (the bridge takes no record). **No kit pack cooked** in any bench or
  tracked-list run with the bridge on; 38 near kit tiles cooked under the
  unchanged kit key during scratch close-up poses at places no tracked
  view visits.
- **Pictures**, both tracked lists, three runs a setting, compared per
  view as before (`bench-out/city-seam/imgmatrix.py`: a view is flagged
  when the median difference across two settings is above the largest
  within one). Two runs of one setting differ in up to 36 % of sampled
  pixels (people, cars, edges), so a picture cannot show equality.
  Off against `--no-harbour-bridge`: 0 of 14 views of
  `sydney-landmarks.json` and 1 of 20 of `sydney.json` flagged (the quay
  walk, 6.70 % against 6.66 %). The build before the seam against off: 0
  of 20 and 1 of 14 (the overview, 15.55 % against 11.50 %; the same view
  is not flagged off against `--no-harbour-bridge`, and its reference
  runs are four hours older). Off against on: flagged in 5 of 14 (the
  forecourt toward the bridge 6.1 % against 3.7 %, Milsons Point 38.0 %
  against 9.3 %, the pose under the deck 99.9 %, George Street under the
  approach 12.8 % against 11.0 %, the harbour view by mean difference)
  and 5 of 20 (Dawes Point at eye level 99.8 %, its aerial by mean
  difference, and Hyde Park, Alfred Street by day and by night within a
  point of the spread). The quay views that see the bridge far off (21,
  22, 24) are not flagged: its members are about a pixel wide there.
- **San Francisco**, `--bench --capture` on the copy of its cache, with
  and without `--city-landmarks`: the `loaded` block (202,990 static
  objects), the far-level key `3474eb86557faa35`, the kit's tile,
  building and palette counts, the far level's cells and the structures
  block are those of the build before the seam; nothing cooked, no file
  of the cache copy changed, and the opt-in run says its one no-effect
  line. Both source hashes (`b81034a4dd00c73d`, `cb57b4f9fca06c91`) and
  the 24 self-hashed files are unchanged.

*Frame time.* GPU frame, cull begin to post end, milliseconds, per Sydney
bench path: the median of three runs' medians, off and on, interleaved
(off, on, off, on, off, on), `--bench --check-max --capture`. **The
machine was not idle (1-minute load 2.1 to 3.5), so these are single
measurements under load, not frame-budget results.** Every run's
`--check-max` failed, off and on alike, as Sydney's did before; the
budget check passed in 2 of 3 runs off and 1 of 3 on. The differences
are inside the spread of the off runs.

| Path | Off (three medians) | On (three medians) | Median on - off | Largest p95 / max, off | on |
| --- | --- | --- | --- | --- | --- |
| `street_walk` | 7.19, 7.18, 7.81 | 7.63, 7.17, 7.65 | +0.43 | 8.9 / 10.0 | 8.8 / 9.8 |
| `route_walk` | 6.82, 6.80, 7.36 | 7.37, 6.85, 7.27 | +0.44 | 8.3 / 8.7 | 8.6 / 9.1 |
| `elevated_sweep` | 7.29, 7.54, 7.98 | 8.01, 7.31, 7.83 | +0.29 | 9.4 / 10.6 | 9.5 / 11.1 |
| `night_street_walk` | 8.17, 9.14, 9.00 | 9.00, 8.64, 8.78 | -0.23 | 11.1 / 12.9 | 10.8 / 12.5 |
| `night_route_walk` | 7.71, 8.28, 8.17 | 8.23, 8.75, 7.93 | +0.06 | 10.1 / 11.1 | 10.0 / 11.2 |
| `extent_overview` | 5.08, 5.45, 5.38 | 5.52, 5.43, 5.28 | +0.05 | 5.6 / 9.1 | 5.8 / 6.1 |
| `shore_walk` | 7.45, 8.06, 7.94 | 8.25, 8.10, 7.84 | +0.16 | 8.8 / 10.0 | 9.1 / 9.9 |
| `rain_street_walk` | 8.78, 9.48, 9.35 | 9.35, 9.17, 8.85 | -0.19 | 12.6 / 14.7 | 11.7 / 12.2 |
| `fog_elevated_sweep` | 12.03, 12.96, 12.49 | 13.07, 12.63, 12.31 | +0.15 | 15.9 / 16.9 | 16.2 / 17.2 |

Sydney's frame time is still not shown under 10 ms, with or without the
bridge.

*What looks wrong in the pictures with the bridge on.* Nothing here is
hidden by the opt-in being off by default.

- **The arch is four thin curves.** Each rib is two chords 0.61 m square
  with nothing between them and three members at its southern end only
  (the file's three panel points are all within 170 m of the south
  pylon). From the quay (views 21, 22, 24) the chords are about a pixel
  wide and break into dashes; from the Opera House forecourt (26) and
  the harbour (33) they read as wire, not as a steel arch. The lower
  chord rises from the shore through the deck.
- **The deck is one slab 5.6 m deep and about 50 m wide**, level from
  edge to edge, with no girders, no footway kerb, no rails and no
  cycleway surface: the rail, footway and cycleway ways lie on asphalt.
  Its top is at about 46.8 to 47.6 m, set by two streets near its ends,
  not by a deck level. From under it (08, 29) the view is a flat dark
  underside, and its shadow covers Dawes Point.
- **The ends are ramps.** The first 27.6 m in the south climbs 10 m (a
  grade of 0.37) and the last 209 m in the north falls 16 m; both are
  closed fill with vertical concrete sides, and the south end's plan is
  the approach outline's, 70 m wide at one section.
- **The deck hangs low over two streets that are drawn and driven.**
  Over Argyle Street in The Rocks the soffit is as low as 3.27 m above
  the carriageway, and over Fitzroy Street in Milsons Point 4.18 m,
  against the 4.572 m the file states for both (the bar above): a car
  and a walker on Argyle Street pass under a concrete underside about a
  storey up. No
  tracked view shows it; a review capture at eye level on Argyle Street
  did. It was to be settled before the deck was given collision and was
  not: the deck is collided now ("The road decks"), from the same file,
  and a walker under it on Argyle Street passes under a solid 3.27 m up.
  At the next build of the landmarks file the profile rule has to hold
  over the deck's width and the street's width, not at the point where
  two centrelines cross, or the spans over those streets are left out.
- **The pylons are prisms**: each tower a box from 63 m up on a base cut
  into two slabs either side of the corridor, the towers overhanging the
  cut. No taper, no arch between the towers, no stone courses.
- **Where carriageways merge their edge lines overlap** on the deck; no
  line is dropped at a merge.
- **Four buildings stand in the deck** (the bar above), and the piers
  are plain walls 14.6 m wide under a deck 40 to 50 m wide.
- The far model has no barrier and no line, and the switch between the
  two is the landmark set's distance rule, untuned for this bridge.
- View 29 (`29-bridge-deck-south`) looked at the deck's underside from
  below it in these runs; it has since been re-seated 1.7 m over the
  deck top ("The road decks").
- Everything the pictures showed wrong before is still there: the Opera
  House is a block, there is no viaduct and no quay wall.

**The road decks.** With `--city-landmarks` Sydney builds grade-separated
roads from its own structures file: the harbour bridge's deck becomes a
road a player drives and walks, and the viaducts the solve can build are
drawn, collided and carry the simulation's traffic. `--no-harbour-bridge`
and `--no-viaducts` each leave their part out; both together, or no
opt-in, give the previous output. **A deck that is solved and then reads
wrong is not built**: 27 of the 91 chains are held that way, the Cahill
Expressway over the Quay and most of the Western Distributor among them,
so 26 chains (2.79 km) are built and the bars the built decks are held
to are met (below). No visual-quality claim is made; the visual gate's
verdict is REJECT.

*How it is built.* Sydney's roads go through the code that builds San
Francisco's `--structures` roads, with one rule of their own: the
readings that hold a solved deck (below).

- `eo_structures::contract::load` appends the 683 separated segments of
  `public/data/sydney/sydney-structures.json.gz` behind the street
  contract's own: the 102 on a carriageway the bridge carries under the
  bridge's part, the 581 others under the viaducts'. The street plan
  paves no separated segment, so the street before any join is the
  contract's (a test compares the plan and every tile's mesh).
- `eo-structures/src/city_decks.rs` hands the solve the bridge's deck as
  one landmark deck (`LandmarkDeck::CityBridge`): the 28 carriageways of
  the landmarks file, the station along its centreline and its table of
  deck tops, the same `arch_bridge::deck_top` the bridge is drawn from.
  Their segments become landmark chains: collision along each carriageway
  at the deck's height, no mesh, and a chain that meets them takes the
  deck's height.
- Every host builds the roads with the joined build San Francisco uses
  (`eo_structures::build_joined`: eo-app's load, `GameWorld::load_access`
  for eo-server and a client), whatever `--structures` says and without
  tunnels. The street is built again with the decks' joins. The world's
  `structures` setting stays None, so the handshake carries these roads
  in the landmark bits and `--structures` keeps its pinned Sydney line.
- The bridge's deck as drawn is a floor of the collision world
  (`eo_landmarks::arch_bridge::floor`): its top to stand on, its edge
  barriers, sides, soffit, closed fill and piers as solids.
- **A solved deck that reads wrong is held** (`eo-structures/src/city_hold.rs`;
  a city on a structures file of its own, never San Francisco). The
  solve sets a deck over what its centreline crosses; the builder that
  kept the way never saw the solved deck, which is wider than its line.
  After the joined build every built deck is read: sampled 0.5 m apart
  along and across its roadway against the joined street's drawn
  carriageways (right when the deck top is flush with one at a join,
  within the kerb height + 3 cm, or the soffit is over it by the table's
  local clearance, 4.572 m), and 1 m apart across its roadway and both
  barriers against every building record (wrong when a footprint holds
  the sample and the ground there plus the building's height is over the
  soffit). A deck that reads wrong is held by its street segments, with
  one reason (a building in the deck, then a drawn street in the deck,
  then under a drawn street, then low over a drawn street), and the
  whole joined build is run again without it, until every built deck
  reads right: 2 rounds on Sydney, 4.2 s for the joined build in all. A
  held deck is not drawn, not collided and not levelled; the deck beside
  it ends at a barrier. **No record is excused.** The Circular Quay
  station record 51065527, which the landmarks file names as a floor
  over the street, has no floor level in a cleared source, so no
  clearance floor is asked of the solve; the Cahill Expressway chain
  through it (ways 151426020, 309183102) is held, and the records that
  stand in its solved deck are named: 408117950, 408117951, 408117952,
  408117953 and 51065527. The sampling steps and the 3 cm are INFERRED
  (reading steps and a tolerance); the clearance, the kerb height and
  the barrier's base width are the table's.
- **Traffic.** `StructureWorld::way_levels` reaches the simulation through
  the existing `with_levels` calls (eo-app's own simulation, its
  `--connect local` server, its props' signal junctions, eo-server). A
  way gets a level only where every chain that carries it is built
  (`part_held_ways`: 1 way loses its), and **no way of the bridge's own
  deck gets one**: its file says the deck is over the table's grade limit
  (0.3657 against 0.06), so the bridge carries a player's car and no
  traffic. `sim_bench` (eo-sim) builds no structures and runs the network
  without levels, with and without the opt-in alike.
- **Dead ends.** A built deck's end that meets nothing built (a way the
  builder left out, a held chain) is closed by a barrier of the table's
  height and base width across the deck (`city_ends.rs`,
  `walls::Kind::End`), drawn and collided; the simulation ends the lanes
  there as it ends them at any way without a level.
- One line says what was built: `structures: the city's own file: 91
  chains, 26 built, 6 on the landmark bridge's deck, 59 held (a building
  in the deck 11, a drawn street in the deck 5, end too low for clearance
  12, grade 14, low over a drawn street 8, no bent room 1, under a drawn
  street 3, unknown crossing 5), 27 of them solved and then held because
  the deck read wrong against the joined street or the buildings (2
  rounds of solve and reading); 36 ways levelled for traffic (0 of a
  tunnel), 28 ways of the bridge's deck given no level (over the grade
  limit), 1 ways given none because a held chain carries part of them; 19
  dead ends closed by a barrier`.
- Typed figures: none in `city_decks.rs` and `city_ends.rs`
  (`tests/city_decks_source.rs` reads their tokens: no float literal, no
  integer but none, one, a pair or three). Every deck value is the
  solve's, the table's (`section::Dims`) or the landmarks file's.
  `city_hold.rs` names its two sampling steps, its 3 cm and an index
  cell as INFERRED constants and is not in that token scan.

| What | Count |
| --- | --- |
| Segments read (the NOTICE's kept segments) | 683 of 176 ways; none unjoined, none degenerate; 102 on the bridge's deck |
| Chains gathered | 91: **26 built** (2.79 km: 24 decks and 2 open roads below), 6 on the bridge's deck (5.43 km), **59 held** (10.02 km); no tunnel |
| Held by the solve | 32: grade 14, end too low for clearance 12, unknown crossing 5, no bent room 1 (grade held 16 before; 2 of those chains are built in the second round, so 51 - 27 + 2 = 26 built) |
| **Held by the readings of the solved deck** | **27**: a building in the deck 11, a drawn street in the deck 5, under a drawn street 3, low over a drawn street 8 (the least soffit to surface 0.04 m, Cahill Expressway way 322859192; the most 4.14 m, Eastern Distributor ways 97187700, 97187701). By name: Western Distributor 6 and its onramps 3, Cahill Expressway 8, Pier Street 2, Bradfield Highway 2, and one each of the Eastern Distributor, the Harbour Tunnel's northbound approach, Darling Drive and the Bathurst Street, Fig Street and Pyrmont Bridge Road offramps (`census --joins` lists each with its ways and reason). Before this rule 51 chains were built (8.36 km) |
| Street joins (the final round) | 27 structure ends asked of the street (14 with a rise), 14 dropped; 2 legs in a junction, 11 stub ends capped, **no stub raised** (11 were, up to 7.33 m, for decks that are now held); 86 retaining walls |
| Bents | 72 on built decks, 58 columns, all off paving; 22 on approach fill |
| Dead ends closed | 19 (6 that meet nothing, 13 that meet only held chains) |
| Ways with a level | 36 of the file's 176 (27 bridge ways and 9 at-grade pieces); none of a tunnel |
| Bridge and tunnel vehicle ways of the city | 370: 27 levelled, **343 still dropped** (162 tunnels, the bridge's 28, the ways the builder left out, the ways on held chains) |

*The bars.* Each is held by a test in a Sydney process with its
denominator printed. The one that is not met is in a pin whose bar is
stated. The three width and building bars were not met by 37 lines while
every solved deck was built; the test that held them
(`city_structures_not_met_sydney_process`) passes now with its bars as
written, because the decks that failed them are held.

| Bar | Found | Met |
| --- | --- | --- |
| Segments loaded are the NOTICE's kept segments; chains built + on the bridge + held are the chains gathered; no tunnel has a level | 683; 26 + 6 + 59 = 91; 0 | Yes |
| The street before any join is the contract's own | 13,236 runs, 3,105 junctions, 959 tiles, 4.9 M vertices: equal with and without the 683 segments | Yes |
| Every built deck's paved end meets the joined street's carriageway within the kerb height + 3 cm (0.182 m), at most 0.15 m away | 13 of 13 | Yes |
| Every built deck clears every drawn carriageway under it by the table's local clearance (4.572 m), soffit to surface, over the deck's whole roadway width | 16,915 samples 0.5 m apart on a drawn carriageway under the 24 built decks: 127 flush at a join, 16,788 clear, **none over a carriageway by less** (the test's own reading, written apart from the engine's) | Yes |
| No drawn carriageway lies in a built deck's body or over its top | None of the 16,915 samples | Yes |
| No building of the city stands in a built deck, every record read (a record over another too), across the roadway and both barriers; no record excused | 10,774 buildings: no pair of a building and a built deck | Yes |
| Every deck the readings held is unbuilt, unlevelled and without a deck top; the engine's readings of its final build find nothing; the chain through the station record is held with its records named | 27 held in 2 rounds; chain 27 names 408117950, 408117951, 408117952, 408117953, 51065527 | Yes |
| Every dead end has its barrier in its tile's collision triangles; every unpaved end meets a built chain or is closed | 19 of 19 | Yes |
| A second build is the first | chains, levels, dead ends and 65,726 collision triangles in 55 tiles | Yes |
| A car driven along the bridge's carriageways 171978153 (toward Milsons Point) and 388949144 (back) stays on the deck: datum within 0.3 m of the deck top at every step, never under the ground, on its way's width, four wheels down over 95 % of steps, through both pylon outlines, to the end | 1,144 m and 1,149 m: within 0.015 m, 100 %, both outlines, both finish. **The car starts and ends on the deck**; no drive from a street onto the deck or off it is tested | Yes, as tested |
| With the landmarks off nothing is under the deck's middle but the ground | Deck top 47.2 m; the surface below, with the opt-in off, at -16.0 m; no structures, handshake byte 0 | Yes |
| A walker on a drawn street under a built viaduct stays on the street | Under the Western Distributor (chain 16, the crossing with the least centreline clearance, 4.57 m): 1,003 steps, feet within 0.012 m of the street | Yes |
| A car driven at each dead end is stopped and stays on the deck | 14 of 19 driven at from up to 30 m back, all stopped; **5 are on chains too short to drive at (1.9 to 12.5 m) and are not driven** | Yes for 14 |
| Two worlds stream the same colliders along the bridge | 1 and 4 cooking threads, 1,631 m, 40 checks | Yes |
| No lane on a bridge or tunnel way without a level, none on the bridge's deck | 13,792 lanes over the extent | Yes |
| **Every point of every lane on a level has a built deck of that level under it** | 3,800 points 2 m apart on 90 lanes of 36 ways: **4 have none**, each within 2 m of its lane's end (lanes of way 47108006 at a deck's end). Held to a regression pin of 4 (6 before way 655335985's deck was held); the bar is 0 | **No** |
| Every car on a deck lane is within 5 cm of its deck's profile; none stands longer than 2 minutes | Ten minutes of the default fleet at two places. Cahill Expressway at the Quay: **1 car drove on a deck lane, 1 placement** (18 of 1,348 lanes there are on a deck now that the Cahill chains are held). **Bradfield Highway approach: no car drove on a deck lane.** The bar is met for want of cars: these ten minutes say next to nothing about cars on decks | Met, on 1 placement |
| No lane on a level ends at a signal | 0 of 90 | Yes |
| Nothing the props place meets a deck, girder, barrier, cap or column | 4,558 items, poles and wires in 55 structure tiles: none; 15 dropped to keep clear, 96 deck luminaires on the barriers | Yes |
| A server behind the opt-in holds the decks and the levels and refuses a client without | 370 = 27 + 343; four mismatched bytes refused with both sides' switches; the same byte challenged | Yes |
| San Francisco with `--structures` is as before | The census is byte for byte the one before the step; `--structures --bench --play --no-render`, the build before stage 6 against this one: 297 joins asked, 54 dropped, 7 legs, 230 caps, 28 stubs raised, the same 17 rescued chains, 583 structure tiles, 1,307,245 / 455,151 / 47,833 triangles, the same walk; eo-structures', eo-player's, eo-props' and eo-agents' own San Francisco tests pass unedited. **Not run: a hash of collision tiles of the build before against this one** (no second build tree exists) | Yes, as run |

```sh
cargo test --release -p eo-structures --test city_structures_sydney_process --test city_decks_source -- --nocapture   # the segments, the unjoined street, the chains, the decks the readings held, paved ends, dead ends
cargo test --release -p eo-structures --test city_structures_not_met_sydney_process -- --nocapture                    # the width and building bars of the built decks, with no list of exceptions (passes since the readings hold)
cargo test --release -p eo-net --test city_decks_sydney_process -- --nocapture                                        # the bridge drives, the walker, the dead ends, two worlds, the off state
cargo test --release -p eo-agents --test city_decks_traffic_sydney_process -- --nocapture                             # lanes and cars on the built decks
cargo test --release -p eo-props --test city_decks_sydney_process -- --nocapture                                      # props against the decks
cargo test --release -p eo-server --test city_landmarks_handshake -- --nocapture                                      # the levels, the 370, the refusals
cargo run --release -p eo-structures --example census -- --joins                                                      # EO_CITY=sydney EO_CITY_LANDMARKS=1 for Sydney's, every held chain with its reason; San Francisco's is unchanged
./target/release/eo-app --city sydney --city-landmarks --shots shots/sydney-landmarks.json --out bench-out/sydney-decks-shots
```

*What was run* (2026-11-26, one machine, not idle; scratch under
`bench-out/sydney-landmarks/s4/`). Four settings of one build: no opt-in
("off"), `--city-landmarks` ("on"), `--city-landmarks --no-viaducts`
(the bridge alone) and `--city-landmarks --no-harbour-bridge` (the
viaducts alone); and the kill-switch state `--city-landmarks
--no-harbour-bridge --no-viaducts`.

- **Exact, off and with both road parts off.** `--bench --capture` on the
  unchanged copy of the cache: six runs off, one with both parts off and
  one of the build before the seam, against the reference run of that
  build: the report's `loaded` block is equal in all (13,650 static
  objects, 2,725,257 triangles, 10,774 buildings, 957 terrain tiles,
  1,918 road objects), as are 923 kit tiles, the far-level key
  `0b66d6252f2d9c9b` and `structures.built: false`; no kit pack cooked.
  `props.tiles_planned` is 3,378 in six of them and **3,374 and 3,377 in
  two off runs taken while this step's test suites ran beside them**
  (1-minute load 16 to 18): it counts the tiles planned by the end of the
  run. No file of that cache copy changed over 6 off, 1 kill-switch and 1
  old-build bench runs and 12 tracked shot runs (a scratch close-up run
  of this step added 40 kit tiles under the unchanged key at places no
  tracked view visits; they were removed again and the listing is the
  one before).
- **On.** 13,710 static objects and 2,753,225 triangles in the `loaded`
  block, the bridge's (the structures have an arena of their own: 83
  tiles, 203,553 / 68,026 / 8,356 triangles near / far / coarse, 389
  objects). `structures.built: true`, `structures.on: false`
  (`--structures` is not what built them). The street is built three
  times (39 joins asked, 15 dropped).
- **What cooks.** The joined street has its own kit tile key, so the kit
  tiles cook again into a folder of their own, once a road setting: on,
  1,394 tile files, 2.56 GB, under `0373b15fed4f7fcd`; the viaducts
  alone, 1,162 files, 2.22 GB, under `07bdca84465a796c` (the tiles the
  bench paths, the tracked views and the close-ups visit, not the whole
  city). The bridge alone asks the street for no join and cooks no kit
  tile (the unjoined key, `558d14c71975ee0a`). The far level cooks once
  a setting, 0.25 GB each: `e7b2640e73012fe5` on, `5b987611ba527f7b` the
  viaducts alone, `b424fb0a2a097630` the bridge alone (the key of the
  bridge's own runs). The ambient, props and agents caches did not grow.
  Free disk went from 56 GB to 47 GB over the step, test builds
  included.
- **The play bench.** `--bench --play --no-render`, on and off: both exit
  0 and walk the tracked George Street route alike, 899 m of its 909 m,
  held once for 5 s and carried on (a regression pin of stage 5, not an
  acceptance figure).
- **Pictures**, both tracked lists, three runs a setting, compared per
  view (`bench-out/city-seam/imgmatrix.py`: a view is flagged when the
  median difference across two settings is above the largest within
  one). Two runs of one setting differ in up to 29 % of sampled pixels,
  so a picture cannot show equality. Off against both parts off: 0 of 14
  views of `sydney-landmarks.json` and 1 of 20 of `sydney.json` flagged
  (the southern edge, 19.3 % against 13.5 %; two builds that draw the
  same flagged 2 of 20 by this test when the seam went in). Off against
  on: 8 of 14 (the deck view and George Street under the approach 99.6
  and 100 %, Milsons Point 39.7 %, Alfred Street by day and night 13.0
  and 10.7 %, and three views of the bridge from afar within a few
  points) and 9 of 20 (Dawes Point at eye level 99.8 %; **the spawn view
  98.8 % and the walk south of Martin Place 84.8 %, neither near a
  deck**: the simulation's network differs with the levelled ways, the
  cars are other cars in other places, and in the spawn view one stands
  on the camera, which looks out through its windscreen; the rest within
  a few points of the spread).
- **San Francisco**, on the copy of its cache: `--bench --capture` with
  and without `--city-landmarks`: the `loaded` block (202,990 static
  objects), the far-level key `3474eb86557faa35`, 9,529 kit tiles and the
  structures block are those of the build before the seam; nothing
  cooked, no file of the cache copy changed, and the opt-in run says its
  one no-effect line. `--structures --bench --play --no-render`, the
  build before stage 6 and this one: the same joins, tiles, triangle
  counts and walk (the table above); the two reports differ in timings
  alone. Both source hashes (`b81034a4dd00c73d`, `cb57b4f9fca06c91`) and
  the 24 self-hashed files are unchanged.

*Frame time.* The frame total of the budget (CPU pump, encode and submit
plus GPU cull begin to draw end), milliseconds, per Sydney bench path:
each setting's three run medians and the median of the three less off's,
`--bench --check-max --capture`, interleaved off, on, bridge alone,
viaducts alone, three rounds. **The machine was not idle (1-minute load
2.3 to 4.3), so these are single measurements under load, not
frame-budget results.** This is a second set: the first was taken while
this step's test suites ran (load up to 18) and is kept beside it
(`bench-*`, not used here). Every run's `--check-max` failed, all four
settings alike. The budget check passed in the first round and failed in
the other two for every setting, off included, on `elevated_sweep`'s
median (10.05 to 10.54 ms).

| Path | Off (three medians) | On | Bridge alone (`--no-viaducts`) | Viaducts alone (`--no-harbour-bridge`) | On - off | Bridge alone - off | Viaducts alone - off |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `street_walk` | 8.44, 8.87, 9.13 | 8.78, 9.29, 9.22 | 8.78, 9.13, 9.20 | 9.10, 9.32, 9.17 | +0.35 | +0.26 | +0.30 |
| `route_walk` | 8.17, 8.66, 8.52 | 8.44, 8.74, 8.80 | 8.41, 8.78, 8.82 | 8.59, 8.74, 8.81 | +0.22 | +0.26 | +0.22 |
| `elevated_sweep` | 9.65, 10.05, 10.06 | 9.86, 10.54, 10.29 | 9.62, 10.33, 10.31 | 9.94, 10.33, 10.34 | +0.24 | +0.26 | +0.28 |
| `night_street_walk` | 9.36, 10.27, 9.91 | 9.63, 10.31, 10.24 | 9.52, 10.22, 10.37 | 10.34, 10.18, 10.51 | +0.33 | +0.32 | +0.43 |
| `night_route_walk` | 9.09, 9.23, 9.32 | 9.18, 9.76, 10.05 | 9.29, 9.82, 9.78 | 9.54, 9.79, 9.54 | +0.53 | +0.54 | +0.31 |
| `extent_overview` | 6.29, 6.46, 6.58 | 6.55, 6.80, 6.86 | 6.46, 6.63, 6.78 | 6.70, 6.73, 6.62 | +0.34 | +0.17 | +0.24 |
| `shore_walk` | 8.86, 9.24, 9.22 | 9.16, 9.43, 9.54 | 9.12, 9.52, 9.45 | 9.30, 9.46, 9.44 | +0.20 | +0.23 | +0.22 |
| `rain_street_walk` | 9.70, 10.40, 10.37 | 9.90, 10.69, 10.62 | 10.34, 10.80, 10.61 | 10.23, 10.33, 10.68 | +0.24 | +0.23 | -0.04 |
| `fog_elevated_sweep` | 14.19, 14.62, 14.89 | 14.40, 15.17, 14.90 | 14.68, 15.32, 14.70 | 15.37, 15.05, 14.97 | +0.29 | +0.09 | +0.44 |

Every on setting is 0.1 to 0.5 ms over off on every path but one, and the
three on settings are not told apart by these runs. Sydney's frame time
is not shown under 10 ms, off or on; with the decks on it is further
from it. `sim_bench` was not run for this step: it builds no structures
and its network is the same with and without the opt-in.

*What looks wrong in the pictures with the decks on.* Tracked views and
six scratch close-ups (`closeups-on/`, `closeups2-on/`). Nothing here is
hidden by the opt-in being off by default.

- **On the bridge's deck (29)** the camera stands 1.7 m over a flat grey
  slab ten lanes wide with San Francisco's white lines, no car on it (it
  carries no traffic), no rail, no footway kerb; the arch is four thin
  dark lines overhead and the pylons two pale boxes far ahead; the edge
  barrier is a low grey band.
- **The bridge's south end (close-up, from 60 m in)**: the deck's lines
  stop at the brow where the ramp of the last 27.6 m (a grade of 0.37)
  falls away; the street it meets is below the brow and not in the view.
- **Under the approach at George Street (30)** the view is a flat
  concrete underside, a round column standing on the footway's edge, and
  street paving in tilted slabs and a wedge where the joined stubs meet
  the junction: the street surface there is broken.
- **Alfred Street (31, 32) shows no viaduct**: bare ground, a low wall on
  the left and a kit building. The Cahill Expressway's chain at the Quay
  is solved 2 m over the ground through the station's block (the bars),
  and the railway viaduct is not generated.
- **The Western Distributor from above (close-up)** reads as a set of
  elevated carriageways with barriers, lamps and a car, ending in a
  barrier across a deck; one deck runs along a brick block's wall with no
  gap to be seen (the bars list the buildings that stand in a deck). **From the deck 30 m before that
  dead end a dark band crosses the whole view at head height**; from
  above nothing crosses the deck there. What draws it was not found.
- Two close-ups stood inside buildings (the ground beside the Western
  Distributor is built over) and show a wall.
- **Stubs of drawn streets are raised up to 7.33 m** to meet a deck's
  end, with retaining walls; no tracked view looks at one.
- Lane lines, barriers, concrete, the deck luminaires and the dashed
  yellow centre line on two-way decks are California's; traffic keeps
  right.
- Everything the pictures showed wrong before is still there: the arch
  as four thin curves, the pylons as prisms, the Opera House as a block,
  no quay wall.

**The Opera House.** With `--city-landmarks` Sydney's Opera House is a
podium and the shell rings its data gives a rise, drawn in place of its
building record's kit block (`r9596872`) and its far box.
`--no-opera-house` (and no opt-in, `--no-landmarks`, `--no-landmarks2`)
gives the block back. **It is drawn only:** the collision world keeps
the record's prism (16 m: its 5 levels by the city's storey rule), an
invisible volume round what is drawn, so a player is stopped at the
outline at the podium's foot, walks on no podium top and passes through
the shells above 16 m. It has no handshake bit and no light. No
visual-quality claim is made for it; the visual gate's verdict is
REJECT.

It is built by `eo_landmarks::shells` from the `operaHouse` of
`public/data/sydney/sydney-landmarks.json.gz` and nothing else, lifted
into the game's y by the file's own ground samples as the bridge is:

- the podium: a prism over the record's outline, from the ground at each
  outline vertex to the file's podium top (6.99 m in the game's y: the
  Upper Podium's `level` 2 by the 3.2 m storey over the ground at the
  outline's centroid, INFERRED), capped flat;
- one shell for each of the 86 rings with a rise: walls on the ring from
  its base up to a surface by its `roof:shape` rule, the rule the builder
  wrote the rise with (landmark-rules.json `operaHouse.ringRise`): `round`
  and `circular` a half barrel on the ring's long axis (its vertices'
  principal axis) through the middle of its span, `spherical` a cap about
  its area centroid. The surface is cut by the ring's walls, so each
  shell's plan is its OpenStreetMap ring. The base (the podium top or the
  top of the tier below, by the parts' `layer` tags) is the file's;
- left out and counted, never drawn: the builder's 4 rings with no
  `roof:shape` and no height tag; a ring with a base under the podium
  top, no rise, or one earcut cannot fill (none of these today). No ring
  is glass: the file names no glass part.

**Typed in `shells.rs`**, each a named constant held by
`tests/city_bridge_source.rs` with the bridge's: `CM` (a centimetre: a
ring's earcut must fill its area to a square centimetre) and
`FAR_STEPS` (the far model's facets at most ten lanes wide; the near
ones at most one lane, the table's 'travel-lane-width-state-highway-min',
the bridge's section spacing). The two colours are typed neutral greys,
not a record of the real tiles or granite. The heights are INFERRED by
the rules file; the NOTICE names the uncleared source of the true ones
(the Conservation Management Plan and the published shell geometry).

Its bars, held by tests:

```sh
cargo test --release -p eo-landmarks --test city_opera_house_sydney_process -- --nocapture   # switches, claim, rings, plans, heights, rebuild
cargo test --release -p eo-app --test city_opera_house_walk_sydney_process -- --nocapture    # the record's prism stops a walker, opt-in off and on
cargo test --release -p eo-landmarks --test city_bridge_source                               # what is typed into shells.rs
```

- 90 rings accounted: by `roof:shape` round 42, spherical 34, circular
  10, untagged 4; drawn 86 (42, 34, 10), left out 4 (the builder's).
- Each drawn shell's top covers its ring's plan area to 2e-10 m² and no
  vertex lies off the ring by more than 3e-13 m; the podium's top covers
  the outline's 15,816.5 m² with every vertex on or in it.
- The rule's circle reproduces the file's rise within 0.5 mm (the file
  writes millimetres) on all 86: the generator and the builder agree on
  the long axis and the centre.
- No shell vertex is under the podium top; the lowest is 5.94 m over the
  ground under it. Every podium wall stands on the ground at its vertex
  (no outline vertex off the grid or above the top).
- Two builds are equal bit for bit (4.6 MB of mesh); near 39,403
  triangles (podium 169, shells 39,234), far 2,751.
- The claim: `{r9596872}` exactly while the Opera House is built,
  empty without the opt-in, with `--no-opera-house`, `--no-landmarks` or
  `--no-landmarks2`. The bridge's bytes are the same with and without
  the Opera House, and `--no-opera-house --no-harbour-bridge` is the
  set without the opt-in.
- A walker steered at the building from a point 15 m south of the
  outline is stopped 0.36 m from it, at the same point with the opt-in
  off and on; the collision world's buildings are the same 10,774.

What was run (2026-11-26, one machine, not idle; scratch under
`bench-out/sydney-landmarks/s5/`):

- `--bench --check-max --capture`. Every part on: 10,773 buildings drawn
  (one claimed), the far-level key `047599ee30fa2282` against the road
  decks' `12c02e43f1e8f395`, `hlod.set.skipped_claimed_by_landmarks` 1, 0
  kit packs cooked, the kit tiles of the joined street as before (923).
  `--no-opera-house` with the other parts on: the `loaded` block, the
  far-level key `12c02e43f1e8f395` and every field shown equal to stage
  6's road-decks run, 0 far cells baked. The Opera House alone
  (`--no-harbour-bridge --no-viaducts --no-quay-edge`): kit key and 923
  tiles as without the opt-in, 0 kit packs cooked, far-level key
  `2c17890c306fe25a` against `0b66d6252f2d9c9b`. Without the opt-in, and
  with it and all four parts off: the `loaded` block (13,650 objects,
  2,725,257 triangles, 10,774 buildings, 957 terrain tiles, 1,918 road
  objects), 923 kit tiles, `0b66d6252f2d9c9b`, 3,378 props tiles planned
  and `structures.built: false` equal to stage 5's reference, and no file
  of that cache copy changed.
- The far level cooks once per material set: about 253 MB each for the
  every-part key and the Opera-House-alone key. The district level that
  holds the record was baked again under the new key with 10,773
  buildings. **The 256 m cell that holds the record (2,-4) was not baked
  under either new key in these runs**: no bench path or pose wanted it
  (it was written under the road decks' key by an earlier run).
- Both tracked shot lists, 3 runs a side, every part on against
  `--no-opera-house`, interleaved. Per view, the median difference
  between the two settings is above the largest difference between two
  runs of one setting in 6 of 20 views of `sydney.json` and 9 of 14 of
  `sydney-landmarks.json`; the views where the building is in frame
  differ by far more than run noise (the forecourt 97 % of sampled
  pixels against at most 10 % between runs, the forecourt to the bridge
  34 % against 6 %, the harbour from the water 32 % against 10 %,
  Mrs Macquaries Road 25 % against 21 %); the rest move with the people,
  cars and far cells between runs.
- San Francisco, `--bench --capture` with and without `--city-landmarks`
  on a copy of its cache: the `loaded` block (202,990 objects), the
  far-level key `3474eb86557faa35`, 9,529 kit tiles, nothing cooked and
  no file of the copy changed; the opt-in run says its no-effect line.

What it costs: every part on against every part but the Opera House, 3
interleaved rounds, the frame total of each run's median (ms). The
machine was not idle (1-minute load 5.0 to 9.7), so these are not
budget results; both settings fail the budget check on every run, as
the road decks' runs did. Sydney's frame time is still not shown under
10 ms.

| Path | on (three medians) | `--no-opera-house` (three medians) | difference of the medians | triangles drawn, on ; off |
| --- | --- | --- | --- | --- |
| `street_walk` | 9.04, 10.80, 9.10 | 9.29, 9.23, 9.10 | -0.13 | 269,410 ; 269,974 |
| `route_walk` | 9.14, 10.01, 8.95 | 8.91, 8.89, 9.27 | +0.23 | 204,519 ; 199,849 |
| `elevated_sweep` | 10.32, 11.46, 11.57 | 10.76, 10.90, 13.10 | +0.56 | 158,224 ; 132,851 |
| `night_street_walk` | 10.50, 11.28, 12.58 | 11.02, 12.00, 12.47 | -0.72 | 270,580 ; 270,334 |
| `night_route_walk` | 11.14, 11.61, 12.49 | 11.16, 11.49, 12.13 | +0.12 | 204,519 ; 199,775 |
| `extent_overview` | 7.31, 7.97, 8.04 | 7.47, 7.38, 8.04 | +0.50 | 168,687 ; 165,936 |
| `shore_walk` | 9.59, 11.01, 11.28 | 10.23, 10.53, 11.14 | +0.48 | 213,806 ; 177,215 |
| `rain_street_walk` | 10.75, 12.59, 12.33 | 11.38, 12.38, 11.88 | +0.45 | 271,523 ; 269,956 |
| `fog_elevated_sweep` | 16.23, 17.71, 18.13 | 16.24, 16.92, 17.67 | +0.80 | 158,217 ; 132,851 |

What looks wrong in the shots (every one taken with it on):

- **The shells are not the building's.** Each is a box on its ring with
  a vaulted or domed lid (the rules: a half barrel, a cap), so the group
  reads as a heap of white vaults and domes, not as pointed sail shells;
  from the forecourt the larger shells show tall flat end walls and
  facets along their curved edges.
- **The upper tiers float.** A ring of a higher `layer` stands on the
  top of the tier below and has no underside, so it overhangs open air
  where the lower ring is narrower. From the forecourt a thin
  orange-brown strip shows between two shells in shadow; what draws it
  was not found.
- **Shells overlap** where neighbouring rings' surfaces cross, with no
  seam or ridge where they meet.
- **The 4 untagged rings are missing**, as the file leaves them out:
  two ways at the northern tip (one a group by itself) and two parts of
  one relation at the south-west end of the podium; the podium shows
  flat there.
- **The podium is a plain dark wall** at the forecourt, 5.9 m over the
  sand of the estimated ground, with no steps and no openings; the
  forecourt itself is sand.
- **The invisible prism**: a body is stopped at the outline at ground
  level and cannot climb onto the podium; the shells above 16 m are not
  solid.
- At night it is an unlit silhouette (no light), and the colours are
  typed greys.

**The quay edge.** With `--city-landmarks` Sydney's wharves at Circular
Quay and Sydney Cove are decks. **Its quay wall is held out, none of it
built** (fix round of step s6, after review; the rule `WALL_HELD` in
`quay.rs`, below). `--no-quay-edge` (and no opt-in, `--no-landmarks`,
`--no-landmarks2`) leaves the decks out. It changes the collision world (handshake bit 16) and
no traffic. No visual-quality claim is made for it; the visual gate's
verdict is REJECT.

It is built by `eo_landmarks::quay` from the `quay` of
`public/data/sydney/sydney-landmarks.json.gz` and nothing else (never
San Francisco's shore design), lifted into the game's y by the file's
own ground samples; sea level and seabed are
`eo_water::shoreline::{SEA_LEVEL_Y, SEABED_Y}`:

- the wall: **held out, none built, drawn or collided.** The pieces are
  still selected and reported: each piece of the file's shore edge (two
  consecutive `[x, z, crest, foot]` points) whose elevation-grid ground
  one grid cell (8 m) to one side is above sea level and to the other
  below it. 356 of 404 pieces are selected (2,046 m); 48 are left out
  with land on both sides. A wall on them would run from the foot (the
  file's seabed, or `SEABED_Y` where lower) to the crest (the file's
  land-cell ground, raised to the grid ground at the point where that is
  higher: 202 of 712 points, by up to 0.47 m), with a kerb lip of the
  table's 'curb-height-sf-standard' (0.152 m). **Why it is held:** the
  pieces are selected on the elevation grid, but the engine draws and
  collides the ground carpet (`StreetWorld::carpet_y`, which
  `eo_player::StreetGround` collides with). Measured on that carpet (the
  review's check, and `eo-app/tests/city_quay_walk_sydney_process.rs`
  prints it), a crest stands more than the body's 0.3 m step over the
  ground 1 m landward on 309 of the 356 pieces (up to 8.25 m), and the
  ground 1 m landward is under sea level on 139 of them: a barrier over
  the walkway with water behind it. eo-landmarks cannot read the carpet
  (no eo-street dependency, and no Cargo change in this stage), so no
  piece can be checked against it there, and the whole wall is left out
  rather than built wrong. To build it, the owner chooses (a) a terrain
  press for Sydney's shore under the opt-in, shown first to leave
  Sydney's kit key and the off state alone, or (b) a crest read from the
  drawn carpet, handed to `quay.rs` by its callers;
- the wharves: the 5 pier outlines the file gives a deck height (the
  crest of the shore they touch) as solid prisms from the seabed to that
  deck, capped flat: way 4354619 (Campbells Cove Jetty, untagged
  floating), 270803847 (floating=no), 270803849, 408117944 (No. 1
  Wharf) and 1218988652 (floating=yes). A floating pier is drawn at the
  same level as a fixed one and counted (3). Left out: the 9 piers that
  touch no shore edge (no deck height in the file); no pier line is in
  the box;
- the collision world (`city_set::quay_parts`, in
  `eo_net::game::city_landmark_decks`): one part per pier (its top a
  floor, its sides walls); no wall part. No terrain press: the ground's
  slope cell at the shore stays as it was.

**Typed in `quay.rs`**, held by `tests/city_bridge_source.rs` with the
bridge's and the Opera House's: `CM` (a pier outline's earcut must fill
its area to a square centimetre) and `WALL_HELD` (the held rule's words,
no number). The deck colour is a typed neutral grey.

Its bars, held by tests:

```sh
cargo test --release -p eo-landmarks --test city_quay_sydney_process -- --nocapture   # switches, accounting, feet, crests, extent, plans, rebuild
cargo test --release -p eo-net --test city_quay_sydney_process -- --nocapture         # collision parts, the quay bit, rays on the pier tops, piers listed unreachable
cargo test --release -p eo-app --test city_quay_walk_sydney_process -- --nocapture    # FAILS today: the walk along the quay edge (below)
```

- Accounted: 404 pieces (356 selected, all held, 0 built; 48 land on both sides); 14 piers
  (5 drawn: floating yes 3, no 1, untagged 1; 9 left out by the
  builder); 0 pier lines. The file's floating join over the 14: yes 11,
  no 1, untagged or unmatched 2.
- The wall is held: no wall or lip draw, no wall part in the collision
  world, `wall_built` 0 in the report. Of the selected pieces (on the
  grid, where a later wall would stand): every foot is below sea level
  (down to -9.33 m); no crest is under the grid ground at its point; none
  is on the extent's clip edge or has land on both sides at 1 to 8 m.
  **Only 31 of 356 selected pieces (8.7 %) have water all along 1 to 8 m
  seaward**: the rest stand in the grid's slope cell.
- Every pier deck is above sea level (0.45 to 5.85 m) and each deck's
  plan is its outline exactly; a ray down at every one of the 49
  pier-top triangles hits the floor at the deck's height.
- Listed unreachable from the land, judged on the drawn ground 0.5 m
  landward of each vertex where the pier touches the shore (the first
  ground a walker steps onto; a step onto ground under sea level counts
  as none): way 270803849 (that ground is under sea level at every one
  of its 7 touching vertices, -1.99 to -2.38 m), way 1218988652 (the
  same at all 8, -6.10 to -7.42 m) and way 408117944, No. 1 Wharf (the
  smallest step 2.62 m). Way 4354619 is within 0.11 m and way 270803847
  within 0.03 m. (Before the fix round the step was judged one grid
  cell landward, which hid the water right behind the first two.)
- With `--no-quay-edge` the other landmark decks hash the same as the
  set with the quay edge less its parts, and the quay bit is clear; the
  rest of the landmark set is the same bytes.
- **The walk test fails** (in "Known failing tests"): along the
  promenade north of the Circular Quay station (record 51065527),
  Cahill Walk (way 5026309) and the Opera House forecourt, the walker
  never sinks under the surface or enters a building (worst height step
  0.007 m), but it does not reach the end and crosses grid cells below
  sea level, with the quay edge on and with `--no-quay-edge` alike; a
  walker steered at the quay edge is not stopped (nothing is there while
  the wall is held) and ends 9.9 m past the shore line at -1.60 m. The
  test also prints why the wall is held: on the drawn ground, a crest
  would stand over the body's step (0.3 m) 1 m landward on 309 of 356
  selected pieces (up to 8.25 m), and that ground is under sea level on
  139.

**The fix round, with the wall held** (2026-11-26, one machine,
**loaded**: 1-minute load 10 to 29; scratch under
`bench-out/sydney-landmarks/s6-fix/`):

- `--bench --check-max --capture`. Every part on: the `loaded` block
  13,739 objects and 2,795,338 triangles, far-level key
  `d12be93fb4aa7d4d` (another key than the wall's, the wall's material
  being gone; its far cells baked once, about 253 MB; the wall's
  `b9e86b6d0bf8d11b` cells, this stage's scratch, deleted), 0 kit packs
  cooked, 923 kit tiles. `--no-quay-edge` with the other parts on: 13,723
  objects, 2,795,004 triangles, `047599ee30fa2282`, 0 far cells baked:
  the same as before the fix round. Without the opt-in, and with it and
  all four parts off: every reference field equal (13,650 / 2,725,257 /
  10,774 / 957 / 1,918; 923 kit tiles; `0b66d6252f2d9c9b`; 3,378 props
  tiles; `structures.built: false`), and no file of that cache copy
  changed. The start line reads `... the quay edge on (its pier decks;
  its wall held out); all four are built`.
- Both tracked shot lists, 3 runs a side, every part on against
  `--no-quay-edge`, interleaved: imgmatrix flags 3 of 20 views of
  `sydney.json` (06 the quay at eye height, cross median 4.9 % of sampled
  pixels; 10 the north edge, 13.8 %; 15 the Martin Place walk, 13.4 %,
  where runs of one setting already differ by up to 12.6 %: the two far
  from the quay are not put down to it) and 2 of 14 of
  `sydney-landmarks.json` (21 the quay towards the bridge and the Opera
  House, 7.1 % against 41 % with the wall; 22 the same at night).
- `shore_walk` at capture frames 0 and 195: no wall in front of the eye;
  the water meets the slope cell's sand and grass, and the deck of a
  wharf stands as a grey slab beside the kit blocks.
- San Francisco with and without `--city-landmarks` on a copy of its
  cache: 202,990 objects, `3474eb86557faa35`, 9,529 kit tiles, nothing
  cooked, the copy unchanged; the opt-in run says its no-effect line.

What it costs with the wall held, every part on against
`--no-quay-edge`, 3 interleaved rounds, frame total of each run's median
(ms). **Not budget results**: loaded machine, and every run of both
settings fails the budget check. The differences are inside the
run-to-run spread; the quay adds 167 near and 167 far triangles.

| Path | on (three medians) | `--no-quay-edge` (three medians) | difference of the medians |
| --- | --- | --- | --- |
| `street_walk` | 9.15, 9.82, 9.94 | 8.92, 10.02, 10.23 | -0.20 |
| `route_walk` | 8.77, 9.50, 10.04 | 8.83, 10.32, 9.64 | -0.14 |
| `elevated_sweep` | 12.09, 11.55, 11.36 | 10.35, 11.46, 11.00 | +0.55 |
| `night_street_walk` | 11.22, 11.71, 11.55 | 9.99, 11.06, 11.25 | +0.50 |
| `night_route_walk` | 9.94, 10.29, 10.87 | 9.66, 10.24, 10.23 | +0.06 |
| `extent_overview` | 6.72, 7.19, 7.10 | 7.11, 7.05, 7.10 | -0.00 |
| `shore_walk` | 9.72, 10.41, 9.96 | 9.72, 10.03, 9.92 | +0.05 |
| `rain_street_walk` | 10.73, 11.54, 11.81 | 11.01, 11.34, 11.51 | +0.20 |
| `fog_elevated_sweep` | 14.81, 16.70, 16.90 | 15.54, 16.67, 16.78 | +0.03 |

What looks wrong in the fix round's shots (with it on): the wharf decks
are flat grey slabs with no piles, fender or edge, standing on the water;
the kit blocks of the wharf buildings still stand on their outlines and
over the water; the shore has no quay at all, and the water meets the
grid's slope cell of white sand and grass a few metres out; at night the
decks are unlit.

**Before the fix round, with the wall built** (kept as the record of
why it is held). What was run (2026-11-26, one machine, **heavily loaded**: 1-minute
load 5 to 63; scratch under `bench-out/sydney-landmarks/s6/`):

- `--bench --check-max --capture`. Every part on: far-level key
  `b9e86b6d0bf8d11b`, 109 far cells baked once (about 259 MB), 0 kit
  packs cooked, 923 kit tiles. `--no-quay-edge` with the other parts on:
  the `loaded` block (13,723 objects, 2,795,004 triangles), the far-level
  key `047599ee30fa2282` and every field shown equal to stage 6's Opera
  House run, 0 far cells baked. Without the opt-in, and with it and all
  four parts off: the `loaded` block (13,650 objects, 2,725,257
  triangles, 10,774 buildings, 957 terrain tiles, 1,918 road objects),
  923 kit tiles, `0b66d6252f2d9c9b`, 3,378 props tiles planned and
  `structures.built: false` equal to stage 5's reference, and no file of
  that cache copy changed.
- `shore_walk` walks this promenade (eye 1.7 m over the grid ground, 6 m
  inland of the shore field, (115, -545) to (266, -531)). At capture
  frames 0 and 195 the eye is not inside any geometry; the wall stands in
  front of it as a dark slab above the ground, with water drawn on its
  landward side too.
- Both tracked shot lists, 3 runs a side, every part on against
  `--no-quay-edge`, interleaved: the median difference between the
  settings is above the largest difference between two runs of one
  setting in 4 of 20 views of `sydney.json` (spawn by day, Sydney Cove,
  the quay at eye height, Dawes Point at eye height) and 3 of 14 of
  `sydney-landmarks.json` (the quay towards the bridge and the Opera
  House by day, 41 % of sampled pixels against at most 7 % between runs,
  and at night; the quay looking west to the bridge).
- San Francisco, `--bench --capture` with and without `--city-landmarks`
  on a copy of its cache: 202,990 objects, far-level key
  `3474eb86557faa35`, 9,529 kit tiles, nothing cooked, no file of the
  copy changed; the opt-in run says its no-effect line.

What it cost with the wall built: every part on against `--no-quay-edge`, 3 interleaved
rounds, the frame total of each run's median (ms). **Not budget
results**: the machine was heavily loaded (the frame totals are near
twice those of the Opera House's runs on the same paths), the third
round ran 18 minutes after the second, and every run fails the budget
check. The differences are inside the run-to-run spread. The quay adds
2,303 near and 879 far triangles.

| Path | on (three medians) | `--no-quay-edge` (three medians) | difference of the medians | triangles drawn, on ; off |
| --- | --- | --- | --- | --- |
| `street_walk` | 19.42, 17.50, 10.18 | 17.01, 22.86, 9.53 | +0.49 | 269,974 ; 269,956 |
| `route_walk` | 17.29, 16.35, 10.09 | 15.85, 28.84, 9.31 | +0.50 | 204,519 ; 204,519 |
| `elevated_sweep` | 21.16, 18.84, 11.48 | 18.01, 31.92, 12.29 | +0.83 | 159,896 ; 158,229 |
| `night_street_walk` | 18.54, 18.42, 11.92 | 18.60, 32.70, 12.80 | -0.18 | 269,936 ; 279,051 |
| `night_route_walk` | 18.53, 17.98, 11.45 | 17.91, 32.14, 11.48 | +0.07 | 204,519 ; 210,418 |
| `extent_overview` | 11.75, 11.59, 7.70 | 12.02, 22.24, 8.25 | -0.44 | 169,566 ; 168,687 |
| `shore_walk` | 17.72, 16.70, 10.39 | 17.91, 32.32, 11.91 | -1.21 | 215,356 ; 214,392 |
| `rain_street_walk` | 20.48, 19.47, 12.83 | 19.73, 37.89, 14.99 | -0.26 | 270,580 ; 271,541 |
| `fog_elevated_sweep` | 28.93, 26.24, 17.22 | 29.23, 51.22, 22.45 | -2.99 | 159,993 ; 158,229 |

What looked wrong in those shots (every one taken with it on, the wall built):

- **A plain grey wall standing as a ridge.** Along most of the shore it
  rises out of the ground as a dark slab, up to several metres above the
  drawn ground beside it, with the grid's slope cell below it on both
  sides and water drawn on its landward side in places (`shore_walk`,
  the quay views). It reads as a fence, not a quay.
- **The wharves are flat grey boxes** with no piles, no fender, no
  edge; the kit blocks of the wharf buildings stand on their outlines
  and over the water beside them, as before.
- **The slope cell seaward of the wall**: in most views the water meets
  sand or grass a few metres out from the wall, not the wall.
- The lip is too thin to see; at night the wall and decks are unlit.

**Landmarks and structures: the stage as a whole.** Everything of stage
6 is behind one opt-in, off by default. The command that turns all of it
on, and the server for such clients:

```sh
./target/release/eo-app --city sydney --city-landmarks
./target/release/eo-server --city sydney --city-landmarks      # or EO_CITY_LANDMARKS=1 for either
```

`--no-harbour-bridge`, `--no-viaducts`, `--no-opera-house` and
`--no-quay-edge` take one part out each; `--no-landmarks` and
`--no-landmarks2` turn the whole set off (the start line then says it was
asked for and is off); without the opt-in the part switches do nothing;
on San Francisco and the fixture city the opt-in is a no-op with one
line. No tier sets it. **It stays off by default**: AGENTS.md's
default-on conditions are not met (no blind review under the visual
gate, no cost table from an idle machine). Making it the default is the
owner's decision. No visual-quality claim is made; the visual gate's
verdict is REJECT.

What is built, from the two tracked files (`sydney-landmarks.json.gz`,
`sydney-structures.json.gz`, by `scripts/world-data/build-landmarks.py`)
and nothing else:

- **The harbour bridge** ("The harbour bridge" above). SINCE THE FIX
  ROUND ("Fix round after the final review" above): the four towers on
  the two bases' whole mapped rings, nothing else; the rest of this item
  is the build before it. Deck, two arch
  ribs, four tower prisms on their OpenStreetMap part rings, the two
  bases cut by the transport corridor (4 pieces), 25 approach piers;
  its pylons are walls and its deck a floor of the collision world, its
  28 carried carriageways landmark chains of the structure world. **No
  traffic on it**: the file's deck is over the table's grade limit
  (0.3657 against 0.06), so its 28 ways get no level. 196.6 m of deck
  is closed to the ground (the file's two `surfaceStrip` stretches,
  193.0 m, no soffit or pier there). No hangers, bracing or lacing.
  Four bars are NOT MET (its test fails; "Known failing tests").
- **The road decks** ("The road decks" above; since the fix round the
  bridge's carried ways are left out: 84 chains, 26 built, 58 held, 20
  dead ends; the figures that follow are the build before it): of the structures file's
  91 chains 26 are built (2.79 km), 6 lie on the bridge's deck, 59 are
  held and stay unbuilt and unlevelled (32 by the solve, 27 by the
  readings of the solved deck); 36 ways carry traffic on their level;
  19 dead ends are closed by a barrier (6 meet nothing, 13 meet only held
  chains), and a lane ends there as at an extent edge. Rail is not
  generated: the Circular Quay station record (51065527) stands in for
  the railway viaduct, and the Cahill chain through it is held.
- **The Opera House** ("The Opera House" above): a podium over record
  r9596872 and 86 of its 90 `building:part` rings as shells (round 42,
  spherical 34, circular 10); the 4 untagged rings are left out. Drawn
  only: the record's 16 m prism stays in the collision world as an
  invisible volume round what is drawn.
- **The quay edge** ("The quay edge" above): the 5 wharf outlines with a
  deck height as solid decks (floors and walls of the collision world);
  9 piers with no deck height are left out; **the quay wall is held
  out**, none of it built (`quay::WALL_HELD`; 356 of 404 shore pieces
  selected for it).

Left out by rule, with counts in the log, the NOTICEs and this file:
tunnels (`tunnel-undrawn`, 162 ways, 23.777 km: `--tunnels` builds
tunnels over San Francisco's exported contract alone, so none of
Sydney's is drawn or levelled), `service-structure` (54 ways, 2.98 km),
`cut-by-extent` (2, 0.841 km), `through-a-building` (6, 0.942 km) and
`unconnected-after-pruning` (0), as the structures NOTICE counts them,
and the held chains above. Of Sydney's 370 bridge and tunnel vehicle ways 27 are
levelled with the opt-in and 343 still carry no traffic. **The map still
draws every road of the city file that is not a tunnel** (`eo-ui`
`map.rs`), built or not: 208 bridge vehicle ways, of which 55 are built
with the opt-in (27 levelled decks, 28 on the bridge's deck) and 153 are
on the map and nowhere in the world.

INFERRED rules, each a formula of
`scripts/world-data/eo_citydata/landmark-rules.json` whose constants are
OpenStreetMap tags with their element ids, measurements of the cleared
geometry, standards table ids or structural integers (held by the
builder's token test and `tests/city_bridge_source.rs`): the bridge's
deck top (lowest concave profile over ground + road lift and the drawn
streets' clearance), its arch (three-point parabolas: springings on
shore ground, crown at the `ele` tag, the pylon line at pylon ground +
`min_height`), panel points at the mapped vertices of way 171978153,
footway widths from the width tag or the table, approach piers at the
approach way's vertices; the Opera House's podium top (the Upper Podium
level tag by the city's storey rule) and ring rises (round and circular
half the cross span, spherical a cap on the circumradius); the quay's
crest and foot (land and seabed cells) and pier deck height. The public
sources that would give the true figures are named in the landmarks
NOTICE; none is cleared.

*The whole-stage proof* (step s7, 2026-11-26, one machine, **loaded**:
1-minute load 10.6 to 26.6 throughout, so no timing below is a budget
result; scratch under `bench-out/sydney-landmarks/proof/`, the chain
`proof/chain.sh`). Old is the build of stage 5 (`b24fad4c`, kept as
`s1/old-build`), new is this build:

- **Off is stage 5.** `--city sydney --bench --check-max --capture` on a
  fresh copy-on-write clone of stage 5's cache, 3 interleaved rounds of
  old and new without the opt-in, plus new with the opt-in and all four
  parts off and new with `EO_CITY_LANDMARKS=1 --no-landmarks`: the
  `loaded` block (13,650 / 2,725,257 / 10,774 / 957 / 1,918), 923 kit
  tiles, far-level key `0b66d6252f2d9c9b` and `structures.built: false`
  equal in all eight; 0 kit packs cooked, 0 far cells baked, no file of
  the clone changed. `props.tiles_planned` reads 3,378 in six and 3,377
  in two, one of them a run of the old build: it moves with streaming,
  not with this stage. No test file that existed at stage 5 changed (the
  stage added 26 test files and edited none);
  `native/shots/sydney.json`, `sydney-walk.json` and every pre-existing
  Sydney data file are byte-identical (the guard's digests). Both shot
  lists, 3 runs a side, old against new off: imgmatrix flags 2 of 20
  views of `sydney.json` (the overhead, where the harbour's water differs
  with the clock of each run and two runs of new already differ by
  14.5 %; Hyde Park, 15.5 % across against 14.9 % within) and 0 of 14 of
  `sydney-landmarks.json`; the seam's two builds with nothing changed
  gave 2 of 20 and 1 of 14.
- **On.** Both lists, 3 runs, every part on against off: 6 of 20 and 9
  of 14 views flagged (the bridge, the Opera House, the decks and the
  piers in frame). Every one of the 306 manifests of the 9 shot runs has
  `blocked_view` and `eye_inside_building` null, `settle.settled` true
  and 0 tracked files changed. What looks wrong is listed below the cost
  table.
- **Cook sizes**, measured on the clones (each a state's own key; 0 kit
  packs cooked in this step, the kit keys were cooked by steps s4 to
  s6): kit tiles 2.2 to 2.6 GiB a key (six keys on the on clone: the
  off, bridge-only, viaducts-only and both-roads streets among them);
  far level 253 MiB a key (`d12be93fb4aa7d4d` all on,
  `bafc9b36f60bf37c` without the bridge, `b39cd4c9e0f0af0c` without the
  viaducts, `c1f7750aaaeb1281` without the Opera House, each 109 or 110
  cells baked once in this step; `047599ee30fa2282` without the quay
  edge, from s6); ambient 24 MiB to 0.5 GiB, props 99 to 104 MiB, agents
  341 MiB a key.
- **San Francisco is untouched.** Before any run, the key-only check:
  both source-hash probes (`STREET_SOURCE_HASH` `b81034a4dd00c73d`,
  `KIT_SOURCE_HASH` `cb57b4f9fca06c91`), the 24 self-hashed files and the
  path guard equal the stage's reference (no tool prints the kit and
  far-level keys without loading, so the runs below were each killed at
  the first cook line; none was). Then on a fresh copy-on-write clone of
  `native/cache`, old and new interleaved: `--bench --check-max
  --capture` 3 runs a side, `--scene-cards` 2 a side, and new with
  `--city-landmarks` once. All seven bench reports: the `loaded` block
  equal (202,990 static objects, 25,100,432 triangles, 170,451
  buildings, 21,195 road objects), 9,529 kit tiles, far-level key
  `3474eb86557faa35`, `structures.built: false`, 0 packs cooked and 0
  cells baked; the fields that differ are streaming counts and timings
  that already differ between two runs of the old build. The opt-in run
  says `city: sf has no landmark set of its own data: --city-landmarks
  has no effect` once. The clone's and `native/cache`'s listings (name,
  size) are the same before and after. imgmatrix over the 6 bench runs
  flags 4 of 109 captures, each by less than the spread of runs of one
  build on another capture (the Golden Gate from the bluff, 22.1 %
  across against 21.2 % within; Fort Point; `rain_street_walk` frame 0;
  `turn_around_authored` frame 259), and over the 4 card runs 0 of 310.
  Under `--structures` the old/new equality of step s4 ("The road decks"
  above) stands; it was not run again. Every San Francisco bench run of
  both builds exits 1 under `--check-max` (the known bench gate).
- **The whole workspace** (`cargo test --release --workspace
  --no-fail-fast`, `proof/test-workspace.log`): 12 tests fail in 9
  targets. The nine of the baseline (the 8 of `main`'s and eo-props'
  `no_two_surfaces_fight_in_the_corridor`), the two stage 6 tests that
  hold bars not met (eo-net `city_bridge_not_met_sydney_process`, eo-app
  `city_quay_walk_sydney_process`), and eo-data's
  `the_fixture_contract_draws_the_ways_it_is_given`, which fails only in
  a workspace build ("Known failing tests") and passed 3 of 3 alone.
  `verify-city-data.py --city sydney` agrees on 9 NOTICEs;
  `npm run verify:asset-lock` passes.

What it costs, per Sydney bench path: the frame total (CPU pump +
encode + submit + GPU, ms), the median over 3 interleaved rounds of each
run's median, with the largest p95 and largest max of the three in
brackets. **Labelled single measurements under 1-minute load 11.8 to
26.6, not budget results.** Every run of every state, the old build's
included, exits 1 under `--check-max` and fails the budget check.
Sydney's frame time is not shown under 10 ms. The differences are of
the order of the run-to-run spread of one state (off and stage 5: up to
2.85 ms on `rain_street_walk`, 1.82 ms on `night_street_walk`).

| Path | stage 5 | off | all on | on, `--no-harbour-bridge` | on, `--no-viaducts` | on, `--no-opera-house` | on, `--no-quay-edge` | off - stage 5 | on - off |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `street_walk` | 9.21 (11.1 / 35.2) | 9.15 (14.0 / 28.3) | 9.40 (12.7 / 25.4) | 9.05 (10.7 / 25.6) | 9.14 (16.6 / 30.2) | 9.43 (14.7 / 31.7) | 9.20 (12.2 / 23.8) | -0.06 | +0.25 |
| `route_walk` | 10.81 (13.5 / 37.5) | 10.77 (14.1 / 27.4) | 11.69 (14.6 / 52.2) | 9.55 (15.5 / 21.0) | 10.07 (14.8 / 26.8) | 10.20 (14.4 / 59.1) | 9.91 (12.4 / 18.6) | -0.04 | +0.92 |
| `elevated_sweep` | 12.96 (16.9 / 38.3) | 12.70 (16.1 / 47.1) | 13.10 (18.1 / 56.2) | 12.20 (21.5 / 46.3) | 12.66 (19.5 / 40.3) | 12.13 (18.5 / 55.8) | 12.09 (16.3 / 35.5) | -0.26 | +0.39 |
| `night_street_walk` | 12.22 (17.6 / 35.5) | 12.82 (16.4 / 40.7) | 12.29 (19.0 / 152.6) | 12.13 (18.9 / 40.2) | 13.71 (17.7 / 66.1) | 12.78 (17.7 / 130.4) | 12.12 (17.1 / 35.1) | +0.60 | -0.53 |
| `night_route_walk` | 12.22 (14.0 / 27.2) | 11.94 (14.1 / 46.8) | 11.81 (18.8 / 72.4) | 11.40 (17.3 / 37.8) | 12.04 (15.4 / 32.5) | 11.40 (15.0 / 31.0) | 11.78 (14.0 / 37.2) | -0.27 | -0.13 |
| `extent_overview` | 8.50 (9.9 / 24.3) | 8.34 (9.9 / 68.4) | 8.30 (21.6 / 111.4) | 8.33 (12.6 / 61.7) | 8.43 (11.3 / 22.0) | 8.55 (9.8 / 34.2) | 7.88 (9.4 / 16.4) | -0.17 | -0.04 |
| `shore_walk` | 11.74 (14.8 / 52.6) | 11.95 (15.0 / 40.1) | 11.70 (15.9 / 37.3) | 11.35 (14.6 / 68.5) | 11.50 (16.2 / 67.1) | 10.90 (14.1 / 31.0) | 11.07 (12.9 / 32.9) | +0.21 | -0.25 |
| `rain_street_walk` | 12.50 (17.9 / 64.8) | 13.54 (17.9 / 29.5) | 12.95 (20.0 / 43.0) | 12.78 (19.7 / 91.7) | 12.96 (18.5 / 39.1) | 12.47 (16.1 / 29.6) | 12.33 (19.6 / 25.7) | +1.04 | -0.59 |
| `fog_elevated_sweep` | 19.14 (24.6 / 86.7) | 19.07 (24.5 / 72.4) | 19.59 (26.3 / 56.2) | 18.27 (23.9 / 73.5) | 17.97 (24.8 / 46.5) | 18.45 (24.6 / 51.4) | 18.39 (23.4 / 45.0) | -0.07 | +0.51 |

Each part's own cost is all on less that part off (ms): the bridge
-0.03 to +2.14, the viaducts -1.42 to +1.62, the Opera House -0.50 to
+1.49, the quay edge +0.03 to +1.78 (`proof/frame-times.txt` has every
row). Triangles drawn on `elevated_sweep`: 120,222 off, 158,396 all on
(152,124 without the bridge, 154,388 without the viaducts, 133,018
without the Opera House, 158,229 without the quay edge).

What looks wrong in the shots with everything on (run 1 of each list,
looked at; the gate's verdict stays REJECT):

- `08-dawes-point-eye`: a dark grey wedge fills the top middle of the
  view (the underside of the bridge's approach, seen from under it): it
  cuts the frame like a wall; the median difference to off is 99.8 % of
  sampled pixels.
- The bridge (`26`, `28`, `29`, `33`, `34`, `07`): the arch is two thin
  curves with no hangers, no bracing and no depth; the deck is a flat
  slab with a straight soffit; the pylons are plain boxes; on the deck
  (`29`) eight lanes of California markings and no traffic, the barrier
  a low strip.
- The Opera House (`25`, `26`, `33`, `21`): from the forecourt the
  podium is a plain grey wall in front of the shells; the shells are
  stacked grey half barrels and caps with flat cut faces; from the
  water they read as white lumps on a slab.
- The viaducts (`30`, `31`, `32`): no viaduct is in frame at Alfred
  Street or over George Street (the Cahill chains there are held); the
  ground under them is bare sand-coloured terrain.
- The quay (`06`, `20`, `21`, `22`): the wharf decks are flat grey slabs
  on the water with no piles or edge, the kit blocks of the wharf
  buildings stand over the water, the shore has no quay and meets the
  slope cell's sand; at night (`22`) everything of the stage is unlit.
- Everywhere as in stage 5: bare ground past the extent, rule-placed
  people on sand, kit facades.

**What the later stages need.** Recorded here so nothing is rediscovered.

- **Drawn streets.** Sydney's drawn-street contract is built, tracked and
  loaded (`public/data/sydney/sydney-street-city.json.gz` with its NOTICE;
  "Building a city's contract" and "The first walk" above). The
  `StreetContract` pack stays San Francisco's export. What the first walk
  left open, each with its test in "The first walk": the builder and the
  simulation disagree on the lanes of a two-way street with an odd lane
  count (the builder writes the tagged count, eo-sim rounds each direction
  up); a junction record is placed where the drawn streets meet and the
  simulation places its controller where its own lanes meet, more than
  `JUNCTION_NODE_MAX_M` apart at 4 junctions of the corridor; ribbons of
  streets that overlap with no node between them fight (a plan defect San
  Francisco has too); the footway has gaps at five corners of Pitt Street;
  the driveway-stub and inside-buildings rules take roads a player can see
  are missing. What the walk of George Street's tracked route added
  ("George Street on foot"): the drawn footways of George Street have
  three holes a walker falls into and cannot leave, at a chicane of short
  edges (way 1245722036), where way 252445027 meets 554563599, and at a
  vertex of way 83240759; the drawn surface stands 0.5 to 1.4 m above
  the estimated terrain, so every such gap is a pit and the edge of a
  drawn street is a wall to a walker on the undrawn ground beside it
  (the street profile and the terrain need one datum: a surveyed ground,
  or a terrain pressed to the streets); and the mall is crossed by drawn
  streets that have no junction with it. The props rules need Sydney's own street points
  (`streetPoints` of the city file has the mapped nodes, among them 8,266
  trees, 2,542 benches, 1,587 street lamps, 676 bollards, 381 bus stops
  and 20 hydrants, and no loader); a tree mapped as a row or an area is
  not in the file.
  **Pedestrian streets** need an edit under `eo-street/src` before any
  city can draw one ("Pedestrian streets are not drawn" above): no limit
  line and no crosswalk on a leg of the class (`plan.rs` where
  `crossing_painted` is set, `mesh.rs` `emit_approach_paint`), and the
  stretch laid as paving flush with the footways and not as a kerbed
  carriageway (`mesh.rs`), and no vehicle signal head for its traffic
  (eo-props `signals.rs`, which is not under `eo-street/src`); then the option edits for a city file in
  `eo_structures::contract::option_edits`, a `--no-pedestrian-streets`
  switch, the builder writing the class (width from the tag, held to the
  frontage), and the George Street connector between Bond Street and
  Grosvenor Street from the mapped pedestrian area and the light-rail
  track. A change to eo-street or eo-kit source
  changes San Francisco's cache keys and recooks its cache: ask the owner
  first. Turning Sydney's streets on moves its kit tile key and with it
  its far-level key, so its tiles cook again (about 2.5 GB and 0.25 GB at
  the first boot's sizes), and again for every change to the contract's
  bytes. Sydney's streets are on now: its kit tile key and its far-level
  key moved when they were turned on (2.5 GB and 0.25 GB cooked once), and
  move again with every change to the contract's bytes. With the street
  world, props stand on it, walkers are moved off the carriageway, the
  distant trees, the plazas and the floors on the street surface are
  drawn, and `--no-agent-ribbon` has nothing left to do unless
  `--no-streets` is given; `--structures` and `--tunnels` stay off until
  Sydney's structures are authored, and the line that says so still reads
  "has no street world", which is no longer true of Sydney: it has a
  street world and no built structure. The street survey tables
  (`StreetSurvey`: trees, signs, meters) have no Sydney source yet.
- **Structures and landmarks: the harbour bridge and the road decks are
  behind the opt-in** ("The harbour bridge" and "The road decks" above).
  `CityId::landmarks_file()` and `structures_file()` name
  `sydney-landmarks.json.gz` and `sydney-structures.json.gz`
  (`scripts/world-data/build-landmarks.py`); the first's `bridge` and the
  second's segments are read, and so are the first's Opera House
  ("The Opera House" above) and quay ("The quay edge" above). What
  the data hands the generators, and what it could not give them, is in
  "The landmark and structure data" below. What the next steps must keep
  or settle:
  - **One rebuild of the two files, once** (Sydney only; the kit tiles of
    the joined street and the far level cook again, about 2.6 GB and
    0.25 GB a road setting). It should carry everything found so far:
    the bridge's profile held over the deck's and the streets' width
    (Argyle Street, Fitzroy Street) or those spans left out; the
    `surfaceStrip` wording; **the partition taking the engine's reading
    back**: leave out, with its count, every way whose solved deck fails
    the three width bars or stands in a building (the lists are in
    `eo-structures/tests/city_structures_common/mod.rs`,
    `EXPECTED_NOT_MET`); the Circular Quay station as a floor the solve
    can ask (an obstacle list in `eo-structures/src/solve.rs`, empty for
    a city with none) or the Cahill chain under it left out.
  - **The bridge's deck and arch are held** (fix round after the final
    review): building them again needs the owner's choice between a
    deviation for the deck's profile (grade, clearance over the streets'
    width, the buildings in its closed ends) and a profile from a cleared
    source, and cleared figures for its support (pier widths and
    positions, panel points) and the arch (chord depths); when the deck
    is built again the pylon bases need a band rule (solid below the
    soffit and above the deck plus the clearance, the corridor cut only
    between) so the towers keep a base under them, and the structures'
    census and the acceptance pins change back. **The bridge carries no
    traffic** while its file's deck is over the grade limit; a deck level
    from a cleared source would lift that.
  - 34 chains are held and 298 of the 370 bridge and tunnel ways carry no
    traffic. Tunnels (162 ways) are not drawn by any rule of this stage.
  - No drive from a street onto the bridge's deck is tested; the north
    touch-down is 0.627 m off the street's surface (the bridge's bars).
  - The server reads the landmark bits live from the process's settings
    (`proto::world_structures_code`), and `contract::load` and the solve
    read the same settings (`CityStructures::of_process`): sound while
    they are set once before any thread starts; they should move into
    `GameWorld` and the contract's caller.
  - The collision decks follow `--no-landmark-access` and the opt-in, not
    `--no-landmarks`, in the modes whose parsers do not take
    `--no-landmarks` (`--play`, `--ui`, `--connect`), as San Francisco's
    decks do; `--structures` and `--tunnels` keep their Sydney behaviour
    and their line.
  - Left-hand traffic (stage 7) turns every deck's lanes; the decks'
    barrier-mounted luminaires, lane lines and the concrete are
    California's by the blanket record.
  - **Default-on** waits for the owner, after a blind review under the
    visual gate and a cost table from an idle machine ("Landmarks and
    structures: the stage as a whole" above has the loaded one).
  - **No tool prints a hash of the simulation's lane list, the
    collision tiles or the props lists**, so the off state's equality
    with stage 5 rests on the bench report's fields, the cache, the
    tracked digests and the images; such a tool would let a later stage
    prove it per list (for Sydney off and on, and for San Francisco
    under `--structures`).
  - The map (`eo-ui` `map.rs`) draws every non-tunnel road of the city
    file, 153 of Sydney's bridge vehicle ways among them that nothing
    builds; it should follow the structure world.
  - The quay wall waits for the owner's choice ("The quay edge" above);
    the Opera House's collision is its record's prism; the bridge has
    four bars not met and no traffic until a deck level from a cleared
    source exists; 4 lane points of way 47108006 have no deck under
    them (a regression pin of 4, bar 0).
- **Structures and landmarks, still to build.** The Opera House is built
  from inferred rules ("The Opera House" above); its true shell geometry
  waits for a cleared source, and its record's 16 m prism stays the
  collision volume. The quay edge is built at Circular Quay and Sydney
  Cove alone ("The quay edge" above); the rest of the shore and the piers
  outside its typed box have no wall or deck. Viewpoints for fast travel. The 292 canopy
  and 4 ship outlines.
- **Rules, standards and look.** Left-hand traffic and a roundabout rule in
  the simulation. A New South Wales standards table, which retires the
  blanket record. A loader for `buildingParts` and a Sydney facade
  vocabulary with a district and era prior. A light table for Sydney's own
  clock, which retires the UTC+11 pin, and a climatology. Sound places and
  a siren recording. Roof colours and a ground-green table. A
  simulated-window oracle if `sim_bench` is to compare a window. Named
  places: bench paths with budgets, card sets, dive sites and audio scenes
  of Sydney's own, and then a recorded frame-time baseline.
- **A wider extent.** Far terrain and an outer ring (`FarShore`) and a sea
  reach for the Heads, so the world does not end on a line. The tracked
  shot list keeps its place (its poses are geographic). The elevation grid,
  the land rings and the OpenStreetMap pin are rebuilt by their builders.
  A cold cache grows with the extent.
- **Owner decisions still open.** Which stale cache folders may be deleted
  (nothing was). Whether a city too small for the 2 km walk route should get
  a shorter route instead of an error. Whether to look for the cause of the
  GPU device loss in `--connect local --net-bench` at its default length
  and to end that path with an error instead of a wgpu panic (eo-render and
  the client bench; either city). Whether the simulation's leaving out of
  Sydney's 370 unbuilt bridge and tunnel ways needs a switch that puts the
  traffic back: it has none, because the ways are neither drawn nor levelled
  and a server and its clients must run the same lanes.

**The same by stage, with what the street work found.** Nothing here is
started. Counts are from the two tracked files
(`sydney-city.json.gz`, `sydney-street-city.json.gz`) unless a line says
otherwise.

*Structures and the harbour (the next stage).*

- **A level table for the 370 bridge and tunnel ways a vehicle drives**
  (208 bridge, 162 tunnel; 142 service, 110 motorway, 85 motorway link,
  9 tertiary, 6 primary, 6 secondary, 5 residential, 3 unclassified, 4
  other links). The contract leaves out a bridge or tunnel of every class,
  the simulation drops them, and `CityId::structures_built` is false for a
  city file, so `--structures` and `--tunnels` stay off. The level table
  comes first; then the contract's selection, the simulation's drop and
  that flag change together, and Sydney's kit and far-level keys move
  again with the contract's bytes.
- **Drawn streets end as stubs where those ways begin.** A drawn way
  shares a vertex with a bridge or tunnel vehicle way at 174 places (180
  drawn ways, 138 of the 370); at 163 of them one drawn segment ends
  there and nothing continues it, at 11 two do. The simulation's lanes end
  at the same places.
- **The `structure-only` rule** takes 33 at-grade controlled-access ways
  joined only to bridges, tunnels and each other (2.58 km, 493 m of it in
  the walk corridor: pieces of the Cahill Expressway, the Bradfield
  Highway and the Western Distributor). They belong to the structures
  they join and should be drawn with them, not as streets on the ground.
- **The Cahill Expressway and the railway over Circular Quay.** Nothing
  stands above Alfred Street today. The first spike's run of the
  grade-separated planner on Sydney's roads held the Harbour Bridge, the
  Cahill lanes on it and the Anzac Bridge as "no sourced clearance" and
  one of the two Circular Quay viaduct chains as "end too low", and knew
  no rail line under a viaduct (the spike's record; not run again here).
- **The Circular Quay station block.** Building record 51065527 of the
  city file (`train_station`, layer 1, four levels, 4,276 m2, x 114 to
  284 m, z -536 to -493 m) is the station on the viaduct. The kit takes a
  building record as a volume from the ground up. No drawn street passes
  through its outline; footways, steps, a pedestrian way, the Cahill Walk
  and a link of the expressway of the city file do. It needs a level, or
  to leave the kit, with the viaduct.
- **Quay walls and pier decks** ("The quay edge" above, behind
  `--city-landmarks`): built from the landmarks file only, never from San
  Francisco's shore design. What it needs next: the shore's ground made
  to agree with the wall (a terrain press such as
  `StreetWorld::set_shore_press` under the same switch, shown first to
  leave Sydney's kit key and the off state untouched, or a crest rule
  read from the drawn ground rather than the land cell; today the wall
  is a ridge over the drawn ground on 309 of 356 pieces and the walk
  test fails); a rule for the wharf decks' height that meets the drawn
  ground (two of five are more than 0.3 m off it); piles and fenders
  from a cleared source; the kit blocks standing on the wharf outlines;
  and the 9 piers in the box with no deck height.
- **Plaza fills.** A mapped pedestrian area (`highway=pedestrian` with
  `area=yes`; George Street between Bond Street and Grosvenor Street is
  one) is counted and left out by `build-city.py`
  (`eo_citydata/cityfile.py`), so no built file holds one. The builder
  must carry them before a plaza or the connector can be drawn.
- **Tram rails and wires.** `railWays` of the city file has 243 light-rail
  records (190 at grade, 35 in a tunnel, 18 on a bridge). Nothing draws
  a rail or a wire for Sydney: the track builder is part of the landmark
  pack and the wire tables are San Francisco's street survey.
- **The pause map** drew the bridge and tunnel ways the world does not
  when the first boot was looked at (`--capture-ui`); it was not looked at
  again in this stage.
- Spawn and bot rules skip bridge and tunnel ways; once decks are driven
  they need levels too.

*Rules, standards and look (the stage after).*

- **Left-hand traffic** is a change in the simulation (lane sides, turn
  conflicts, a roundabout rule; `eo-sim/src/network.rs` builds lanes for
  right-hand traffic) and in the drawn street: `eo-street/src` lays out
  the lanes and their paint for right-hand traffic (`paint.rs`,
  `mesh.rs`), and it is hashed into San Francisco's cache keys. So it
  needs the owner's decision on a San Francisco recook before any edit, as
  the pedestrian class does; both edits are best made in one recook.
- **A New South Wales standards table**, which retires the blanket record
  and with it every borrowed width, kerb, crossing and speed of the
  contract (the builder reads table ids from
  `eo_citydata/street-contract-rules.json`; the file is then rebuilt).
- **Centre lines.** The engine paints a centre line yellow and decides a
  multi-lane two-way street from `multiLaneTwoWay` of
  `eo-street/data/street-options.json`, a list of 1,291 San Francisco way
  ids (`eo-structures/tests/sydney_contract.rs` checks Sydney's way ids
  against it). A white centre line and a rule or a list for Sydney are
  both under eo-street's hashed files.
- **Bus lanes.** The city file carries no bus-lane tag (a road record has
  `lanes`, `oneway`, `maxspeed`, `sidewalk`, `surface`, `junction` and
  the structure tags), so `build-city.py` must carry them before a lane
  can be painted or reserved.
- **Sign and signal artwork** for Sydney, and its street furniture in
  place of San Francisco's.
- **Walkers.** 868 at-grade vehicle ways are tagged `sidewalk=separate`
  and 194 `sidewalk=no`; the builder infers or omits a footway there, and
  the 2,522 mapped sidewalk ways of the city file are read by nothing.
  Whether walkers follow the mapped sidewalk and crossing ways, and where
  they walk on a mall, is open. Walker points on a drawn carriageway are
  counted in "The first walk".
- **Surveyed street points and tree rows**: a loader for `streetPoints`
  (above), and a source for trees mapped as rows.
- **A flush mall surface**: the pedestrian class drawn as paving level
  with the footways ("Pedestrian streets are not drawn").
- Sydney facades, a light table and a climatology, sound places: the
  third bullet above.

*A wider extent (after that).* The fourth bullet above. The contract is
rebuilt from the wider city file by the same command; every count in this
section and in the NOTICE changes with it, and the kit and far-level
cooks grow with the extent.

**Tried and not adopted: joining a way's edges into longer segments.**
The engine mitres a bend only inside a segment, so with one segment per
edge every bend between two segments leaves a wedge with no paving on its
outside; the three holes of George Street's footways are such wedges. A
builder change that wrote runs of edges (9,255 segments for the same
4,684 ways, the joint moved up to 2 m off a bend where the cross-section
changes) was built and measured on 2026-11-25 and is not in the tree. On
it the walk test's bars on the drawn legs held (never held, no step on
the terrain, largest change of height 0.141 m), and three counts of
`eo-agents/tests/sydney_traffic.rs` grew past their pins: lane points
outside their way's drawn carriageway 23 to 29, lane points on the wrong
side 7 to 13, walker points on a drawn carriageway 70 to 79.
`eo-data/tests/sydney_street_contract.rs` also holds every segment to two
points. A pin is not loosened to take a change, so the change waits for a
joint rule that does not move a lane; the contract is still one segment
per edge.

**A city's files.** A city needs two files in `public/data/<id>/`: its
extract `<id>-city.json.gz` (San Francisco's schema: `meta` with the
projection and `streetDesign.roadSurfaceLift`, `boundary`, `roads`,
`detailBuildings`, `signals`) and its elevation grid
`<id>-elevation.bin.gz`. The rest is optional for a city other than San
Francisco, and a missing file is a clean state: no footprint pack or
supplement (the extract's buildings alone; San Francisco's pack stays
required), no land cover (no land-cover tint or ground classes), no lots
and parks (no beach slopes, ground cover or plazas), no citywide map, no
storm drains, no building metadata (no tenancy or uses).

**The fixture city.** `eo_data::fixture` writes a small synthetic city (a
grid of streets, eight buildings, a coast, a 128 x 128 elevation grid; its
projection centre at 33.87 S, 151.21 E) into a folder at test time; no file
of it is tracked. `eo-app/tests/fixture_city.rs` points a test process at a
temporary root that holds only that city (no `public/data/sf`) and loads it
through eo-data, eo-sim, eo-kit, eo-landmarks, eo-props, eo-water, eo-net
and eo-server, then runs `eo-app --bench` on it offscreen. To drive the
binary on it by hand, see the head of that file (`EO_FIXTURE_KEEP`). Its
few blocks carry no walk route, so the modes that walk one end with an
error on it ("First boot" above).

### Scale of the ground plan

The street plan is drawn wider than the survey about the map origin, an
approved deviation from the California street standards recorded in
`eo-data/src/standards.rs`. The deviation is San Francisco's (its
`GroundPlanDeviation` content pack, "The city"): another city is drawn as
surveyed, 1.0, without the deviation registry being consulted. `--ground-scale`, `--height-scale`,
`--people-scale` and `--vehicle-scale` override the factors for experiments,
and `--low-camera` / `--default-camera` choose the player camera height.
Experiments are not shipped defaults.

## Environment variables

| Variable | What |
| --- | --- |
| `EO_REPO_ROOT` | The repository root, if it cannot be found from the working directory |
| `EO_CITY` | The city this process runs (`--city <id>`; default `sf`); see "The city" |
| `EO_CITY_LANDMARKS` | `1` is `--city-landmarks` (the landmark set a city builds from its own data file: Sydney's harbour bridge and road decks; off by default) for a process started without the switch, eo-app or eo-server; any other value is off. The start line names the environment as the source |
| `EO_NATIVE_CACHE` | The cache folder (default `native/cache/`, inside the game's folder in a packaged build) |
| `EO_UI_SETTINGS` | Where the interface keeps its settings file (default: the user's application-data folder) |
| `EO_UI_FONT_DIR` | A font folder to use instead of the system font folder |
| `EO_TRACE_LOAD` | Print timings of the world load |
| `EO_PHOTOS_DIR` | Where photo mode saves its pictures (default: `photos` in the application-data folder the settings file is in) |
| `EO_CUMULUS` | `1` draws the fair-weather cumulus field under a clear sky (off by default; the overcast, fog and rain decks are drawn either way) |
| `EO_CAPTURE_HOLD_SKY` | `1` holds the sky's clock at `--world-time` for every pose of an `EO_CAPTURE_POSES` file, so the drifting clouds are the same in two runs (matched captures) |
| `EO_CAPTURE_STREETS` | `N` with `--bench --capture-props2`: the citywide street audit instead of the props cards: up to N street-level views spread over the whole map (a grid of cells over the street plan, the longest run of a class taken in turn in each: arterial, collector, residential), seen from the wider footway at eye height, written as `capture-<label>-street-NN-<class>.png` with the poses file, so a change to the street is judged across the city; deterministic (the same plan gives the same views) |
| `EO_GRIME_STREET_V1` | `1` (a diagnostic) keeps the street weathering `--grime` drew before the road's cracks and the markings' wear were redrawn (the polygon crack network, the flaked paint, the scan's full holes), for matched A/B captures on one build |

The [optional assets](#optional-assets) are read from `external/` at the
repository root; the variables below point a set at another folder.

### Optional asset folders

Each set is read from its folder under `external/` (the repository is found
as [Where the data comes from](#where-the-data-comes-from) describes) unless
its variable names another folder; an empty variable counts as unset. When
the folder does not hold a copy that matches the set's manifest, that
feature is turned off, the log says so in one line, and the game runs
without it. `--no-external` stops the game reading `external/`, so only the
variables count.

| Variable | Default folder | What it holds | Read by |
| --- | --- | --- | --- |
| `EO_PEOPLE_ROOT` | `external/people` | Rocketbox avatars | The game |
| `EO_PEOPLE_MOTIONS_ROOT` | `external/people-motions` | Rocketbox motion clips | The game |
| `EO_PEOPLE_STYLES_ROOT` | `external/people-styles` | 100STYLE walking styles | The game |
| `EO_TEST_CHARACTERS_ROOT` | none | The local test demo's `public` directory: the demo avatars and motion packs (`assets/test-characters-manifest.json`) | The game with `--test-character` |
| `EO_CC0_ROOT` | `external/cc0` | Scanned CC0 texture sets (Poly Haven, ambientCG) | The game, `tools/fetch-cc0.mjs` |
| `EO_AUDIO_ROOT` | `external/audio` | Sound clips | The game |
| `EO_SIGN_ART_ROOT` | `external/sign-art` | Official sign art and the sign font | The game, `tools/fetch-sign-art.mjs` |
| `EO_DEM_ROOT` | `external/dem` | Elevation tiles for the far shore | The game |
| `EO_SURVEY_ROOT` | none | The Golden Gate survey set: NAIP 0.6 m aerial tiles, USGS 3DEP 1 m DEMs, NOAA CUDEM topobathy, Poly Haven scanned rocks and plants (`assets/survey-manifest.json`) | The game (`eo_farshore::survey`, read by nothing yet), `tools/survey-manifest.mjs` |
| `EO_AERIAL_DIR` | none | Aerial imagery | Tools only (the roof survey and `tools/fetch-aerial.mjs`) |
| `EO_POLYHAVEN_STORE` | none | Poly Haven downloads | The Blender building scripts |

The street people need all three people sets (`people`, `people-motions`,
`people-styles`). With any of them missing, or with `--no-rocketbox` or
`--no-rocketbox-motions`, there are no people on the streets: there is no
other motion set to fall back on.

The fetch tools in `tools/` need either a folder argument (`--root <folder>`;
`fetch-aerial.mjs` takes it as its first argument) or their variable; they
have no default folder. Inside the repository the only folder they accept
is `external/<set>` (`external/aerial` for the imagery).

## Where the data comes from

The program finds the repository by walking up from the working directory
(and from the executable's folder) to the first folder that holds
`public/data/` and `native/assets/`. Set `EO_REPO_ROOT` to override that.
The city's files are `public/data/<id>/<id>-<kind>` for the city `--city` /
`EO_CITY` names (`sf` by default; see "The city").

It reads, all tracked in the repository:

| File | What | Source and licence |
| --- | --- | --- |
| `public/data/sf/sf-city.json.gz` | Streets, footprints, signals, shoreline and city boundary | OpenStreetMap (ODbL 1.0) and DataSF (PDDL 1.0); every source, URL and digest is in the file's `meta.sources` |
| `public/data/sf/sf-footprints.json.gz` | Citywide building footprints and heights | DataSF Building Footprints (PDDL 1.0) |
| `public/data/sf/sf-footprint-supplement.json` | Footprint records keyed to the hand-built buildings | DataSF footprints and assessor roll (PDDL 1.0) |
| `public/data/sf/sf-elevation.bin.gz` | Ground and seabed on an 8 m grid | USGS 3DEP and NOAA NCEI CUDEM (public domain) |
| `public/data/sf/sf-land-cover.bin.gz` | Land-cover classes for unmapped open ground | ESA WorldCover 2021 (CC BY 4.0) |
| `public/data/sf/sf-lots-parks.json.gz` | Car parks, green areas, inland water | OpenStreetMap (ODbL 1.0) |
| `public/data/sf/sf-map-citywide.json.gz` | Map cartography, piers, place names | OpenStreetMap (ODbL 1.0), DataSF (PDDL 1.0), USGS (public domain) |
| `public/data/sf/sf-storm-drains.json.gz` | Storm drains in the gutters | DataSF (PDDL 1.0) |
| `public/data/sf/building-metadata/` | Ground-floor shop categories | DataSF (PDDL 1.0), OpenStreetMap (ODbL 1.0), SF Planning (CC0 1.0); inputs in each `index.json` |
| `native/assets/roof-colours-v1.bin.gz`, `ground-green-v1.bin.gz` | Measured roof colours and vegetation shares | Derived from USDA NAIP aerial imagery (public domain) |
| `scripts/world-data/sources/california-street-standards.json` | The cited street-standards table | California manuals; see [Docs/CALIFORNIA-STREET-STANDARDS.md](../Docs/CALIFORNIA-STREET-STANDARDS.md) |
| `public/assets/` | Hand-built building exteriors, vehicles, a few street props, texture atlases | Each with a provenance file beside it |

Each data file has a `*.NOTICE.txt` beside it with its source, retrieval,
digest and required attribution. Models and textures under `public/assets/`
are checked against the SHA-256 digest in their provenance file before they
are used; a file that does not match is refused.

## Optional assets

Some content is too large to keep in Git (about 2 GB in all), or its source
asks that it be fetched from the source. It is never committed. One command,
run from the repository root, downloads all of it into `external/` there, a
git-ignored folder with one subfolder per set, and the game reads it from
that folder:

```sh
python3 scripts/setup-assets.py                    # every set
python3 scripts/setup-assets.py --only people,dem  # some sets
python3 scripts/setup-assets.py --dry-run          # what is missing; no request is made
```

Each set has a manifest in `native/assets/` (or `eo-props/data/`) that pins
every file by source, size and SHA-256. The script fetches exactly those
files and checks each one before it is renamed into place; a file already
present with the right digest is skipped and an interrupted download
resumes, so running it again is cheap. It uses only the Python 3 standard
library, sends requests one at a time only to the hosts the manifests name
(and the download servers those hosts redirect to), with a generic
User-Agent and nothing about the user, extracts each archive into its own
new temporary folder, and never executes anything it downloads. The game
checks every file again: a folder that does not match its manifest is
ignored as a whole, and the log says why. The program runs without any of
it and draws a simpler stand-in where it is missing.

| Content | Folder | Source | Manifest |
| --- | --- | --- | --- |
| Rocketbox people | `external/people` | The GLB repackaging of the Microsoft Rocketbox Avatar Library (MIT) | `assets/people-manifest.json` |
| Rocketbox motion clips | `external/people-motions` | The Rocketbox in-place clips in GLB (MIT) | `assets/rocketbox-motions-manifest.json` |
| 100STYLE walking styles | `external/people-styles` | The 100STYLE dataset in GLB (CC BY 4.0) | `assets/100style-manifest.json` |
| Scanned surface sets | `external/cc0` | Poly Haven and ambientCG (CC0) | `assets/cc0-manifest.json` |
| Sound clips | `external/audio` | FSD50K and SFX Kit clips (CC0 and CC BY); credits in `assets/AUDIO-CREDITS.md` | `assets/audio-manifest.json` |
| Sign art and sign font | `external/sign-art` | FHWA, Caltrans, Overpass | `eo-props/data/sign-art-manifest.json` |
| Far-shore elevation | `external/dem` | USGS 3DEP 1 arc-second tiles (public domain) | `assets/dem-manifest.json` |
| Aerial imagery (not part of the setup) | `EO_AERIAL_DIR` | `node native/tools/fetch-aerial.mjs <folder>` (USDA NAIP, public domain); only the roof survey tool reads it | written beside the imagery |

The Node scripts in `tools/` are how the manifests were made:
`fetch-cc0.mjs` and `fetch-sign-art.mjs` fetch their sets and rewrite
their manifests, and `write-people-manifest.mjs` and
`write-motion-manifests.mjs` regenerate the people and motion manifests
from a local copy. Inside the repository they download only into
`external/<set>` (the manifests they rewrite are tracked files in `assets/`
and `eo-props/data/`); they send nothing about the user in their requests
and never execute what they download.

Without all three people and motion sets there are no street people.
Without the sound clips the game is silent; without the scanned sets, sign
art or far-shore tiles, those surfaces, faces and the distant relief fall
back to simpler drawings or are left out. Each set's variable (see
[Environment variables](#environment-variables)) points it at another
folder, and `--no-external` turns the `external/` folders off.

Some street-prop models and two vehicle bodies are kept outside the
repository because they cannot be redistributed; without them the game
draws grey boxes for those props (procedural models of them with
`--stand-ins`) and other vehicles in traffic.

The source binaries of the asset pipelines (Blender scenes, vehicle
sources) are a separate, optional store; the game never reads
them. See [Docs/ASSET-STORE.md](../Docs/ASSET-STORE.md).

## Demo characters

From `native/`, with the test demo in the sibling `test` directory:

```sh
export EO_TEST_CHARACTERS_ROOT=../../test/ar_rifle_demo/public
./target/release/eo-app --list-test-clips
./target/release/eo-app --play --test-character tripo --car-door-animation
./target/release/eo-app --play --test-character civilian-m-01-player --test-clip car-enter
```

The five main demo avatars each have 110 clips. The motorcycle rider and
passenger use the demo's original rigs and its 15-clip rider pack. In local
play the avatars follow the existing controller. The main rigs use
directional walking and jogging, sprinting, crouching, falling, landing,
seated driving, steering and looking back. The motorcycle rigs use their
idle, walk and run on foot.

With `--car-door-animation`, press F beside the stopped sedan's driver
door to enter, and press F again when stopped to exit. The driver and door
share the authored timing. Controls return after the door closes. Leave
room to stand beside the driver door. Where the animated entry or exit
cannot start (away from the driver door, the car moving, on a lift ride),
F enters or leaves the car at once as without the switch. Photo mode holds
it as it holds the rest of play. Both switches are local play only:
`--connect` takes neither, and the network sends no avatar or door state.

`--test-clip` plays any clip from the chosen avatar's catalogue, including its
authored root motion. Motorcycle, helicopter, parachute and weapon-handling
poses are available through this preview.
For a fixed frame in an `EO_CAPTURE_POSES` capture, set `player.time` in
seconds along with `player.feet` and `player.yaw`.

Use `--play --bench --segments car_access --test-character tripo --car-door-animation`
to exercise both F presses in sequence. Add `--capture --out DIR` for
fixed-camera frames before entry, with the door open, and after exit.

The loader verifies byte counts and SHA-256 hashes from
[`assets/test-characters-manifest.json`](assets/test-characters-manifest.json).
Regenerate that manifest with
[`tools/write-test-character-manifest.mjs`](tools/write-test-character-manifest.mjs)
against the source demo's `public` directory.

## What is drawn

This is a summary of the systems, not a description of how they look.

**Renderer.** One vertex and index arena, one object table, and GPU culling:
a compute pass chooses each object's level of detail and tests it against
the frustum and a hierarchical depth pyramid (occlusion), then the frame is
drawn with multi-draw indirect. Streamed content (models, building tiles,
street tiles) is uploaded through a budgeted staging ring, a few megabytes a
frame, so streaming does not stall the frame. The best-quality layer is
loaded for what the camera can see, with a lighter level around it.

The culled lists are compacted on the GPU and drawn with the count the cull
wrote (`MULTI_DRAW_INDIRECT_COUNT`). Metal has no such draw, and wgpu turns a
multi-draw there into one CPU draw call per slot, so without the feature a
list is drawn to a bound the CPU knows when it encodes, its slots past this
frame's count zeroed to empty draws. The paths, in this precedence
(`GpuContext::draw_lists`, named in the bench JSON's `draw_lists`):

1. The indirect count, wherever the adapter has it (`--no-indirect-count`
   skips it on an adapter that has the feature).
2. The count emulation, Metal's default (`eo-render/src/counted.rs`): the
   lists are still compacted and each is drawn to a bound read back from
   its counts a few frames late: its recent peak plus half again and 256
   commands. After a camera cut, before the first read-back or when a count
   outran its bound, a conservative cull is submitted and waited for to
   measure the bound. A late opaque list is floored by its early list's
   bound (after a fast turn every visible object can be late), except in a
   frame where only a small rotation can change what is visible: the eye
   still, the same lens, nothing streamed or written that selects objects,
   the occlusion on in this frame and the last, a fresh read-back, and a
   turn under 2 degrees and no larger than one the read-backs saw; there it
   takes its own reserve. An early list is drawn to the smaller of its
   reserve and an exact bound: the early pass draws only what the last late
   pass found visible, so its count is at most the newest read-back's early
   and late counts plus the late bounds of the frames encoded since
   (`--no-motion-bounds` keeps the floor and the reserves, as before).
3. The bounded draws, opt-in with `--bounded-draws` on top of 2
   (`eo-render/src/bounds.rs`; `--no-bounded-draws` wins wherever it stands
   and gives 2): every cull also counts guards, the objects in a frustum
   widened by 20 degrees a side plus a 40 m sphere, and every object within
   the far distance plus a margin that follows the camera's speed; a list is
   drawn to the guard its newest read-back covers (a turn under 10 degrees,
   or a move within the margin), never waited for, and at its capacity with
   no usable read-back or for 60 frames after an overflow. It bounds the
   city's lists, the sun cascades, the far layer and the distant trees, and
   the scene probe's faces from a count pass per capture. The far sun shadow
   map's lists and, with `--probe-grid`, the probe's keep 2's bounds. On
   matched bench runs (Apple M-series) it drew 2 to 3.4 times the
   emulation's city commands on the street paths and cost up to 0.9 ms more
   CPU a frame there; it was faster only on `city_overview`, so it stays
   opt-in. The sea's patches are one instanced draw in every path.
4. `--no-count-emulation` keeps the uncompacted fallback: one slot per
   object, issued in conservative blocks of 64 slots (`--no-draw-ranges`:
   every slot), with the far layer's own fixed-size lists and no occlusion
   or probe.

With compacted lists (1 and 2) the city's opaque pass is split by class
(eo-render `CityClasses`): the cull sorts each opaque object by its
material into the street surface, a landmark's surface kinds or the rest,
each with its own early and late list, and each list is drawn with a
pipeline that compiles only its class's surface code. One fragment shader
holding every surface cost every pixel the whole shader on Apple's GPU;
each object takes the same code in its class's pipeline, so the frame is
the same. `--no-city-classes` keeps one pipeline and one list pair; the
glass, the scene probe, the bounded draws and the fixed-slot lists keep
it too.

**Hand-built buildings.** Several hundred buildings are modelled in Blender
from DataSF footprints, LiDAR heights and the assessor roll
(`scripts/blender-buildings/`). Their exteriors ship as hash-verified GLBs
under `public/assets/buildings/`, placed by the modules in
`assets/blender-buildings/`.

**Kit buildings.** Every other building, about 170,000, is planned by
`eo-kit` from its footprint, height, district and use: an archetype, a
street front, storeys and bays, shop fronts, roof plant, materials. Plans
are meshed per 128 m tile at several levels, cooked on worker threads and
cached. Each building draws its own window module (bay pitch, window
width, sill and head), and a tower its own facade system (unitised or
stick curtain wall, ribbon, punched or finned precast, masonry piers) with
its glass coating and stone tone, known towers their recorded one
(`eo-kit` `typology`), glazed on every face off a lot line; Queen Anne
rows carry their front gable, a "Victorian" front taller than a Victorian
house is drawn as an apartment house, and the timber rows take the city's
pastels with white trim (the Postcard Row a pastel each). Wall bodies are
held to a muted chroma, with a Chinatown front's accent on its trim.
Facades carry a detail atlas, weathering and age, window rooms behind the
glass (an office's blinds by tenant run, seen through the pane's own
visible transmittance), and roofs coloured from the measured aerial table
with the imagery's colour cast taken off. With
`--facade-clutter` (opt-in; the `high` and `hyper` tiers) they carry what
people live with: fire escapes on the older apartment fronts, awnings, signs
carrying generic words of the shop's trade in system fonts (lit by night,
`eo-render/src/sign_letters.rs`, `eo-props/src/shop_lettering.rs`) and
roll-down shutters on the shop fronts, bars over ground-floor windows, downspouts, meters and conduit at the
base, chimneys, vents, dishes and aerials on the roofs (`eo-kit/src/clutter.rs`).

**Far city.** Past the near bands, buildings are drawn from merged meshes
prepared ahead of time: 256 m neighbourhood cells with a facade atlas, then
2,048 m districts with flat facade colours, with distant lit windows and
distant trees. The level is chosen per building on the GPU, so one draw per
cell covers the buildings that are far in this frame. Where the far layer is
not drawn, a building past its own levels is its footprint box, drawn by the
city shader with its archetype's facade (`eo-kit` `far_facade`, `eo-render`
`far_box`): storeys, window bays, glass, frames, spandrels, shop fronts,
cornices and crowns, the kit's paint, and the measured roof colour, with
the coping round the roof's edge, the roof plant (packaged units, stair
bulkheads, elevator overruns, a tower's penthouse) as boxes, a curtain
wall's panes a little out of plane, and the lot rhythm of a footprint over
several lots. `--no-far-facade` draws the plain boxes again and compiles the
facade's shader code out (`SF_FAR_FACADE`).

**Terrain.** The 8 m elevation grid in 256 m tiles with a coarse far level,
tinted by land cover and the open-space ground (greens, sand, park trees).
Past the city, `eo-farshore` draws the surrounding land to the horizon from
the optional elevation tiles.

**Streets.** `eo-street` builds the street surface from the street data and
the California standards: carriageway, kerbs, gutters, sidewalks, corner
radii, kerb ramps, crossings and lane paint, per 128 m tile near the camera,
with flat and coarse levels further out. Every building's ground floor and
entrances are fitted to the drawn street. With `--grime` (opt-in; the `high`
and `hyper` tiers) the streets, kerbs, facades and cars weather as the city's
photographs show: soiled walks with gum and stains, faded red kerbs at the
corners, patched and crack-sealed carriageways, washed-down facades and dusty
cars, and per-building stain plumes, damp and repainted paint blocks that
read from a block away (`eo-render/src/weathering.rs`). With `--street-life`
(opt-in; the same tiers) they show who uses them: litter, butts, leaves and
grit on the walks and in the gutters, gathered in drifts and piles that read
down the block, heaps of bags and cardboard at the walls, bold graffiti
(tags, throw-ups, pieces), buffed patches and posters on the ground floors and
the freeway columns, by land use and foot traffic
(`eo-render/src/street_life.rs`).

**Water.** A camera-following grid displaced by a cascaded FFT ocean
spectrum, masked by a citywide shore field, with its own optics per body of
water, screen-space reflection, surf on the mapped beaches and a shore
collar. Its patches are one instanced indirect draw, so it draws on adapters
without multi-draw-indirect-count too. The slope variance a pixel does not
resolve goes to the BRDF (the Cox-Munk total for the wind kept at every
range), with the Fresnel averaged over the visible facets and a Beckmann sun
lobe; the body's colour is the water-leaving reflectance of the bay's and
the coast's optical properties under the city's own irradiance
(`eo-water` `optics`, integrated over the visible spectrum for the bay's
sediment); whitecaps cover what the Monahan and O'Muircheartaigh fit gives,
drawn as lit foam patches that dissolve as they age. The sun's glints are a
per-pixel count of the facets that mirror its disc, so the glitter path
tapers by itself; the sky reflection is integrated over the facets the eye
sees; the frame's own geometry is projected across the sea plane
(pixel-projected reflection) for decks, cables and the skyline. At the shore
the beach sheet fades into the sand, a seawall sends the chop back
(clapotis), and piers on piles stand over the sea (`eo-water` `field`
`PIERS_OVER_WATER`). `--no-water` draws a flat sea plane. The shading
features and the strait's parts in force (the `--no-water-*` switches,
`--no-gg2-water`, `--no-gg3-water` and their members) are compiled into the
sea's and the surf strip's shaders as constants (eo-render
`water::common_source`), so the code of a feature that is off, and the
earlier path a feature that is on replaces, is not in the pipeline at all.

Run `./target/release/eo-app --water-optics --start-underwater` for the
submerged fly camera. Hold Ctrl for fine movement, E to surface and Q to
descend. The preview requires single-sample rendering (`--msaa 1`).
It uses the displaced wave surface, refraction at the
waterline, depth-dependent scattering and absorption, and moving light on
shallow receivers. Visibility follows the Bay and Pacific water properties.
Above the surface the preview integrates unresolved sun glitter over the
pixel. The `bay_dive` bench path crosses the surface in both directions.

Start beside swaying eelgrass in Aquatic Park Cove with
`./target/release/eo-app --dive-site bay`, or above wave-rippled sand and
partly buried shells off Ocean Beach with `--dive-site pacific`. Both fly
camera starts enable water optics, underwater habitats and dive exposure.
Each feature has an independent off switch. Dive exposure compensates up
to four stops as the light reaching the camera decreases and partially
corrects the local colour cast. The `bay_grass` and `pacific_sand` bench
paths swim across the same beds.

For the view from the beach, use `--dive-site bay-surface`. Use
`--dive-site black-point` for the rocky habitat near the west end of the beach.
All three Bay starts load the same trees, sediment, intertidal rocks and water. Within the south beach, join mean water level to
the first valid depth in the shipped NOAA topobathymetric grid, then preserve
the measured offshore profile. The gaps between soundings are interpolated.
The nearshore cobbles and suspended sediment are illustrative, with estimated
optical properties. The `cove_descent` path crosses the waterline and travels
112 game metres offshore. Municipal Pier follows the city map polygon and
Black Point's far trees use the mapped woods and existing park-tree placement.
The pier deck is carried on piles above the water. Its concrete parapet is described in the [National Park Service cultural landscape report](https://www.nps.gov/safr/learn/management/upload/cultural_ldscape_rpt_opimized.pdf).

The placements illustrate regional habitats. Local shore distance and the
drawn terrain determine where each patch fits. The eelgrass and ripples
are original procedural geometry inspired by descriptions of [Bay eelgrass](https://www.epa.gov/sfbay-program/priorities-subtidal)
and [the Ocean Beach nearshore bed](https://www.spn.usace.army.mil/Portals/68/docs/P%20and%20Programs/Navigation/SF-17_EA_and_Draft_FONSI_05062025.pdf).

To record the cove descent, run the following from `native/`. The game writes
1,800 consecutive PNGs at 60 frames per second into a new directory. The
camera, water and sky advance together. The recording uses the live rendered
frame, including streaming and temporal effects. Run performance checks in a
separate invocation because recording reads every frame back from the GPU.

```sh
EO_RECORD_DIVE=bench-out/cove-film ./target/release/eo-app --bench --dive-site bay --segments cove_descent --width 2560 --height 1440 --time-of-day 11 --weather clear --weather-seed 7
```

**Sky and weather.** Analytic sky and atmosphere, volumetric clouds and the
marine layer, a weather schedule (clear to storm) with rain, wet ground and
drying, sun shadows in cascades, moon and stars, and night lighting: street
lamps, vehicle lamps and lit windows. The camera finish is temporal
anti-aliasing, bloom, exposure adaptation, tone mapping and a grade.

**Landmarks.** The two bridges, the quay wall and piers, seawalls, plazas,
landmark towers and the bridges' lights are generated by `eo-landmarks`. The
bridges' heights and members follow the drawn terrain's height scale, so
each keeps its published proportions on the wider ground plan; they wear
their cited paint (International Orange, the west span's aluminium grey);
the Golden Gate towers carry their notched legs and ribbed portal struts and
its deck its painted steel underside; the cables and suspenders are drawn
after the atmosphere at every distance, anti-aliased at a screen-space floor
width; at night the Golden Gate towers are floodlit and the west span's
suspenders carry their LEDs (`eo_landmarks::suspension::BridgeFeatures`).
The second pass gives the wires the aerial perspective and a hairline's
mean half-section shading (`--no-bridge-air`); paints the coats as
dielectric films at a low sheen, lights the members' undersides with the
sea's reflected light, shadows what stands under a deck from the sun past
the shadow maps' reach and eases the baked occlusion (`--no-bridge-finish`);
adds the cable saddles' housings, cable bands and sockets, the Fort Point
arch's open web, the pylons' pilasters, the south pier's fender, the lamp
standards and the west span's floor system and laced tower bracing
(`--no-bridge-members`); lights the Golden Gate towers by their placed
floods above and below the roadway and plays the suspender LEDs in bands
(`--no-bridge-floods`); and veils a receding suspender curtain at its mean
cover (`--no-bridge-curtain`). The wires' aerial perspective takes its sky
colours (the dome's and the atmosphere tables' toward the member) at each
segment's ends and its distance terms per pixel (`--no-bridge-wire-sky`
reads the colours per pixel, as before: the overlay then costs about
1.8 ms of GPU time on the golden_gate path instead of about 0.3).
Eight landmarks can be entered (`eo-landmarks/src/access.rs`, every height
cited there): Coit Tower's gallery in its glazed arcade, Salesforce Tower's
glazed top floor, the Transamerica Pyramid's 48th-floor room under the
spire, the Golden Gate Bridge's east sidewalk along the span and the south
tower's top, the Bay Bridge's W2 tower top, Sutro Tower's upper platform and
City Hall's lantern gallery. Each deck is drawn (floor, railings or glazing,
parapets, lamps) and is in the collision world with the same geometry, and a
lift at the ground entrance takes the player up and down (E, a short fade).
The enclosed decks' interiors carry a baked sky visibility through their
openings (`access_sky.rs`), the camera meter opens up inside them
(`eo-render/src/deck_rooms.rs`; on the dome-estimate meter,
`--no-scene-meter`: the scene meter reads the room in the drawn frame),
and on a deck the player's body occludes the floor's indirect light
(`landmarks_deck.wgsl`). With the decks the Golden Gate leaves its east
sidewalk railing and its south tower's saddle housings, and the west span
its W2 tower's, to the decks, which stand on the bridges as drawn (their
scaled heights and paint); the decks' rope sockets give way to the
bridges' own.
The ride is part of the player's fixed step and state, so a server runs it
from the same input (protocol 4 carries the tap) and the client agrees bit
for bit. The Ferry Building's clock-tower balcony is not built
(`ferry_building.rs` draws the tower, not yet a deck on it); Twin Peaks'
summit is open ground the player already walks.

**Traffic and people.** `eo-sim` runs traffic on the street graph with
signals and junction rules, and pedestrians on the sidewalks and crossings,
at a fixed step and deterministic for a given seed, with population and
detail tiers around the camera. `eo-agents` draws the cars (with wheel rigs
and lamps) and the people as skinned, instanced meshes. With the optional
copies present, the people are Rocketbox avatars that stand, talk and phone
with Rocketbox clips and walk in 100STYLE styles.

**Player.** `eo-player` is a kinematic character controller and a raycast
vehicle on [Rapier](https://rapier.rs) with enhanced determinism, against a
collision world streamed per 128 m tile from the drawn street surface and
building prisms. The step is fixed at 1/60 s and reads no wall clock, so the
same inputs give the same body; the server runs the same step.

**Props.** Signal poles, mast arms and heads, pedestrian signals, signs
(official sign layouts when the sign art is present), street trees from the
DataSF tree list (ez-tree style trees), street furniture, tactile pads,
overhead wires and parked cars that follow the parking rules, placed per
tile by rule and drawn as instanced classes.

**Sound.** A real-time mixer (hundreds of sources, the most audible few
dozen mixed, with distance, pan, Doppler and air absorption) and a director
that plays footsteps by surface, traffic engines and road noise, rain,
wind, the sea, birds and the city's ambience from the game state.

**Interface.** Title screen and menu, boot progress, pause menu with map,
settings, and the HUD with radar, drawn in one pass over the frame with
cached text. Fonts are resolved from the system font folder, with the
bundled `assets/fonts/kenpixel.ttf` as the fallback.

**Online.** An authoritative server at 60 Hz with region cells and agent
hand-off, delta-compressed snapshots with interest management, client
prediction and reconciliation over UDP.

## Tests

```sh
cargo test --release --workspace         # everything; several tests need a GPU and the real data
cargo test --release -p eo-data          # one crate
cargo test --release -p eo-player
cargo test --release -p eo-net -p eo-server
```

What the tests cover, in short:

- **Optional assets**: tests that read people, motions, scanned sets, sound,
  sign art or the DEM use `external/` (or the set's variable) and are
  skipped, saying so, when the set is not there; each crate checks that its
  folder defaults to `external/<set>`.
- **Data and assets** (`eo-data`, `eo-assets`): the real files load with the
  expected counts; every GLB matches its manifest digest, and a corrupted or
  truncated file is refused and never cached; cooked models and caches round
  trip exactly.
- **Planners and ports** (`eo-kit`, `eo-street`, `eo-look`, `eo-water`,
  `eo-sim`, `eo-player`): answers compared with the reference fixtures in
  each crate's `data/` folder; byte-identical output when planned again in
  another order and on other threads.
- **Renderer** (`eo-render`, `eo-app`): culling and occlusion agree with a
  CPU reference and never drop an object with a visible pixel; no two levels
  of a building are drawn together; each pixel resolves its own object's
  material, and a planted swap is caught; no building floats or buries an
  entrance; the GPU FFT matches a CPU sum.
- **Sky and light** (`eo-sky`): daylight, night lamps, moon and twilight
  against published illuminance tables and lighting recommendations.
- **Player and network** (`eo-player`, `eo-server`): kerbs climbed, walls
  stop the walker, a long walk and drive over the hills stay on the ground;
  server and client agree bit for bit (with `--structures` on the joined
  street, and with `--tunnels` on the tiles the bores' cuts hollow out:
  `eo-server` `structures`), and a replay lands where the first run did
  however slowly the collision tiles cook (every authoritative step has the
  tiles it reaches resident first: `CollisionWorld::ensure_step_tiles`);
  names, emotes, the sky clock and fast travel reach every client.
- **Grade-separated roads** (`eo-structures`, `eo-street`, `eo-player`,
  `eo-props`): clearance, grade and end heights, meshes and the clearance
  envelope (`eo-structures`); the joins' junction legs, caps and raised and
  lowered stubs (`eo-street` `structure_joins`, `eo-structures` `joins`); a
  car driven through the MacArthur Tunnel (`eo-player` `tunnels`); the bores'
  lights (`eo-props` `tunnels`); the bore's extent (`eo-structures`
  `a_tunnels_bore_is_found_inside_its_walls_from_its_floor_to_its_roof`);
  a car in a bore marked with its depth and lit by the bore, not the sun
  (`eo-agents` `bores`, `eo-render` `agents`).
- **Lit shop windows** (`eo-sky` `shops`, `eo-render` `shop_lights`,
  `shop_lights_gpu`): the trades' hours (a block mixed at 21:00, bars lit to
  02:00), colours and luminances; the kit planner's shop bays light the
  commercial streets from behind their glass, on the kit's floors, alike on
  any thread count; the gather takes open shops, closed ones by their
  security light, none by day or past the reach; a crowded cluster keeps
  every street lamp before a shop light; an open shop lights the walk in
  front of its window, not behind it. Stage N2 (`shop_lights` unit,
  `shop_fronts`, `shop_rooms`): one vacancy rule (a vacant shop never lit
  but by its work light, a front the facade clutter boards up vacant and
  dark, every shop window finding its own shop's front in the rooms' table,
  on the real city with the clutter at level 2); the rooms' table found
  alike on the GPU and the CPU; every trade's room at the night exposure a
  lit room with things in it (its middle at mid tones, real contrast,
  fixtures blown out, little of the pane white), each trade its own, the
  same twice.
- **Frame budget** (`eo-app` `frame_budget`): the real bench, under the
  10 ms budget at the median on the standard paths, and no frame over the
  upload budget. It needs a GPU and a quiet machine; a loaded machine can
  fail it.

### Known failing tests

Seventeen tests fail on the development machine today: the fifteen of the
first table, which are open defects and fail on any machine (six of them
are the Sydney walk and coverage tests the pedestrian-streets stage holds
to their stated bars, and one is that stage's marking and parking bar,
each written to fail and printing NOT MET with its causes), and the two
`eo-app` bench gates of the second table, which run the real bench on the
GPU. None is a flaky test; do not loosen them to make them pass. Four of
the fifteen (the three of `eo-look` and the one of `eo-render`) came with
the Golden Gate branch and fail on it alone too.

| Test | What fails |
| --- | --- |
| `eo-street` `surface::street_surface_is_closed_and_on_its_section` | Two walkable surfaces fight in one place at more probes than the test allows |
| `eo-street` `surface::verge_banks_stay_off_the_paving` | Some verge banks reach onto the paving |
| `eo-props` `sydney_streets::no_two_surfaces_fight_in_the_corridor` | The same ratio as the first row (25 probes in 10,000), on Sydney's walk corridor from its city file: 25 of 4,949 probes. Over Sydney's whole extent it is 223 of 89,782 probes with a surface, just under the ratio |
| `eo-props` `sydney_streets::the_corridors_ways_have_a_drawn_street_but_for_the_listed_ones` | With pedestrian streets on, 6 of George Street's 11 records in the corridor are drawn: the mall's 5 (521 m) have no width tag and are held by the contract's builder (no width in survey or table; the owner's decision). The vehicle ways' list still holds exactly ("The first walk") |
| `eo-props` `sydney_pedestrian_streets::pedestrian_streets_marking_and_parking_bars_not_met` | With pedestrian streets on, six written pedestrian ways reach a vehicle carriageway at a vertex that is no junction of the contract, so a vehicle street's marking and parked cars lie inside the flush strip there (public/data/sydney/README.md) |
| `eo-player` `sydney_first_walk::every_waypoint_lies_where_it_claims` | 6 of the 27 footway waypoints of George Street's tracked route have no drawn footway under them: 4 over holes, 2 in junctions ("George Street on foot") |
| `eo-player` `sydney_first_walk::walks_george_street_from_martin_place_to_circular_quay` | The walk's bars as stated, with pedestrian streets on: held 4 times, a 0.689 m fall, 1,024 steps on the terrain between footway waypoints, 22,376 on the whole route, 5 of 10 George Street records drawn (the mall held for width; the connector has no record). The off-state reproduction of stage 5 holds ("George Street on foot") |
| `eo-player` `sydney_walk::walks_pitt_streets_footway_from_martin_place_to_circular_quay` | 9 steps at 5 places with nothing drawn under them and 207 steps not stood on; on to Alfred Street the pedestrian stretch 3997098 has no width tag and is not drawn |
| `eo-player` `sydney_walk::walks_martin_place_from_george_street_to_macquarie_street` | Held once at the join to Phillip Street (a 0.307 m rise from the flush strip onto Phillip Street's west footway) and carried 48.5 m over the undrawn stretch east of Phillip Street, so it does not finish on foot; a 0.244 m height step; 265 steps not stood on. Martin Place meets its four cross streets with no junction of the plan ("The first walk") |
| `eo-net` `city_bridge_not_met_sydney_process` `the_harbour_bridge_clears_the_streets_under_it_the_buildings_and_the_ways_it_carries` | Four bars Sydney's harbour bridge (behind `--city-landmarks`) does not meet, as written: the soffit under the file's clearance over Argyle Street and Fitzroy Street, the north touch-down 0.627 m off the street's surface, four buildings in the deck, three footways and a cycleway under an edge barrier or a rib ("The harbour bridge"). Written to fail until the bridge meets them |
| `eo-app` `city_quay_walk_sydney_process` `a_walk_along_the_quay_edge_stays_on_its_surfaces` | A walk along Sydney's quay edge (behind `--city-landmarks`) meets none of its bars but the surface, building and height-step ones: it does not reach its end and crosses grid cells below sea level, with the quay edge on and with `--no-quay-edge` alike (the drawn ground is the elevation grid's slope cell at the shore), a walker steered at the wall ends below sea level on its landward side, and the wall's top stands over the body's step above the drawn ground on 309 of 356 pieces ("The quay edge"). Written to fail until the shore's ground and the wall agree |
| `eo-look` `atmosphere::cie_sky_tests::the_sky_near_the_horizon_within_the_cie_clear_skies` | Near the horizon the physical sky is brighter than the CIE clear-sky range (up to x1.5 at 5 degrees elevation) |
| `eo-look` `atmosphere::cie_sky_tests::the_sky_gradient_away_from_the_horizon_within_the_cie_clear_skies` | The gradient away from the horizon leaves the CIE range at some sun positions (up to x1.12) |
| `eo-look` `tone::camera::tests::the_virtual_chart_renders_neutral_greys_and_keeps_hues` | The Aces2 camera style keeps 0.80 of the saturated patches' chroma, under the 0.85 the test allows |
| `eo-render` `landmarks::landmark_lights_join_the_sky_gather` | 244 bridge deck lamps on the x1.25 ground plan, under the 250 the test expects: the Golden Gate's cable detail places them at the published 150 ft pitch on the plan |

The two bench gates failed on San Francisco in the baseline of `main`
taken before the Sydney work and in the full run that closed Sydney's
streets, on an Apple M-series GPU:

| Test | What fails |
| --- | --- |
| `eo-app` `occlusion_check::occlusion_never_culls_a_visible_object_on_any_bench_path` | 3 of 86,768 visible objects are not drawn over 90 cameras and three histories, and same-object pixels differ between the culled and the unculled image. It failed again alone on an idle machine |
| `eo-app` `frame_budget::standard_paths_stay_under_10ms_median` | The test runs `--bench --check-budget --check-max`. The worst frame of every path is over 10 ms (12.7 to 57 ms with the bench alone on an idle machine, where every median was under 10 ms); beside other work a median goes over too (`elevated_sweep` 10.2 ms in the last full run) |

One more fails only under `cargo test --release --workspace` (seen in
stage 6's whole-stage run, 2026-11-26), never with `-p eo-data`:
`eo-data` `street_contract::the_fixture_contract_draws_the_ways_it_is_given`
asserts a segment's JSON keys in sorted order, and in a workspace build
`eo-kit`'s `serde_json` feature `preserve_order` is unified into every
crate, so the keys come back in the writer's order. No `Cargo.toml` changed
in stage 6; the earlier runs were per crate. Not fixed here.

The `eo-server` network test
`loss_reorder_and_duplicates_lose_no_input_and_keep_prediction_exact` is
flaky: it passes alone and fails about one run in three when other network
tests load the machine at the same time (a few millimetres of prediction
drift; a joining world may insert its collision tiles in a timing-dependent
order).

## Known issues

- The eleven failing tests and the flaky network test above.
- The sign-art manifest records the first ZIP of the FHWA Standard Highway
  Signs 2024 Release 3 as the source of six signs (S1-1, W8-1, W11-2,
  W16-7PL, W16-9P, W17-1), but the published first ZIP does not hold them;
  its second ZIP (`..._Vector_Graphics_2-of-2.zip`) does, with the recorded
  SHA-256. So `setup-assets.py` cannot fetch them from the recorded source,
  the sign-art set is incomplete, and the sign atlases keep their drawn
  faces. `tools/fetch-sign-art.mjs` has the same table; correcting it and
  regenerating the manifest with it fixes both.
- Some content and behaviour of the earlier browser game is not ported yet:
  general building interiors, mantling and swimming, the car's full handling
  model, gamepad input in the window, and more. General building interiors
  are not drawn (the furnished house at 21 Beaver Street is the exception);
  their models were removed from the repository and remain in its Git
  history.
- Linux builds are untested. On macOS (Metal) the standard paths run at
  about 11 to 16 ms a frame at the median on an M-series GPU, over the 10 ms
  budget, almost all of it GPU time; the count emulation (above) can miss
  objects for the two or three frames between a list's count outrunning its
  bound and the read-back that sees it (the bench prints how often).
- Several systems are first versions and change often; switches and
  defaults may change between commits.
- The recorded visual-quality verdict is REJECT.

## Performance target

The target is a whole frame under **10 ms** at 1920 x 1080 on a desktop
GPU: the render thread's CPU work and the GPU's work together, with the
simulation, animation and streaming on their own threads, each also
finishing inside the frame period. The budget is split roughly as follows:

| Line | Budget (ms) |
| --- | ---: |
| Static world culling (frustum, LOD, occlusion) | 0.2 |
| Static world draw (buildings, terrain, streets) | 2.0 |
| Cars and props | 0.6 |
| Skinned people | 0.8 |
| Sun shadows | 1.5 |
| Sky, atmosphere, water | 0.6 |
| Post-processing | 1.5 |
| Interface | 0.2 |
| Render thread: encode and submit | 0.5 |
| Render thread: uploads | 0.4 |
| Main thread on the critical path | 0.5 |
| Reserve | 1.0 |

Check it with:

```sh
./target/release/eo-app --bench --check-max     # every path's median, p95 and worst frame under 10 ms
./target/release/eo-app --bench --check-budget  # every path's median under 10 ms
```

Timings are only meaningful on an otherwise idle machine: no build, no other
GPU program. A change that costs frame time should say how much, per bench
path, from matched runs with and without it (use the kill switches).

## Licences

The code is MIT licensed (see [LICENSE](../LICENSE)). The data and assets
the program reads keep their own licences, and the Rust dependencies are
permissively licensed; both are listed in
[THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md). OpenStreetMap-derived
data is ODbL 1.0, which is share-alike for derived databases.
