# Sydney data

The files in this directory are tracked in Git and are the Sydney city the
game loads with `--city sydney` (the city is defined in
`native/eo-data/src/city.rs`). Unlike San Francisco's, every file here is
rebuilt by a script in this repository from raw inputs pinned by digest.
Keep the NOTICE files with the data when you redistribute it.

The extent is a first window on the city centre, from Central station north
to Milsons Point (latitude -33.890 to -33.842, longitude 151.185 to 151.232),
so both ends of the Harbour Bridge are inside. It is set in
`scripts/world-data/cities/sydney.json`, with the projection centre
(-33.866, 151.2085). Coordinates are local metres, x east and z south, real
size (ground scale 1.0).

| File | What it is | Licence | Notice |
| --- | --- | --- | --- |
| `sydney-city.json.gz` | Roads, footways, steps and paths, rail ways, traffic-signal nodes, separately mapped sidewalks and crossings, street points, the land boundary, and the buildings with their footprints and stated heights, in local metres | ODbL 1.0 (© OpenStreetMap contributors) | `sydney-city.NOTICE.txt`; sources in `meta.sources` |
| `sydney-street-city.json.gz` | The drawn-street contract: the at-grade vehicle streets of `sydney-city.json.gz` that its selection rules leave drawn (4,684 of 5,564 ways; the NOTICE counts each rule) as centreline segments with a cross-section, the signalised junctions and the crossings. **Every width is an estimate, not a survey.** The engine builds Sydney's streets from it (see Drawn streets below) | ODbL 1.0 (© OpenStreetMap contributors) | `sydney-street-city.NOTICE.txt` |
| `sydney-structures.json.gz` | The grade-separated road segments the street contract leaves out and a partition keeps: 146 of the 370 bridge and tunnel ways and 30 at-grade pieces between them, as separated segments in the contract's layout. **Every width is an estimate.** The engine reads it behind the opt-in `--city-landmarks` and builds road decks from it (see Landmarks and structures below) | ODbL 1.0 (© OpenStreetMap contributors) | `sydney-structures.NOTICE.txt` |
| `sydney-landmarks.json.gz` | The harbour bridge (outlines, pylon parts, carried ways, a deck top, arch chords), the Opera House (podium and shell rings), the quay's shore edge and piers, and the station on the viaduct. **Every height that is not an OpenStreetMap tag is inferred on an estimated ground; nothing is a survey.** Its `bridge` is read behind the opt-in `--city-landmarks` (its `held` block holds the deck and the arch, so the pylons alone are drawn and made walls, each tower on its base's whole mapped ring; the deck is no floor and its carried carriageways are not among the road decks); its `operaHouse` is read behind the same opt-in (the podium and the 86 shells with a rise, drawn in place of the record's kit block; `--no-opera-house` gives the block back); the station record is read by a test that lists what stands in a deck; its `quay` is read behind the same opt-in (the 5 piers with a deck height as solid decks; `--no-quay-edge` leaves them out; its shore edge selects 356 of 404 pieces for a wall, and the wall is held out, none built, because the engine's drawn ground does not agree with it) | ODbL 1.0 (© OpenStreetMap contributors); heights from the elevation grid (Copernicus DEM licence, CC BY 3.0) | `sydney-landmarks.NOTICE.txt` |
| `sydney-lots-parks.json.gz` | Green areas (parks, gardens, pitches, woods, scrub), car parks and inland standing water | ODbL 1.0 (© OpenStreetMap contributors) | `sydney-lots-parks.NOTICE.txt` |
| `sydney-map-citywide.json.gz` | Piers, wharves and breakwaters: the pier layers of the citywide map, and nothing else of it | ODbL 1.0 (© OpenStreetMap contributors) | `sydney-map-citywide.NOTICE.txt` |
| `sydney-elevation.bin.gz` | Ground and seabed on an 8 m grid, in metres above the Australian Height Datum. **The ground is an estimate, not a survey** (see Elevation below) | Copernicus DEM licence (ground), CC BY 3.0 (seabed), ODbL 1.0 (land and water split, building outlines) | `sydney-elevation.NOTICE.txt`; sources in the file's header |
| `sydney-land-cover.bin.gz` | ESA WorldCover 10 m land-cover classes over the elevation grid | CC BY 4.0 | `sydney-land-cover.NOTICE.txt` |

