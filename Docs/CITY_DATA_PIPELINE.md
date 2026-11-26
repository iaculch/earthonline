# San Francisco city-data ingestion pipeline

Status: source policy in force; the staged pipeline below is a proposal.
The city files that ship today are listed in "What ships today".

Runtime: the native Rust build in `native/` (loaders in `native/eo-data`).

Geographic scope: City and County of San Francisco plus a low-detail Bay/horizon buffer

## Non-negotiable source policy

The shipped city must be reproducible from sources whose redistribution and
attribution requirements are recorded. Every downloaded snapshot gets a source
URL, retrieval time, upstream revision/date, license identifier, license URL,
SHA-256 digest, and any required attribution text.

Do **not** scrape, download, trace, photogrammetrically reconstruct, or train
from Google Maps, Google Earth, Street View, or their screenshots/tiles. Google
may be used by a human as a visual reference only where the applicable
[Google Maps/Google Earth Additional Terms](https://www.google.com/help/terms_maps/)
and [Google Maps Platform Terms](https://cloud.google.com/maps-platform/terms)
permit it. Do not place Google-derived coordinates, geometry, imagery, textures,
or cached screenshots in the asset pipeline.

Do not assume that a government website makes every linked item public domain.
The per-dataset metadata and any third-party credit must be checked at each
refresh.

## Approved primary sources

### City geometry and semantics: DataSF

The following portal records currently identify their data as
[Open Data Commons PDDL 1.0](https://opendatacommons.org/licenses/pddl/1-0/).
PDDL permits copying, modification, and distribution of the database. Preserve
the City attribution and portal metadata even where attribution is not a strict
PDDL condition; it provides provenance and avoids implying City endorsement.

| Use | Dataset | Important fields/notes |
| --- | --- | --- |
| Building massing | [Building Footprints (`ynuv-fyni`)](https://data.sfgov.org/d/ynuv-fyni) | Footprints plus 2010/LiDAR-derived ground and height statistics. Prefer `hgt_median_m`; record that the footprint source and some heights are historical. `p2010_z*` values are NAVD88 feet; `gnd_*_m`/`hgt_*_m` are metres. |
| Street graph base | [Streets – Active and Retired (`3psu-pn9h`)](https://data.sfgov.org/d/3psu-pn9h) | Daily-refreshed centerlines with stable Centerline Network Number (CNN), active status, and class code. Filter retired/private/paper streets deliberately rather than implicitly. |
| Sidewalk envelope | [Sidewalk Widths (2014) (`4g86-grxu`)](https://data.sfgov.org/d/4g86-grxu) | Useful for procedural sidewalk and curb offsets, but stale and incomplete. Negative/zero widths need an explicit fallback. |
| Signals | [Traffic Signals (`ybh5-27n2`)](https://data.sfgov.org/d/ybh5-27n2) | Signal/beacon inventory maintained by SFMTA; currently described as quarterly. It is not a phase/timing-plan feed. |
| Street vegetation | [Street Tree List (`tkzw-k3nq`)](https://data.sfgov.org/d/tkzw-k3nq) | Species, planting date, location, and caretaker data. Treat missing/old records as absence of knowledge, not proof of an empty planting bay. |
| Shore mask | [SF Shoreline and Islands (`rgcx-5tix`)](https://data.sfgov.org/d/rgcx-5tix) | Authoritative city/county shoreline mask for clipping land tiles; review its November 2023 format note on refresh. |
| Parcel/land-use joins | [Parcels – Active and Retired (`acdm-wktn`)](https://data.sfgov.org/d/acdm-wktn), [San Francisco Land Use (`c5ge-t6pj`)](https://data.sfgov.org/d/c5ge-t6pj) | Use for stable joins and procedural building archetypes. Never expose owner/person fields in runtime assets. Confirm the current record-level license when refreshing; the land-use record is presently marked CC0/PDD. |
| District grouping | [Analysis Neighborhoods (`p5b7-5n3h`)](https://data.sfgov.org/d/p5b7-5n3h) | Human-facing district labels only. Runtime streaming tiles remain a regular metric grid so district boundaries do not create load seams. |
| Terrain cross-check | [Elevation Contours (`rnbg-2qxw`)](https://data.sfgov.org/d/rnbg-2qxw) | Validation/reference layer, not the primary terrain surface. |

Use the portal metadata endpoint
`https://data.sfgov.org/api/views/<dataset-id>` as part of every refresh. For
large geospatial records, prefer the portal's bulk GeoJSON/geospatial export
over unbounded `$offset` pagination. Archive the original response before
normalization. Never make the game client depend directly on Socrata.

The shoreline asset's direct geospatial export is currently served from the
dataset's modifying view `txuc-3kzm`, not the public dataset id:

```text
https://data.sfgov.org/api/geospatial/txuc-3kzm?method=export&format=GeoJSON
```

The shipped `public/data/sf/sf-city.json.gz` was built from this endpoint,
records it in `meta.sources`, and carries the shoreline in the same local
metre frame as the OSM data so the game can draw the actual city/county
boundary.

### Terrain: USGS 3DEP

Use the [USGS National Map Downloader](https://apps.nationalmap.gov/downloader/)
to obtain the best available 3DEP DEM covering the city and the immediate
Marin/Oakland horizon buffer. Select a consistent product/resolution for the
entire build; do not mosaic arbitrary zoom levels at runtime.

USGS-authored data are generally public domain in the United States, but USGS
pages can contain separately credited material. Follow the
[USGS copyrights and credits policy](https://www.usgs.gov/information-policies-and-instructions/copyrights-and-credits),
retain product metadata, credit “U.S. Geological Survey,” and preserve the
USGS no-warranty/no-endorsement context. Do not use the USGS logo as an
endorsement badge.

### Shoreline, Bay elevation, and weather: NOAA

- Use the [NOAA Digital Coast Data Access Viewer](https://coast.noaa.gov/dataviewer/)
  for available coastal LiDAR/elevation coverage and source metadata.
- Cross-check shoreline vintages with the
  [NOAA National Shoreline Data Explorer](https://nsde.ngs.noaa.gov/).
- Seabed under the city grid: NOAA NCEI CUDEM 1/9 arc-second topobathymetric
  tiles (`ncei19_*`, NAVD88, [doi:10.25921/ds9v-ky35](https://doi.org/10.25921/ds9v-ky35)),
  kept as local build inputs outside the repository. They are merged into
  `sf-elevation.bin.gz`, read only where the 3DEP lidar has no ground (open
  water, or its hydro-flattened sea surface); tile hashes, citation and
  vertical status are in `sf-elevation.NOTICE.txt`. Not for navigation.
- Use the [NOAA Coastal Relief Model](https://www.ncei.noaa.gov/products/coastal-relief-model)
  only for distant bathymetric/horizon shaping; its resolution is not suitable
  for near-shore collision.
- Use the [National Weather Service API](https://www.weather.gov/documentation/services-web-api)
  for optional live observations/forecast state. Cache on a server with a
  descriptive `User-Agent`; never put an upstream secret in client code.

NOAA products are generally not copyrighted, but third-party material may be.
Keep per-product metadata and follow the [NOAA disclaimer](https://www.noaa.gov/disclaimer).
Credit NOAA/NCEI/NGS or NWS as appropriate and do not imply endorsement.

### Roads, POIs, access, and turn restrictions: OpenStreetMap

OSM can fill semantics not present in the City centerline layer: lanes, access,
one-way state, turn restrictions, crossings, addresses, selected POIs, and
some transit infrastructure. Download a versioned Northern California extract
from [Geofabrik](https://download.geofabrik.de/north-america/us/california/norcal.html)
and spatially clip it offline. Do not bulk-load through the public Overpass API.

OpenStreetMap data are licensed under
[ODbL 1.0](https://opendatacommons.org/licenses/odbl/1-0/). Display
“© OpenStreetMap contributors” with a link to
[openstreetmap.org/copyright](https://www.openstreetmap.org/copyright), and
follow the [OSMF attribution guidelines](https://osmfoundation.org/wiki/Licence/Attribution_Guidelines).
If an OSM-derived database is publicly distributed or used to produce a
substantial extract, satisfy the ODbL share-alike/source-offer obligations.

Keep OSM-derived tables in a separately versioned `osm-derived` artifact. Do
not silently merge them into a purportedly PDDL-only City database. The
rendered game can consume both layers; a merged routable graph must be treated
as ODbL unless legal review establishes otherwise.

### Transit schedules and live vehicles

- Static Muni schedule/route geometry: [SFMTA GTFS page](https://www.sfmta.com/reports/gtfs-transit-data)
  and its [current GTFS ZIP](https://muni-gtfs.apps.sfmta.com/data/muni_gtfs-current.zip).
- Regional/Muni GTFS-Realtime: [511 SF Bay Open Transit Data](https://511.org/open-data/transit).
  It provides trip updates, vehicle positions, and alerts, requires an API
  token, and currently documents a default rate limit of 60 requests per hour.

The SFMTA download page does not itself state a general redistribution license.
The 511 portal requires acceptance of its current Data Agreement/terms.
Therefore, archive feed metadata and use transit data only after the current
terms have been reviewed. Keep 511 tokens server-side. For an offline shipped
simulation, derive anonymized schedules and route patterns from a dated,
approved snapshot; for “live” mode, proxy and cache the feed rather than
redistributing the raw service.

### Photographic reference

Use self-shot photography or per-file-cleared imagery. Wikimedia Commons may
be used only after recording each file's author, source URL, exact license,
attribution, and share-alike requirements. A category-wide assumption is not
enough. Do not turn reference photos into facade textures unless the license
permits derivative and commercial use.

## Reproducible ingestion stages

1. **Acquire and lock.** Download into an immutable, date-stamped raw snapshot.
   Generate `source.json` and SHA-256 for every file. Abort if metadata has no
   recognized license or has changed since the previous approved snapshot.
2. **Normalize.** Convert vectors to GeoPackage/GeoParquet and rasters to
   tiled GeoTIFF/COG. Preserve source identifiers (`sf16_bldgid`, CNN, OSM
   IDs, GTFS IDs) and source timestamps.
3. **Project.** Use EPSG:26910 (NAD83 / UTM zone 10N, metres) for offline
   geometry. Convert to a local origin centered near `37.7749, -122.4194`
   for the runtime, one unit per metre. Never render raw longitude/latitude.
4. **Reconcile vertical datums.** Record horizontal CRS, vertical datum, unit,
   and geoid model per source. Convert terrain/building elevations to one
   declared runtime datum (recommended NAVD88 metres) before creating meshes.
   Treat Bay water level as a separately documented tidal datum/animation
   offset, not as an unexplained `y = 0`.
5. **Build terrain and shore.** Hydrologically/visually clean the DEM, clip land
   with the City shoreline, create a separate Bay surface, and generate
   watertight terrain skirts. Do not flatten San Francisco grades to simplify
   driving.
6. **Build structures.** Repair footprint topology, calculate height from
   approved height fields, extrude, and tag confidence. Use archetype fallback
   heights only when no measured height survives validation. Landmark models
   remain authored assets with their own source/license manifest.
7. **Build mobility graphs.** Snap City CNN endpoints within a small,
   documented tolerance; add OSM one-way/access/turn semantics; derive lanes
   from road class/width only when the source lacks them. Keep pedestrian,
   cycling, transit, and vehicle graphs distinct but cross-linked at legal
   transfer nodes.
8. **Build props and ecology.** Join signals and trees spatially, preserving
   species/confidence/source date. Procedural objects must be seeded by stable
   source IDs so a rebuild does not visibly reshuffle the city.
9. **Tile and optimize.** Cut all layers on the same 384 m EPSG:26910 grid,
   with a 16 m build buffer and deterministic ownership at tile borders.
   Generate GLB visual meshes, compact binary navigation/traffic graphs,
   simplified collision meshes, and three LODs. Quantize positions relative
   to each tile origin to avoid float jitter.
10. **Validate, publish, and attribute.** Run the checks below, write a
    versioned manifest, and publish only immutable hashed files. Generate the
    in-game credits from source metadata rather than maintaining a second
    hand-written attribution list.

Raw source data stays outside the repository and outside every published
folder; only the derived files below ship.

## What ships today

The native build reads these tracked files from `public/data/sf/` (loaders
in `native/eo-data/src/`). Each has a `*.NOTICE.txt` beside it with its
source, retrieval, digests and required attribution, except
`sf-city.json.gz`, which carries the same under `meta.sources`.

| File | Contents | Licence |
| --- | --- | --- |
| `sf-city.json.gz` | Roads with lanes, speeds and sidewalk widths, building footprints and massing, signals, shoreline and city boundary | ODbL 1.0 (OSM) with PDDL 1.0 (DataSF) |
| `sf-footprints.json.gz` | Citywide DataSF footprints with LiDAR heights, where OSM has none | PDDL 1.0 |
| `sf-footprint-supplement.json` | DataSF footprint records keyed to the hand-built buildings | PDDL 1.0 (DataSF footprints and assessor roll) |
| `sf-elevation.bin.gz` | 8 m ground and seabed grid, NAVD88 | Public domain (USGS 3DEP, NOAA CUDEM) |
| `sf-land-cover.bin.gz` | ESA WorldCover classes for unmapped ground | CC BY 4.0 |
| `sf-lots-parks.json.gz` | Car parks, green areas, inland water | ODbL 1.0 |
| `sf-map-citywide.json.gz` | Map cartography, piers, place names | ODbL 1.0 |
| `sf-storm-drains.json.gz` | Gutter storm drains | PDDL 1.0 |
| `building-metadata/v1/`, `v1-pack/` | Ground-floor shop categories per tile; inputs in each `index.json` | PDDL 1.0, ODbL 1.0, CC0 1.0 |

Two measured tables derived from USDA NAIP aerial imagery (public domain)
ship in `native/assets/`: `roof-colours-v1.bin.gz` and
`ground-green-v1.bin.gz`. The imagery itself stays outside the repository;
`native/tools/fetch-aerial.mjs` fetches it and `eo-kit`'s `roof_survey`
example measures it.

The NOTICE files name the scripts that produced each file. Those scripts
belonged to the earlier browser toolchain and are not in this repository;
the NOTICE records (sources, digests, method) remain the provenance. A
rebuild of any file needs a new, reproducible builder that writes the same
kind of NOTICE.

### Sydney: files built in this repository

Sydney is the second city the engine defines (`--city sydney`,
`eo_data::city::SYDNEY` in `native/eo-data/src/city.rs`; see "The city" in
[native/README.md](../native/README.md)). It ships no content pack, so it
runs on the files below alone, with no drawn streets and nothing of San
Francisco's.

`public/data/sydney/` is built by `scripts/world-data/build-city.py` and
`scripts/world-data/build-terrain.py` from
raw inputs pinned in `scripts/world-data/cities/sydney.sources.lock.json`
(URL, size, SHA-256 and retrieval date of each; a builder refuses any other
file). The city's extent and projection centre are one tracked config,
`scripts/world-data/cities/sydney.json`, which also lists by OpenStreetMap
id the outlines that are structures, not buildings. Raw inputs stay under the
git-ignored `external/world-data/sydney/raw/`. How to rebuild and how to
move to a newer extract are in
[public/data/sydney/README.md](../public/data/sydney/README.md).

A drawn-street contract is built from the city file alone by
`scripts/world-data/build-streets.py` (its rules and table ids are in
`scripts/world-data/eo_citydata/street-contract-rules.json`; see "Building
a city's contract" in [native/README.md](../native/README.md)). With
`--city sydney --write` it writes `public/data/sydney/sydney-street-city.json.gz`
and its NOTICE: the at-grade vehicle streets, with every rule that leaves a
way undrawn counted in the NOTICE. Every width it writes is an estimate
from the standards table. The sources lock is not changed by it: the
contract's source is the extract the lock already pins.

One tracked file outside `public/data/` is derived from these two:
`native/shots/sydney-walk.json`, the tracked walk route (George Street
through the walk corridor), written by `cargo run --release -p eo-player
--example walk_route` from the city file and the contract's plan. The same
command writes its NOTICE, `native/shots/sydney-walk.NOTICE.txt` (source,
licence, attribution, the digest of each tracked input and of the route),
and `scripts/verify/verify-city-data.py --city sydney` checks that NOTICE
with the ones of the data folder and fails when a tracked route has none.
`cargo test --release -p eo-player --test sydney_first_walk` holds the
route and the NOTICE byte for byte to what that command writes, so neither
can be edited by hand or go stale unseen. Rebuild both after either file
is rebuilt.
`scripts/verify/score-street-contract.py` measures such a file against San
Francisco's frozen contract and has no pass mark.

Two more files of `public/data/sydney/` are named by the engine
(`eo_data::CityId::landmarks_file`, `structures_file`) and built by
`scripts/world-data/build-landmarks.py --city sydney --write`, which runs
last because it reads the city file, the elevation grid, the street
contract and the pier file (each checked against its own NOTICE) and the
pinned extract through the city builder's region cache:
`sydney-structures.json.gz`, the bridge ways the contract leaves out and
a partition keeps, as separated segments in the contract's layout, and
`sydney-landmarks.json.gz`, the harbour bridge, the Opera House, the quay
and the station on the viaduct. Every figure is an OpenStreetMap tag, an
entry of the street-standards table, or INFERRED by a formula of
`scripts/world-data/eo_citydata/landmark-rules.json` whose constants are
tags, measurements of cleared geometry, table ids or structural integers;
nothing is a survey, and what a rule cannot give is left out and counted.
They are read only behind the opt-in `--city-landmarks`, off by
default: the harbour bridge's pylons are built from the landmarks file's
`bridge`, whose `held` block holds its deck and arch, none of either
built (native/README.md, "Fix round after the final review" and "The
harbour bridge"), the road decks from the
structures file's segments (native/README.md, "The road decks") and the
Opera House from the landmarks file's `operaHouse` (native/README.md,
"The Opera House") and the quay edge's pier decks from its `quay`, whose
wall is held out, none built, because the engine's drawn ground does not
agree with it (native/README.md, "The quay edge")
([public/data/sydney/README.md](../public/data/sydney/README.md),
"Landmarks and structures").

| File | Contents | Licence |
| --- | --- | --- |
| `sydney-city.json.gz` | Roads, footways and steps, rail ways, traffic-signal nodes, sidewalks, crossings, street points and the land boundary of the first extent (the city centre, Central station to Milsons Point); every OpenStreetMap building of the extent with its outline, tags and, where something states it, a height and the rule that gave it (`heightSource`), plus the `building:part` records, kept and not drawn, and `nonBuildingOutlines`: the outlines tagged as buildings that are not (canopies, ships, and the Harbour Bridge pylon outlines the city config lists by id), kept out of the buildings and drawn by nothing | ODbL 1.0 (OSM) |
| `sydney-street-city.json.gz` | The drawn-street contract built from `sydney-city.json.gz`: its at-grade vehicle streets as centreline segments with a cross-section whose widths are **estimated** from the street-standards table, the signalised junctions (positions inferred) and the crossings. Sydney's definition names it, so the engine builds Sydney's streets from it | ODbL 1.0 (OSM) |
| `sydney-structures.json.gz` | The grade-separated road segments the contract leaves out and a partition keeps (146 of 370 bridge and tunnel ways, and 30 at-grade pieces between them), separated, in the contract's layout, widths **estimated**; read only behind the opt-in `--city-landmarks`, for the road decks | ODbL 1.0 (OSM) |
| `sydney-landmarks.json.gz` | The harbour bridge, the Opera House, the quay's shore edge and piers, the station on the viaduct: outlines and tags, with heights **inferred** on the estimated ground by stated rules; its bridge, its Opera House and its quay are read only behind the opt-in `--city-landmarks` | ODbL 1.0 (OSM); heights from the elevation grid's sources |
| `sydney-lots-parks.json.gz` | Green areas (parks, gardens, pitches, woods, scrub), car parks and inland standing water | ODbL 1.0 (OSM) |
| `sydney-map-citywide.json.gz` | Piers, wharves and breakwaters: the `piers` and `pierLines` layers of the citywide map, and no other layer of it | ODbL 1.0 (OSM) |
| `sydney-elevation.bin.gz` | 8 m grid of the extent plus 1,500 m, AHD: a seabed from the Sydney Harbour 10 m bathymetry compilation in every water cell, and in every land cell a ground that is **estimated** from a 30 m surface model with buildings and trees in it, not surveyed | Copernicus DEM licence (GLO-30), CC BY 3.0 (bathymetry), ODbL 1.0 (land and water split, building outlines) |
| `sydney-land-cover.bin.gz` | ESA WorldCover classes for unmapped ground, cut to the elevation grid | CC BY 4.0 |

One tracked input is made by hand, not built:

| File | Contents | Source and status |
| --- | --- | --- |
| `scripts/world-data/cities/sydney.tall-buildings.json` | The tallest buildings of the extent matched to their OpenStreetMap outlines; a row's roof height, where it has one, is read before the OpenStreetMap height tags when `sydney-city.json.gz` is built | Hand-made. Its only figures are two roof heights from OpenStreetMap height tags (ODbL 1.0). No published height is in it: the rows were chosen with the help of Wikipedia's "List of tallest buildings in Sydney", which is not a cleared source, and the figures once read from that list were taken out. The builder refuses a row with a published height until the owner clears a source |

A building's height comes from the table, then the outline's own height
tag, then the height tag of a `building:part` within the outline; where
none states one the record has no height and the loader applies its own
fallback, so no storey height is in the builder or the file. The counts by
rule and the table's SHA-256 are in `sydney-city.NOTICE.txt`.

Sydney's ground has no cleared survey behind it yet. The grid's land
heights are an estimate from Copernicus GLO-30, a radar surface model:
roofs and tree canopy are taken off by rule, and under the towers of the
centre the ground is carried in from the open land around them.
`sydney-elevation.NOTICE.txt` states the method, every assumed number and
the named spot heights the built grid was held against, hits and misses
alike. A cell is land or water by the engine's own shoreline rule on the
city file's rings, so the grid and the rings agree in every cell
(`native/eo-water/tests/sydney_terrain.rs`). No NSW Spatial Services
elevation data is in any tracked file: whether a heightmap derived from it
may be published is not settled.

Verification, from the repository root:

```sh
python3 -I scripts/verify/verify-city-data.py --city sydney          # or: npm run verify:city-data -- --city sydney
python3 -I scripts/verify/verify-city-data.py --city sf --report-only
```

The script checks every NOTICE's `Output sha256` (and the digest of what
is inside the gzip, where the NOTICE records one) against the file beside
it, that every data file has a NOTICE, that each `Source sha256` is a
digest the sources lock pins, and each raw input present under
`external/world-data/<city>/raw/` against the lock. It writes nothing: a
digest is written only by the builder that made the file. Sydney must
pass. San Francisco's notices come from the earlier toolchain and three
records there are stale (the digest of `sf-footprint-supplement.json`, no
`Output sha256` for `sf-map-citywide.json.gz`, and that notice's digest of
`sf-lots-parks.json.gz`), so San Francisco is run with `--report-only`
until its notices are regenerated by a builder.

The Rust tests that read the pack: `cargo test --release -p eo-data`
(`sydney_city`, `sydney_terrain`, `sydney_real_data`), `-p eo-water`
(`sydney_shoreline`, `sydney_terrain`), `-p eo-landmarks`
(`sydney_areas`) and `-p eo-app --test sydney_city`.

The OpenStreetMap input is a dated regional extract, not the Overpass API.
The land boundary is derived from OpenStreetMap water polygons, because
there is no coastline inside the harbour; the rule is in the README above
and in `scripts/world-data/eo_citydata/shoreline.py`.

## Streaming in the native build

The native build tiles the city at load time rather than from a published
tile manifest: streets, kit buildings, props and the collision world in
128 m tiles, terrain in 256 m tiles, far buildings in 256 m cells and
2,048 m districts. A published, hashed tile manifest (one index, regular
metric tiles, per-tile levels of detail, graphs and colliders, source ids
per tile) remains the target for coverage beyond San Francisco.

Runtime policy for streaming:

- Load terrain/shore and the nearest level first, then the traffic graph,
  then buildings and props.
- Prioritize what the camera can see and the next route corridor, not only
  radial distance.
- Maintain an inner fully simulated radius, a larger visual-only radius, and a
  distant impostor/horizon radius.
- Keep a hysteresis band to avoid load/unload thrash.
- Enforce explicit CPU/GPU/texture and per-frame upload budgets. Never let
  streaming mutate authoritative graph IDs.
- Cross-tile agents hand off by stable portal/node ID. If the destination tile
  is unavailable, hold or reroute them; do not teleport visibly.

## Required validation gates

### Legal and provenance

- Every artifact traces to one or more locked source records and SHA-256 values.
- Every source has a recognized license, attribution string, retrieval date,
  and approval state.
- The generated credits contain City, USGS, NOAA, OSM, transit, and per-asset
  attribution where those sources are present.
- No Google URL, tile, screenshot, cache, coordinate trace, or derived asset is
  present in raw snapshots, `public/`, build caches, or training/reference manifests.
- OSM-derived databases remain labeled ODbL and can be offered in the form
  required by the license.

### Geometry and geography

- CRS axis order, units, and runtime origin are asserted in automated tests.
- No NaN/Infinity, invalid rings, self-intersections, zero-area footprints,
  inverted normals, or degenerate triangles.
- Building footprint/terrain penetration is within 0.25 m for the 99th
  percentile; no building floats more than 0.15 m at an entrance sample.
- Cross-tile border vertices and road nodes agree within 1 cm.
- Shoreline is closed; no land triangles extend into the Bay beyond the
  selected shoreline tolerance.
- Height sanity checks flag buildings below 2.2 m, implausible height spikes,
  and datum/unit mistakes. Compare known landmarks against surveyed/reference
  heights as regression fixtures.

### Routing and simulation

- Every active drivable CNN segment has a valid direction, class, length, and
  connected endpoint or an explicitly classified dead end.
- One-way/access/turn restrictions survive tiling. Run graph reachability from
  every district and flag isolated components.
- Signal inventory joins report match/unmatched/ambiguous counts; no phase plan
  is invented and labeled as authoritative.
- Sidewalk graphs have crosswalk links, curb transitions, and no path through
  building footprints or deep water.
- GTFS shapes/stops remain within tolerance of the street/rail network and all
  trips reference valid routes, services, and stop sequences.

### Runtime and visual quality

- Automated fly-throughs detect missing tiles, visible cracks, LOD oscillation,
  floating props, z-fighting, and origin jitter.
- Test representative steep grades (Nob Hill), dense towers (Financial
  District), irregular waterfront (Embarcadero), low-rise grids (Sunset), and
  bridge approaches.
- Record cold-load, steady-state, and worst-case budgets: tile latency, draw
  calls, triangles, texture and GPU memory, graph handoff latency, and frame
  time against the 10 ms frame budget (`eo-app --bench`).
- Compare fixed camera fixtures to rights-cleared reference photography. Visual
  review does not replace positional/height validation, and no automated
  comparison approves a quality bar ([VISUAL_QUALITY_GATE.md](VISUAL_QUALITY_GATE.md)).

## Prioritized backlog

1. **P0 — Source lock and legal gate:** implement `sources.lock.json`, metadata
   fetch, license allow-list, hashes, generated attribution, and the explicit
   Google-derived-data rejection check.
2. **P0 — Terrain/shore prototype:** ingest one USGS DEM plus DataSF shoreline,
   reconcile NAVD88 metres, and stream a 3 × 3 tile test across Nob Hill to the
   Embarcadero.
3. **P0 — Building tile prototype:** ingest `ynuv-fyni`, validate measured
   heights, emit deterministic LOD GLBs and simple collision, and quantify
   height/date confidence in runtime metadata.
4. **P0 — Authoritative traffic graph:** build CNN topology, add OSM access and
   turn restrictions in a clearly ODbL artifact, then prove cross-tile vehicle
   handoff on steep grades.
5. **P1 — Sidewalk/crossing graph:** combine sidewalk widths, street geometry,
   crossings, grades, and building entrances; test wheelchair/step constraints
   separately from general pedestrian routes.
6. **P1 — Transit:** approve current SFMTA/511 terms, snapshot GTFS, proxy
   GTFS-RT, and bind vehicles to route-constrained simulation rather than raw
   GPS interpolation.
7. **P1 — Signals and curb systems:** spatially join signal inventory, parking,
   stops, and loading zones; maintain authored/simulated timing plans as a
   separate non-authoritative layer.
8. **P1 — Vegetation and street furniture:** seed species-appropriate tree
   assets by stable tree IDs and add confidence-aware procedural infill.
9. **P2 — District art pass:** rights-clear photographic references and author
   reusable material/archetype libraries for distinct neighborhoods. Do not
   bake restricted reference imagery into textures.
10. **P2 — Live conditions:** add cached NWS weather and reviewed 511 feeds
    behind resilient server adapters, with deterministic offline fallbacks.
11. **P2 — Full-city performance certification:** run the validation suite,
    visual fixture comparisons, accessibility checks, and minimum-device frame
    budgets before calling the full-city build shippable.