Files derived from OpenStreetMap are Derivative Databases under the Open
Database License 1.0 (https://opendatacommons.org/licenses/odbl/1-0/). Any
public use must keep the "© OpenStreetMap contributors" attribution and share
derivative databases under the ODbL.

## Rebuilding

Python 3, standard library only. From the repository root:

```sh
python3 -I scripts/world-data/fetch-sources.py --city sydney   # raw inputs into external/world-data/sydney/raw/
python3 -I scripts/world-data/build-city.py --city sydney      # the three .json.gz files, each with its NOTICE
python3 -I scripts/world-data/build-terrain.py --city sydney   # elevation and land cover, each with its NOTICE
python3 -I scripts/world-data/build-streets.py --city sydney --write     # the drawn-street contract (Drawn streets below)
python3 -I scripts/world-data/build-landmarks.py --city sydney --write   # landmarks and structures (below), last: it reads the others
```

`build-terrain.py` reads the land rings from the built `sydney-city.json.gz`
and records that file's digest in the elevation header and NOTICE, so it
runs second, and again whenever the city file changes (even where the
heights come out the same).

Besides the raw inputs, `build-city.py` reads two tracked files: the
tall-building table (below) and `native/eo-street/data/street-options.json`,
for the one value `meta.streetDesign.roadSurfaceLift`. The city file's
NOTICE records the digest of each, so a change to either changes the file.

`fetch-sources.py` downloads each raw input named in
`scripts/world-data/cities/sydney.sources.lock.json` and checks its size and
SHA-256 against the lock. Each builder checks them again before it reads
anything and refuses a file that differs. Raw inputs are never committed;
`external/` is git-ignored. Where Python has no certificate store, point
`SSL_CERT_FILE` at a bundle; TLS verification is never turned off.

The same inputs give the same bytes: nothing reads the clock, keys are
sorted, the gzip header carries no name or time. Each NOTICE records the
SHA-256 of the gzip file and of the JSON (or binary container) inside it. The inner digest holds on
any machine; the gzip digest holds wherever the zlib library compresses the
same way (it is the one to compare first, and the inner digest settles a
difference).

After a rebuild, run the tests that read the files:

```sh
cd native
cargo test --release -p eo-data --test sydney_city
cargo test --release -p eo-water --test sydney_shoreline
cargo test --release -p eo-landmarks --test sydney_areas
cargo test --release -p eo-data --test sydney_terrain
cargo test --release -p eo-water --test sydney_terrain
```

`build-city.py --only city` (or `lots-parks`, `map-citywide`) builds one
file. They share the land boundary, so build them together before a commit.

## Re-pinning the OpenStreetMap extract

The OpenStreetMap input is a regional extract
(`https://download.bbbike.org/osm/bbbike/Sydney/Sydney.osm.gz`). Its
publisher replaces the file under the same address with a newer one about
weekly, so the address alone does not name the bytes: the lock does. Once
the publisher has replaced the file, `fetch-sources.py` reports that the
server's file differs, keeps it aside as `Sydney.osm.gz.rejected` and uses
nothing of it. Then either:

- put the pinned file (the one whose SHA-256 the lock and the NOTICE record)
  at `external/world-data/sydney/raw/osm/Sydney.osm.gz` and build; or
- move to the newer extract, which changes the data:

  ```sh
  python3 -I scripts/world-data/fetch-sources.py --city sydney --pin osm-extract --refresh
  python3 -I scripts/world-data/build-city.py --city sydney
  ```

  `--pin` writes the new size, digest and retrieval date into the lock (the
  only way a digest gets there; none is typed by hand). Commit the lock, the
  rebuilt files and their NOTICE files together, and read the builder's
  shoreline self-check and the two tests above before you do: a new extract
  is new data.

## Elevation

`sydney-elevation.bin.gz` is the container the game reads for any city
(`ElevationGrid` in `native/eo-data/src/lib.rs`): a JSON header, then two
planes of centimetres above the vertical datum. The grid is the whole 8 m
cells inside the extent plus 1,500 m, the reach of the land rings. Each cell
has one plane: a ground height if the engine's shoreline rule calls the
cell's centre land on the city file's rings, a seabed height if not. The
grid and the rings therefore agree in every cell, and
`native/eo-water/tests/sydney_terrain.rs` checks it through the engine's own
oracle.

**The datum** is the Australian Height Datum, whose zero is mean sea level
(1966 to 1968, at thirty tide gauges), so the header's `mslAboveDatumM` is 0.
The seabed is in AHD as published. The ground comes from heights above the
EGM2008 geoid and is taken as AHD with no conversion; the difference is
small beside the ground's own error.

**The ground is an estimate.** No surveyed terrain of Sydney is cleared for a
tracked file yet, so the ground is made from Copernicus GLO-30, a 30 m radar
surface model that includes buildings and trees. The builder takes roofs
(from the OpenStreetMap buildings) and tree canopy (from the land cover) off
each pixel, trusts the open pixels, lets the others in by how plausible they
are, and never lets the ground stand above the surface. Under the towers of
the centre the pixels say almost nothing about the ground; a ridge or a
valley wholly under tall buildings is not in the file. The NOTICE gives the
method, every assumed number and the result at named spot heights that were
written into `scripts/world-data/cities/sydney.json` before the first build.
A spot the grid misses keeps its place there with a `miss` note.

**The seabed** is the Sydney Harbour 10 m compilation (Wilson and Power,
2018), read only where the compilation is itself below the water; water
cells it does not sound (under wharves, mostly) take the depth of their
neighbours. It is not for navigation.

**A local-only variant.** The same compilation also carries land heights,
drawn from lidar that this project has not cleared for a tracked file.
`build-terrain.py --city sydney --local-ground` writes a second grid that
uses them, to the git-ignored `external/world-data/sydney/local/`, with a
`localOnly` line in its header. It is for looking at on your own machine.
Never copy it into this directory and never commit it. Reading the NSW
Spatial Services 5 m model directly is not built.

`sydney-land-cover.bin.gz` is ESA WorldCover's pixels, unchanged, cut to the
elevation grid and two pixels more on each side (`LandCover` in the same
Rust file).

## What `sydney-city.json.gz` holds

The schema is the one the loaders read for San Francisco
(`native/eo-data/src/lib.rs`, `sim_source.rs`), with these differences, all
recorded in the file's `meta`:

- **Roads** are cut cleanly at the extent. A way left in one piece keeps its
  OpenStreetMap way id; further pieces of a way cut in several are
  `<way id>-p<n>`. `highway` classes San Francisco's file never had are kept
  as they are: `steps`, `corridor`, `track`, `bridleway`, `busway`. The
  loaders keep any class and draw only the vehicle classes.
- **Tags are OpenStreetMap's, copied through.** `maxspeed` is verbatim (a
  bare number is km/h). `lanes` is present only where the way is tagged;
  there is no class default. `oneway` is `true`, `-1` or `false`.
  `junction` is carried on the record. `sidewalk` is the tag, or folded from
  `sidewalk:left` / `:right` / `:both`, which are carried too. `bridge` and
  `tunnel` are true for any value but `no`, except `tunnel=building_passage`
  (a way through a building at street level). Other way tags are in
  `meta.streetDesign.wayTags` and `laneTags`.
- **No street dimension is in the file.** The one street value the schema
  requires, `meta.streetDesign.roadSurfaceLift`, is read by the builder from
  the game's own street options (`native/eo-street/data/street-options.json`).
- **The land boundary** is built, not downloaded: inside Sydney Harbour
  OpenStreetMap has no coastline, so the land is the extent grown by 1,500 m
  (the engine's water apron) minus the union of the open-water polygons:
  `natural=water` with `water=harbour`, `river` or `canal`, or with
  `tidal=yes`; `natural=bay`; `natural=strait`. Every other water feature
  (ponds, lakes, fountains, pools, graving docks) stays land in this file.
  Islands are their own rings (Goat Island, Fort Denison). The straight
  edges on the sides of the grown extent are cuts, not shore. The features
  used are listed in `meta.shoreline.features`.
- **Not built** (listed in `meta.notBuilt`): the DataSF-derived blocks San
  Francisco has (sidewalk-width survey, civic street attributes, an agency
  signal inventory); street composition sized from a standards table;
  pedestrian squares mapped as areas; shop and cafe tenancy inside
  footprints. Wharves and piers are over water in the land rings: their
  outlines are in `sydney-map-citywide.json.gz`, and no deck is land here.
  Canopies, ships and the Harbour Bridge's pylons are not buildings: their
  outlines are in `nonBuildingOutlines` and nothing draws them (see
  Buildings).

## Buildings

`detailBuildings` holds every OpenStreetMap building with a point inside its
outline inside the extent, whole (a building is never cut), less the
outlines that are not buildings (below). The fields are
the ones San Francisco's records carry (`id`, `name`, `addr`, `building`,
`amenity`, `area`, `centroid`, `points`, and `levels`, `height`, `layer`,
`location` where they apply). A way keeps its OpenStreetMap way id; a
multipolygon's outline is `r<relation id>`.

**A height is written only where something states it**, and `heightSource`
on the record says what:

1. `override`: a roof height in the tall-building table (below), which is
   itself an OpenStreetMap height tag.
2. `osm:height`: the outline's own `height` tag. `osm:part-height`: the
   `height` of a `building:part` within the outline, where that is greater.
   Mappers put a tower's height on the part and the podium's on the
   outline. A part's height counts only where the parts reaching 0.9 of it
   cover at least a tenth of the outline, so a spire or a clock tower does
   not lift the whole footprint to its tip (`meta.buildings.partHeightsRefused`
   lists what that refused).
3. No `height` key. The game's loader then applies its own fallback
   (`resolve_height` in `native/eo-data/src/lib.rs`: `levels`, else a
   default by footprint area), so that rule stays in one place. No storey
   height is typed in the builder.

`levels` is the greatest `building:levels` of the outline and of the parts
within it, absent where none is tagged.

**No published height is read.** No published source of building heights is
cleared, so every height in the file is an OpenStreetMap tag. A tower with
no height tag stands at the loader's fallback from its `levels`, which can
be tens of metres off either way (`meta.buildings.tallBuildingTable.rows`
shows what each named tower got).

**A site is not a tower.** An outline tagged `building=construction` is kept
as a record with no `height` and no `levels`, whatever is tagged on it or on
its parts: those tags describe the planned building, and the loader would
draw it at full height over the whole site. The loader's default by
footprint area applies. `meta.buildings.underConstruction` lists each such
record with what was withheld. A building finished since the extract was
made stays low until the extract is moved forward.

**A canopy, a ship or a bridge pylon is not a building.** Some outlines
tagged `building=*` are not buildings the game should draw as a storeyed
block, and the builder keeps them out of `detailBuildings`:

- by tag: `building=roof` (292: canopies, awnings, platform and wharf
  shelters, which are a cover with open air under it) and `building=ship`
  (4: museum vessels at their berths);
- by id: the outlines listed under `structuresNotBuildings` in
  `scripts/world-data/cities/sydney.json`, for structures no tag tells from
  a building. Two today: the Harbour Bridge's south and north pylon outlines
  (OpenStreetMap ways 382401361 and 156584774, each `building=yes` with a
  height tag). The builder refuses a row whose id or name the extract does
  not have.

Each is written, with a building record's fields and a `why` (`tag` or
`listed`, with the row's `reason`), to `nonBuildingOutlines`, which no
loader reads. Its `height` and `levels` are what the tags state; a
`building:part` within it keeps it as `of`. **Nothing draws them yet:** the
pylon sites at Dawes Point and Milsons Point are bare ground until a bridge
generator builds the bridge, the canopies are absent, and the ships' berths
are open water. `meta.buildings.notBuildings` has the rule and the counts.
The Opera House, the stadium, the grandstands and the construction sites
are buildings and stay records. The ground estimate (Elevation above) still
takes every one of these outlines off the radar surface as a roof: it reads
the extract, not this list.

**Parts are not drawn.** The game draws one volume per record, the outline
extruded, so a tower that stands on a podium is drawn over the whole podium
outline at the tower's height (`meta.buildings.heightOverASmallPart` lists
each such record with the share of the outline its tallest parts cover).
Every `building:part` is kept apart in `buildingParts`, with `of` (the id of
its outline), `height`, `minHeight`, `levels`, `minLevel` and `roofShape`,
for a loader that will draw parts. Nothing reads `buildingParts` today.

`meta.buildings` carries the counts: records by height source, buildings
with no height information by footprint area, single-storey records (which
the loader's fallback reads as undeclared), and the buildings whose centre
the land rings read as water (wharf and pier buildings).

### The tall-building table

`scripts/world-data/cities/sydney.tall-buildings.json` is a small hand-made
list that matches the tallest buildings of the extent to their OpenStreetMap
outlines. A row with a `roofHeightM` sets that record's height; the figure
is an OpenStreetMap height tag the row's note names (two rows, where the
builder's part rule would otherwise give a lower figure or the same one). A
row without one changes nothing and only keeps the match. Its `status` is
**OPENSTREETMAP FIGURES ONLY**: the table once carried published heights
from a list the owner has not cleared (its `history` says which); they were
taken out, and the builder refuses a row with a `publishedHeightM`. They may
come back, with their source, once the owner clears one in writing.

To change a roof height, edit the row and rebuild; the NOTICE records the
table's SHA-256. The builder refuses a row whose id is not a building of
the extent, so after a move to a newer extract a row may need its id
looked up again (the outline that holds the building in the new extract).

## The other files

`sydney-lots-parks.json.gz` has San Francisco's three lists. `greens`: each
area's `kind` (its `leisure`, `landuse` or `natural` value) and `ground`
(`vegetated`, `paved`, `mixed`, `sand`, `bare`, `rock`), by the tag rules in
the file's `meta.rules`. `lots`: `amenity=parking` areas with their tags;
the driveway `mouths` and `frontage` San Francisco's file carries are not
derived. `water`: ponds and lakes that stand on the land of the city file's
boundary. Every area is cut at the extent.

`sydney-map-citywide.json.gz` has two layers in the citywide map's encoding
(`len`, `xy` in half metres, delta coded): `piers`, the outlines of
`man_made=pier` and `breakwater` areas, and `pierLines`, piers mapped as
lines. The game's pier decks are built by the landmark set, which is San
Francisco's content pack, so nothing draws these for Sydney yet.

## Drawn streets

`sydney-street-city.json.gz` is the file the engine's street loader reads
for a city (`eo-street-city-v1`, the schema of San Francisco's frozen
contract). It is written from `sydney-city.json.gz` alone:

```sh
python3 -I scripts/world-data/build-streets.py --city sydney --write   # the file and its NOTICE
python3 -I scripts/verify/verify-city-data.py --city sydney
cd native && cargo test --release -p eo-data --test sydney_street_contract -- --nocapture
cd native && cargo test --release -p eo-structures --test sydney_contract -- --nocapture   # through the engine's loader; prints the plan's counts
```

The builder reads the city file (checked against its NOTICE and the sources
lock first), the street-standards table, its own rules
(`scripts/world-data/eo_citydata/street-contract-rules.json`), the engine's
street options and the walk corridor of `cities/sydney.json`; no raw
download and no network. Two runs give the same bytes. The NOTICE carries
the digests, the counts of everything below, and the tier of each value.

**The engine builds Sydney's streets from this file.** Sydney's definition
(`eo_data::city::CityId::street_contract`) names it, so `--city sydney`
draws, collides and simulates on these segments, and `--no-streets` gives
the plain ground and flat ribbons again. A change to the file's bytes
changes the key of Sydney's cooked kit tiles and far levels, which then
cook again (about 2.5 GB and 0.25 GB). The tests above read the file by
its path; what the engine makes of it inside the walk corridor is held by
the tests native/README.md lists under "The first walk", which take their
denominators from `sydney-city.json.gz`.

What is in it, and what is not:

- **At-grade vehicle streets, and pedestrian streets with a width tag.** A
  way of the city file is drawn unless one of the rules of `selection` in
  the rules file takes it, tried in this order: its class is neither a
  vehicle way nor a pedestrian street (footways, paths, steps, cycleways,
  corridors, bus-only ways, tracks); it is a bridge or a tunnel, of any
  class; it is tagged indoor or on a level other than the ground's; it is
  tagged as a passage through a building or half of its centreline lies
  inside building outlines; it is shorter than the engine's node snap; it
  is a pedestrian street with no width tag (`no-width`); it is a
  controlled-access way joined only to bridges, tunnels and other such
  ways; it is a driveway with a loose end onto no other drawn vehicle way;
  it is a pedestrian street that crosses, or ends on, a drawn vehicle
  way's centreline away from its vertices (`crossing-off-node`). The NOTICE counts
  each rule and says how much at-grade vehicle road each takes: the engine
  draws such a road as a plain ribbon only without streets and draws no
  ribbon for a city with a contract, so that length is road Sydney shows
  with `--no-streets` and has lost with its streets on.
  Some of it lies in the walk corridor (car-park ways, passages through
  buildings, driveways, and at-grade pieces of the expressways); the NOTICE
  gives the metres per rule.
- **A layer tag alone moves nothing off the ground.** A way with a layer
  other than 0 and neither bridge nor tunnel is drawn at grade; the NOTICE
  lists each by its OpenStreetMap way id.
- **Widths are estimates.** A kerb-to-kerb width is the way's lanes (its
  `lanes` tag, else the simulation's count for an untagged way) times a lane
  width of the standards table, plus the parking and cycle bands its tags
  name. No carriageway was measured. A two-way way tagged `lanes=1` is
  written with two lanes, as the simulation drives it: 539 segments of 155
  ways (12.4 km), whose lane count is counted as inferred, not survey. The table is California's, read under
  the one "jurisdiction table not yet authored" record; a trunk or motorway
  class takes California's State-route lane width because the engine's rule
  reads the class.
- **Footways are inferred where untagged**, and every footway is held back
  to the nearest building outline, to the other carriageway of a dual road
  (a one-way way of the same name running the other way), and left out on
  the inside of a roundabout. A held-back footway is as wide as the ground
  the estimate leaves: 3,007 segment sides carry a width that is no table
  entry and no surveyed value (0.5 m to 4.57 m), which no recorded
  deviation names; the owner has not decided whether they stand.
- **The estimates run into buildings and into each other, and nothing is
  narrowed for it.** The builder measures every segment side of the written
  file, footway or none: the estimated kerb line is inside a building
  outline on 16.1 km of the 333.1 km drawn (1,224 sides of 969 segments;
  0.32 km in the walk corridor), 12.0 km of it on service ways; and the
  carriageways of two different ways overlap by more than 0.5 m on 12.6 km
  where the ways share no vertex (the halves of dual roads, ramps beside a
  carriageway; 0.97 km in the corridor), 2.5 km far from a shared vertex and
  5.6 km at one. The NOTICE has the figures by class, the worst ways and
  pairs, and how each is measured.
- **Signals are moved.** Most signal nodes are mapped on an approach. Each
  is given to the nearest vertex where three or more drawn segment ends
  meet, within the simulation's junction distance; a junction record's
  position is then inferred, not surveyed, and a signal with no such vertex
  in reach is left out. The NOTICE has the counts.
- **Pedestrian streets are written only where the survey gives a width,
  and drawn only behind an opt-in.** The file declares the class flush
  (`flushHighways: ["pedestrian"]`): the engine draws its segments as a
  kerbless paved strip with no junction paint while pedestrian streets are
  on (`--pedestrian-streets` or `EO_PEDESTRIAN_STREETS=1`, off by default;
  `--no-pedestrian-streets` wins) and leaves every one of them out of the
  loaded contract otherwise, so by default Sydney is drawn exactly as
  before they were written. Of the city file's 281 pedestrian ways
  (17.15 km), 35 ways (127 segments, 2.217 km) are written, Martin Place
  among them (5 records, 378 m, `width=34`). Each is one lane of no
  direction and no motor, as wide as its way's width tag, with no footway,
  no band and street type `none`; its segments are numbered after every
  vehicle segment, so the 20,575 vehicle segments, the 411 junction
  records and the crossings are byte for byte those of the file before.
  The other 246 are held: 12 bridges or tunnels, 11 inside buildings, 5
  enclosed, 1 sliver, and 217 (764 segments, 13.61 km) with no width tag,
  among them every George Street mall record (the 5 of the walk corridor,
  520.6 m) and Pitt Street Mall (208.7 m). The standards table has no
  width for a pedestrian street, a mall or a plaza, and its placeholder is
  a vehicle lane clearance, so no pedestrian surface is drawn at it; a
  width for those ways is the owner's decision. One pedestrian way
  (975332292, across Central Park Avenue away from any vertex) would be
  taken by `crossing-off-node`; it is already held as inside buildings.
  With pedestrian streets on, six written segments have a flush strip
  lying on a vehicle carriageway away from any plan junction (eo-props
  `sydney_pedestrian_streets`, written to fail). Measured one by one from
  this file (centrelines, `w` and the vehicle way's half-width), the cause
  is in most places the engine, not the file:
  - 20690 and 20577 (Martin Place, 34 m wide), and 20633 (The Goods Line,
    7.2 m): the strip's width. 20690's centreline stays 9.7 m from
    Macquarie Street's (half-width 6.1 m) and the overlap is at the strip's
    17 m edge; 20633's centreline is 5.0 m from the living street beside it
    (3.05 + 3.6 m half-widths); 20577's free end stops 6.9 m from
    Castlereagh Street's centreline, 0.1 m inside its 7.0 m half-width,
    joined to nothing (the one place where the file has a part: a free
    end, not a junction), and the strip's 17 m half-width covers the
    carriageway well beyond that 0.1 m.
  - 20607 (from Bland Street), 20631 (from a living street's dead end) and
    20646 (Junction Lane): a kerbed run continues as a flush run through a
    shared segment end of only those two segments. The file already joins
    them; the engine draws no transition there.
  The builder's `crossing-off-node` rule tests centrelines only (not the
  way's width or the carriageway's), so it cannot see the width cases, and
  rightly allows the continuations; another build of this file would not
  remove these six. The engine causes (the street plan lets a flush run and
  a kerbed run never yield to each other, its yield probe tests a run's
  centreline only, and it has no kerbed-to-flush continuation) are named in
  native/README.md; changing them is an engine decision for the owner.
  Some written pedestrian segments carry their way's `maxspeed` tag (107
  segments; `kmh` 40 or 50), which is the survey's and is no traffic. The
  stretch of George Street between Bond Street and Grosvenor Street has no
  highway line in OpenStreetMap at all (the mall is mapped there as an
  area, which the city file leaves out); nothing is written for it.
  What the engine makes of the written ways with pedestrian streets on is
  held by the walk tests (native/README.md, "The first walk" and "George
  Street on foot"), to their stated bars: Martin Place's 13 segments are
  drawn as 9 flush runs (378 m), but its records meet Pitt, Castlereagh,
  Elizabeth and Phillip Streets with no junction (the file writes no
  junction record for a pedestrian way and the street plan joins segment
  ends only). East of Elizabeth Street two of its records are 47.4 m
  apart; Phillip Street (sf-street-3188362) is written across that
  stretch and its drawn cross-section takes about x 246 to 260 of it, and
  nothing is written east of it to x 289. A walker on Martin Place's
  centreline is held where the flush strip meets Phillip Street's west
  footway, 0.307 m higher: a failed join to a drawn vehicle street.
  In the walk corridor 5 of 63 pedestrian ways are written (Martin
  Place); every named way held there is in the NOTICE's no-width list,
  and the George Street walk's bars stay NOT MET by the mall's width.
  The light rail's track through the mall is not in this file; drawing it
  as rail geometry needs a later stage with its own source.
- **Crossings** (`crossings`, `crossingNodes`) are the city file's, unchanged.

## Landmarks and structures

Two files hold what the window needs to read as Sydney from the water and
what the at-grade street contract leaves out. The engine names them
(`eo_data::CityId::landmarks_file()`, `structures_file()`) and reads them
only behind the opt-in `--city-landmarks` (or `EO_CITY_LANDMARKS=1`),
which is off by default. **Two things are read. The `bridge` of the
landmarks file**, from which the harbour bridge's pylons are drawn and
made walls. Its `held` block (written by the builder from the rules
file's `held`, after the final review of stage 6) holds the deck and the
arch: none of either is drawn or collided, and the deck's carried
carriageways are not among the road decks. Why, with the figures, is the
NOTICE's WHAT IS HELD paragraph: the deck departs from the standards
table (its grade, 0.3657 against 0.06; its clearance proven where the
centrelines cross only) and its support is in no cleared figure (piers as
wide as the profile way under a deck as wide as the outlines); the arch's
members stand on the deck and leave 394.3 m of the main span without one.
The pylon bases are drawn on their whole mapped rings while the deck is
held, so every tower stands on its base (native/README.md, "Fix round
after the final review" and "The harbour bridge": what is drawn from which
figure, the bars it is held to, and what looks wrong; the counts below
with the bridge's deck as a road are those before the fix round). **And the structures file**, whose 683 separated segments the
engine appends behind the street contract's own and solves into road
decks with its grade-separated-roads code, as it solves San Francisco's
(native/README.md, "The road decks"): of 91 chains 26 are built on the
joined street, 6 lie on the bridge's deck and 59 are held and stay
unbuilt; 36 of the file's 176 ways carry the simulation's traffic on
their deck's level. **And the landmarks file's `operaHouse`**, behind the
same opt-in (native/README.md, "The Opera House"): the podium over the
record's outline to the file's podium top and the 86 rings with a rise,
each lofted by its roof:shape rule, drawn in place of the record's kit
block and its far box; the 4 untagged rings are left out, as the file
says. The record keeps its prism in the collision world. **And the
landmarks file's `quay`**, behind the same opt-in (native/README.md,
"The quay edge"): the 5 piers with a deck height as solid decks from
the seabed to their deck, floors and walls of the collision world; the
9 piers with no deck height are left out, as the file says. The shore
edge's pieces with land on one side and water on the other (356 of 404)
are selected for a wall, and the wall is held out, none of it built or
collided: on the ground the engine draws, its crest stood more than
0.3 m over the walk on 309 of them and water lay behind it on 139. Its station record is read only
by a test, which asks that the chain through it is held. Writing the files moved no cache
key of either city; reading the structures file moves Sydney's kit tile
key while a road part is on (the street is built again with the decks'
joins).

**What the engine found wrong in the structures file's roads, and what
it does about it** (native/README.md, "The road decks"). Read over a
deck's whole roadway width and not only where two centrelines cross, and
against every building record, 27 of the 51 chains the solve built stood
low over a drawn carriageway (8), held one in their body (5), lay under
one (3) or passed through a building (11; the Cahill Expressway chain
through the Circular Quay station records 51065527 and 408117950 to
408117953 among them); two chains the grade held before are built in
the second round, so 26 are built. The engine now holds each such deck: it is not
drawn, not collided and not levelled for traffic, and it is counted by
its reason in the one line the structures print. The file itself is
unchanged: its ways are all still in it, and the NOTICE's counts are
the builder's. The causes are in the data: every width here is an
estimate, the ground is an estimate, and the `through-a-building` rule
compared a swept width with outlines but not the solved deck's height
with the building's. At the next build of this file the partition can
take the engine's reading back and leave these ways out with their
count; until then the engine's hold does the same at every start.

Two things a reader of the landmarks file must know, both found when the
bridge was built from it. Its heights are metres above the elevation
grid's datum, not the game's y: on this grid the game's y is 0.55 m lower
(the engine derives that from the file's own `gridSamples` and refuses a
ground on which they disagree). And the bridge as built from it meets
four building records of the city file (1069460235, 1069460237,
1441556448, 152762463): the deck's levels are inferred, and nothing here
moves a building.

A third, found at review of the bridge as built. `bridge.deck.crossings`
gives each drawn street under the deck a `clearance` (4.572 m, table),
and the deck's profile holds it only at the point where the street's
centreline crosses the deck's centreline. The deck is 43 to 72 m wide and
its ends are ramps, so over the street's width the soffit is lower:
**3.27 m at the lowest over Argyle Street and 4.18 m over Fitzroy
Street** on the engine's drawn street surface (550 of 1,588 and 496 of
1,422 carriageway samples under the clearance; the five other crossings
clear by 11 m and more). The engine reads `crossings` only to measure
this (`native/eo-net/tests/city_bridge_not_met_sydney_process.rs`, which
fails on it today). The rule this file's builder needs at its next build:
the profile holds the clearance over the swept width of the deck times
the width of every drawn street under it, or the spans over a street it
cannot clear are left out and counted. The file was not rebuilt for this.

```sh
python3 -I scripts/world-data/build-landmarks.py --city sydney --write
```

It runs after `build-city.py`, `build-terrain.py` and `build-streets.py`,
whose files it reads (each checked against its own NOTICE first), and
again whenever one of them changes: both NOTICEs record the digest of
every input. It reads the pinned OpenStreetMap extract too, through the
region `build-city.py` caches under `external/world-data/sydney/work/`,
for the tags the city file does not carry (`bridge:name`, `ele`, `gauge`,
`layer` and `level` of the Opera House parts, `floating`). It makes no
download. `--out <folder>` writes a scratch build and no NOTICE.

**No figure is a survey of the real structures.** Each is one of three
tiers, and the NOTICE says which:

- **survey**: an OpenStreetMap tag or geometry (the pylon towers' `height`
  89 and `min_height` 59, a way's `lanes`, a track's `gauge`, an outline);
- **borrowed**: an entry of California's street-standards table, read
  under the one "jurisdiction table not yet authored" record of
  `native/eo-data/src/standards.rs` (lane width, barrier, vertical
  clearance, depth ratio, grade limits, footway);
- **INFERRED**: a formula of
  `scripts/world-data/eo_citydata/landmark-rules.json` (`dimensions`),
  every constant of which is a tag, a measurement of cleared geometry, a
  table id or a structural integer. The rules file was written before the
  generator code, and `scripts/world-data/tests/test_landmarks.py` holds
  the builder's Python to a few structural integers and the rules file's
  numbers to element ids, sampling steps, tolerances, decimals, mirrored
  constants, one typed selection box and the record of one engine run.

Heights are metres above the elevation grid's datum (AHD), on that grid's
**estimated** ground, so each carries the estimate's error. Every point
whose ground feeds a written height is rounded first, then sampled, and
listed in the file (`gridSamples`, 434 points);
`native/eo-data/tests/sydney_landmark_samples.rs` asks the engine's own
sampler at each and gets the written height.

### `sydney-structures.json.gz`

The bridge ways the builder keeps, as separated segments in the street
contract's own layout (`eo-street-city-v1`, `sep` 1 on every segment), so
the engine can read it with the loader it reads the contract with: 683
segments of 176 ways. Segment ids are `sydney-structure-<n>`; none repeats
an id of the contract. Of the city file's 370 bridge and tunnel ways of a
vehicle class (44.771 km):

| Rule, in order | Ways | Length |
| --- | --- | --- |
| `tunnel-undrawn`: a tunnel. Undrawn, unlevelled and without traffic, as before | 162 | 23.777 km |
| `service-structure`: a bridge of the service class (car-park ramps and decks) | 54 | 2.980 km |
| `cut-by-extent`: a vertex on the extent (the Anzac Bridge's two carriageways) | 2 | 0.841 km |
| `through-a-building`: at least half of its swept deck inside building outlines | 6 | 0.942 km |
| `unconnected-after-pruning`: in a group nothing leads onto | 0 | 0 |
| kept | 146 | 16.231 km |

With them are 30 of the 33 at-grade ways the street contract's
`structure-only` rule leaves undrawn (2.015 of 2.576 km): the pieces of
the same roads between their bridges. The six ways through a building are
pieces of the Western Distributor inside the outline of the convention
centre, one of them inside an industrial outline, and the Cahill
Expressway's two carriageways inside two outlines north of the bridge; the
Circular Quay station record (51065527, a station on the viaduct) is not
counted as a building for this rule, and neither is an outline lower than
the table's local vertical clearance. Tunnels stay out: the engine's
tunnel builder is San Francisco's, cuts the terrain, and was looked at for
no Sydney tunnel. There is no railway structure in either file.

Widths are estimates, by the function the street contract uses
(`eo_citydata/streets.py` `cross_section`), and **inherit that contract's
unsettled rules**: the lane count where the tag is absent (8 ways, 23
segments; 168 ways carry the tag) and a two-way way tagged one lane (none
among these). A kept way's end whose continuation is left out is a dead
end (22 of them).

**The engine gate.** Before either file was written, the engine's
structures census was run in scratch on these segments added to the
at-grade contract, to see which families it builds. The record is in the
rules file (`gate`) and printed in the NOTICE; it is one run on one
commit, not a property of the data. With the harbour bridge's carriageways
as a landmark deck: 91 chains, 48 built, 6 landmark decks, 37 held (end
too low for clearance 16, grade 15, unknown crossing 5, no bent room 1);
7.48 km built, 5.34 km held, 5.43 km on the bridge. A chain the engine
holds stays unbuilt and unlevelled and is counted by its reason. The
segments of the bridge's 28 carriageways are in the file so the engine can
carry them on the landmark's deck; they must never be solved as ordinary
decks (without the landmark deck the engine built two of their chains on
bents).

### `sydney-landmarks.json.gz`

- **`bridge`** (relation 3178788): its three outlines; the axis between
  the two pylon outlines' centroids; the six pylon parts as four towers
  (each on its mapped ring from pylon ground + 59 to pylon ground + 89,
  both tags) and two bases, each its mapped ring less the corridor of
  everything the bridge carries; the 46 carried ways (28 carriageways, 10
  rail tracks, 5 footways, 2 cycleways, 1 flight of steps), each with its
  width and where the width comes from; a deck-top table along 1,630.6 m
  of the Bradfield Highway's centreline; arch chords; three panel members
  at the mapped vertices between the pylon lines; 25 approach piers at
  mapped vertices (6 dropped: 4 in the two `surfaceStrip` stretches at
  the deck's ends, where the deck is NOT on the ground, see below; 2
  inside a building outline); `held`: the deck (with its reasons and
  counts) and the arch held, the pylons built on their whole mapped bases;
  `deck.paintLift`, the engine's markingLift.
- **`operaHouse`** (record `r9596872`): the podium top (ground + the
  Upper Podium's `level` 2 times the 3.2 m storey of the city's ground
  estimate) and the 90 shell rings with their `roof:shape` (round 42,
  spherical 34, circular 10, none 4), their `layer` from the extract,
  their group and, for 86, a base and a rise; the 4 with no shape and no
  height are left out.
- **`quay`**: the shore edge of the city file's land rings inside a box
  typed by hand to select Circular Quay and Sydney Cove (one run, 2,287 m,
  each sample with the ground of the land cell and the seabed of the water
  cell beside it), and the 14 piers of `sydney-map-citywide.json.gz` with
  a vertex in the box, each with the `floating` tag of its OpenStreetMap
  element (11 yes, 1 no, 2 untagged) and a deck height where it touches
  the shore (5; the other 9 have none and nothing to build them from).
- **`stationFloor`**: the Circular Quay station record, as a floor over
  the street.

**What is wrong or unknown in it**, as the NOTICE says at more length:

- The deck top is the lowest concave line over the ground and over a
  clearance above each drawn street it crosses. It comes out at about 47
  to 48 m, set by two streets near its ends, not by any deck level. Its
  **steepest grade is 0.3657** against the table's 0.06 at most, because
  a drawn street (Argyle Street) is crossed 27.6 m from a touch-down on
  the estimated ground. So the deck is for the picture and for standing
  on: `deck.overTheGradeLimit` is true and no way the bridge carries is to
  get a traffic level.
- **`deck.surfaceStrip` is not a strip on the ground.** It is the 193 m
  (0 to 15.5 m and 1,453.1 to 1,630.6 m along the centreline) where the
  deck top is less than one deck depth (5.587 m) above the street datum
  (ground + the 0.45 m road lift), so the rule writes no soffit and no
  pier there. The deck top still stands in the air over most of it:
  against the file's own `gridSamples` on the centreline, up to 4.08 m
  above ground + lift in the south stretch (mean 2.06 m, over 1 m at 3 of
  4 samples) and up to 4.93 m in the north stretch (mean 2.34 m, over 1 m
  at 42 of 46 samples); it meets the ground only at the two touch-downs.
  The NOTICE and `landmark-rules.json` (`bridge.surfaceStrip`) say "there
  the deck lies on the ground as a strip with no soffit and no pier":
  **that sentence is wrong** and stays until the next rebuild, because
  both texts are the builder's (the rules file's digest is a recorded
  input of both NOTICEs) and are not edited by hand. A generator must not
  draw these stretches as a bare slab: they need fill or closed sides
  down to the ground under the deck, or the deck is left out there and
  the length counted, with a test that no deck surface of a strip stretch
  has open air under it. The four piers dropped in these stretches are
  not replaced by anything in the file.
- The pylon bases' "zero overlap with the corridor" is tested on the
  written plan points, which are rounded to 0.01 m; it is not exact
  beyond that.
- The deck depth (5.587 m) is the table's depth ratio times the longest
  stretch between two mapped vertices of the approaches (139.7 m), which
  is the mapping's vertex spacing, not a span of the bridge.
- The arch's crown is an `ele` tag (141) found on a footway the bridge
  carries; nothing says it is the arch's. The lower chord keeps the truss
  depth of the pylon line all the way to the crown, which is the
  builder's assumption. The chords are parabolas through three points. No
  bracing is in the file.
- The Opera House rises are read from each ring's plan alone (half its
  width for a round one, its circumradius for a spherical one), and
  `circular` is read as `round`. The highest top comes out at 44.9 m. No
  shell profile is in any cleared source. Drawn (native/README.md, "The
  Opera House"), a round ring is a half barrel and a spherical one a cap,
  each cut by the ring's own walls: boxes with vaulted and domed lids,
  not the building's sail-like shells.
- The quay's crest and foot are the 8 m grid's cells (crest 1.0 to 7.3 m,
  foot -8.8 to -0.7 m), not a wall anyone measured. The crest is the land
  cell's ground, which stands above the ground the engine draws on both
  sides of the shore line, where that ground is under sea level in
  places; built, the wall stood as a ridge over the walk with water
  behind it, so the engine holds it out (native/README.md, "The quay
  edge"). A wharf's deck is the crest of the shore it touches, so three
  of the five decks are more than 0.3 m off, or have water at, the drawn
  ground 0.5 m landward of where they touch the shore.

The NOTICE lists, for each group of figures, the public source that would
give the true ones. None of them is cleared for this repository; the owner
clears a source before it is read.

Checks:

```sh
python3 -I -m unittest discover -s scripts/world-data/tests -p test_landmarks.py
cd native && cargo test --release -p eo-data --test sydney_landmark_samples
```

## Credit on screen

The game's title shows the attributions the NOTICE files here require, in
their wording (`CityId::map_credit` in `native/eo-data/src/city.rs`):
"© OpenStreetMap contributors"; the Copernicus DEM notice ("produced using
Copernicus WorldDEM-30 © DLR e.V. 2010-2014 and © Airbus Defence and Space
GmbH 2014-2018 provided under COPERNICUS by the European Union and ESA; all
rights reserved"); the seabed compilation's citation with its licence and
the note that the data were changed (CC BY 3.0, resampled and cut); and ESA
WorldCover's line (CC BY 4.0). A test in eo-data reads the NOTICE files and
holds each part of the credit to them, so a rebuilt file whose attribution
changes fails that test until the credit follows. The Copernicus DEM's
second notice (no liability) and the full citations stay in the NOTICE
files, which travel with the data.

## Looking and measuring

`native/shots/sydney.json` is the tracked list of views of this city for
`eo-app --city sydney --shots`: the window from above, the spawn at noon,
at night and in rain, Sydney Cove, Dawes Point, Hyde Park, the four
edges of the extent, and seven at eye level along the tracked walk route. Its poses are latitude, longitude and metres above
mean sea level, so they keep their place when the extent is widened; the
edge views then show where the first window ended. The eye-level heights
were set from this elevation grid, so check them after a terrain rebuild
(the shot's manifest reports the ground under the camera). `eo-app --city
sydney --bench` at its default frame counts is how the city is timed. Both
are described in [native/README.md](../../../native/README.md) ("Tracked
shot lists", "Measuring Sydney"). No shot or timing here is a statement
about visual quality.

`native/shots/sydney-landmarks.json` is a second tracked list, fourteen
views (names 21 to 34) of where the harbour bridge, the Opera House, the
viaducts over Circular Quay and the quay edge stand or will stand; each
pose is a place of `sydney-city.json.gz` (a way's vertex, a point beside
an outline), and a test in eo-app holds each to its anchors computed from
that file (native/README.md, "Tracked shot lists"). The pose over the
Bradfield Highway's line has a placeholder altitude until a deck exists.
Today these views show what is missing: open water where the bridge
crosses, a block of its outline for the Opera House, no viaduct, no quay
wall.

`native/shots/sydney-walk.json` is the tracked walk route: George Street
through the walk corridor of `scripts/world-data/cities/sydney.json`, from
just south of Martin Place north to Circular Quay, as legs that name their
OpenStreetMap ways and waypoints placed from `sydney-city.json.gz` and the
plan of `sydney-street-city.json.gz`. It is not a file of this directory,
and it is a built file derived from these two: `cargo run --release -p
eo-player --example walk_route` writes it and, beside it,
`native/shots/sydney-walk.NOTICE.txt` (the extract's source, licence,
attribution and digest, the digest of each tracked input and the route's
own). A test holds both to that command's output byte for byte, and
`verify-city-data.py --city sydney` checks the NOTICE with the ones of
this directory. Rebuild both after either data file is rebuilt: the
contract's digest is in the NOTICE. The play bench and two bench paths
walk it, and a test walks it and counts what is under the feet
(native/README.md, "Tracked walk routes" and "George Street on foot").
Of its 891 m of legs the contract draws 252 m; the mall and the stretch
between Bond Street and Grosvenor Street are not drawn, so the walk the
corridor was chosen for is not met.

## The city as it runs today

`eo-app --city sydney` and `eo-server --city sydney` start, run and end
cleanly in every mode that ends by itself, on these files alone and with
none of San Francisco's content, with one exception that is not this
city's: the local client bench (`--connect local --net-bench`) ends cleanly
at a short length or a small size, and at its default length and size it
loses the GPU device on the machine it was run on, as it does on San
Francisco. Each thing the city lacks is left out on
purpose and said once in the log. The table of modes and exit codes, the
tests that hold it and the hand check for the windows are in
[native/README.md](../../../native/README.md) ("First boot"). No statement
about visual quality is made for Sydney.

What the first boot changed in these files and around them:

- Canopies, ships and the Harbour Bridge's pylon outlines left
  `detailBuildings` for `nonBuildingOutlines` (Buildings, above), so no
  89 m block stands at each end of a bridge that is not there.
- The game reads the detail extent the city file names
  (`meta.detailBBox`), for the bench's view over the extent.
- The spawn is the vertex nearest the projection centre among the vehicle
  ways at grade (Pitt Street), never one on a bridge or in a tunnel.
- The simulation runs no traffic on the 370 bridge and tunnel ways a
  vehicle drives, which nothing draws.
- The title's credit is this directory's NOTICE wording, and
  `native/shots/sydney.json` is the tracked list of views.

What a player still sees wrong, from the data's side:

- The bridge and tunnel ways are in `roads` and are neither drawn nor
  driven: the harbour crossing is open water and the expressways are gaps.
- The streets are drawn from `sydney-street-city.json.gz`, and what that
  file leaves out is missing: by default every pedestrian street (George
  Street's mall, Martin Place, Pitt Street Mall) is bare ground with no
  ribbon; behind `--pedestrian-streets` the 35 width-tagged ones (Martin
  Place among them) are drawn and the 217 with no width tag (the mall and
  Pitt Street Mall among them) are still bare ground; and so are the 89 at-grade vehicle ways of the walk corridor its rules take
  (service ways and pieces of the expressways). Every width is an estimate.
  The street points of the city file (benches, bollards, bus stops,
  hydrants) are read by nothing: the furniture drawn is placed by rules
  written for San Francisco.
- `buildingParts`, `nonBuildingOutlines` and the piers of
  `sydney-map-citywide.json.gz` are written and not drawn: towers cover
  their podiums, the Opera House is a block of its outline (behind
  `--city-landmarks` it is the landmarks file's podium and shells, whose
  rings are the Opera House's `building:part` rings), and there is no
  quay wall or pier deck (behind `--city-landmarks`, the 5 pier decks the
  landmarks file gives a height; its quay wall is held out).
- The greens have rule-placed trees only with streets on, and none in the
  streets; no tree is from a survey.
- The extent's straight edges are the end of the world: the land beyond is
  bare ground, with no far shore.
- The ground is an estimate, and the tower heights are OpenStreetMap
  figures only.
- Traffic keeps to the right, and the street values are California's under
  one blanket record, until a New South Wales table exists.

Two files of this directory are read only behind an opt-in:
`sydney-landmarks.json.gz` (the harbour bridge, the Opera House and the
quay edge) and `sydney-structures.json.gz` (the grade-separated road
segments the street contract leaves out, in the contract's layout); see
"Landmarks and structures" above. `eo_data::CityId::landmarks_file()` and
`structures_file()` name them for Sydney alone. The opt-in is
`--city-landmarks` (or `EO_CITY_LANDMARKS=1`), off by default; with it the
harbour bridge is built from the first file's `bridge`, the road
decks from the second file's segments and the Opera House from the first
file's `operaHouse` and the quay edge from its `quay`
(native/README.md, "The landmark opt-in", "The harbour bridge", "The
road decks", "The Opera House" and "The quay edge"). Without it the city runs exactly as it did before
they were written: the stage's whole-stage proof ran the build of stage 5
against this one on a copy of one cache, 3 rounds, and found the report's
`loaded` block, the kit and far-level keys and `structures.built` equal,
nothing cooked and no file of the copy changed (native/README.md,
"Landmarks and structures: the stage as a whole", which also has the
cost of each part and what looks wrong). Everything of the stage on is
`eo-app --city sydney --city-landmarks` (and `eo-server --city sydney
--city-landmarks`); it stays off by default until the owner decides,
after a blind review and an idle-machine cost table. Each
has a NOTICE written by its builder, and `verify-city-data.py --city
sydney` checks it as it checks every NOTICE it finds here.

What later work needs from this directory is listed in the same section of
native/README.md ("What the later stages need", and by stage under it): a
width for the 217 pedestrian streets with no width tag, levels for the 343 bridge and tunnel
ways that still carry no traffic with the opt-in (27 of the 370 are
levelled; the 162 tunnels are undrawn by rule), a cleared source for the
landmarks' true figures (named in the landmarks NOTICE), the quay wall's
crest on the drawn ground, decks for the 9 piers with no deck height, a
loader for `buildingParts`, and a wider extent with far terrain. Three things the builders here do not write yet and
that work will ask for: mapped pedestrian areas (plazas, and George
Street between Bond Street and Grosvenor Street), which `build-city.py`
counts and leaves out; bus-lane tags, which a road record does not carry;
and trees mapped as rows. The street points (8,266 tree nodes, 2,542
benches, 1,587 street lamps among them), the 2,522 mapped sidewalk ways
and the 243 light-rail records are in `sydney-city.json.gz` and are read
by nothing but the builders' own checks.

The contract writes one two-point segment per centreline edge, as San
Francisco's frozen file does. The engine closes a bend only inside a
segment, so a bend between two segments can leave a wedge with no paving
on its outside (three such holes are in George Street's drawn footways).
A builder change that joined a way's edges into longer segments closed
them and moved some simulated lanes off their drawn carriageway; it is
not in the tree (native/README.md, "Tried and not adopted").

## Checks

The builder checks the rings against a mirror of the engine's land test
and named probe points fixed before the first build
(`scripts/world-data/cities/sydney.json`); `native/eo-water/tests/sydney_shoreline.rs`
checks the same probes through the engine's own oracle.
`native/eo-data/tests/sydney_terrain.rs` decodes the elevation grid and the
land cover, and holds each named spot height to what the config records for
it, a hit or a miss.
