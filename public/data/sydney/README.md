# Sydney data

The files in this directory are tracked in Git and are the Sydney city the
game can load (`--city sydney`, once the city is registered in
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
| `sydney-city.json.gz` | Roads, footways, steps and paths, rail ways, traffic-signal nodes, separately mapped sidewalks and crossings, street points and the land boundary, in local metres. No buildings yet | ODbL 1.0 (© OpenStreetMap contributors) | `sydney-city.NOTICE.txt`; sources in `meta.sources` |

Files derived from OpenStreetMap are Derivative Databases under the Open
Database License 1.0 (https://opendatacommons.org/licenses/odbl/1-0/). Any
public use must keep the "© OpenStreetMap contributors" attribution and share
derivative databases under the ODbL.

## Rebuilding

Python 3, standard library only. From the repository root:

```sh
python3 -I scripts/world-data/fetch-sources.py --city sydney   # raw inputs into external/world-data/sydney/raw/
python3 -I scripts/world-data/build-city.py --city sydney      # every file here, with its NOTICE
```

`fetch-sources.py` downloads each raw input named in
`scripts/world-data/cities/sydney.sources.lock.json` and checks its size and
SHA-256 against the lock. `build-city.py` checks them again before it reads
anything and refuses a file that differs. Raw inputs are never committed;
`external/` is git-ignored. Where Python has no certificate store, point
`SSL_CERT_FILE` at a bundle; TLS verification is never turned off.

The same inputs give the same bytes: nothing reads the clock, keys are
sorted, the gzip header carries no name or time. Each NOTICE records the
SHA-256 of the gzip file and of the JSON inside it. The JSON digest holds on
any machine; the gzip digest holds wherever the zlib library compresses the
same way (it is the one to compare first, and the JSON digest settles a
difference).

After a rebuild, run the tests that read the files:

```sh
cd native
cargo test --release -p eo-data --test sydney_city
cargo test --release -p eo-water --test sydney_shoreline
```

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
- **Not built** (listed in `meta.notBuilt`): buildings; the DataSF-derived
  blocks San Francisco has (sidewalk-width survey, civic street attributes,
  an agency signal inventory); street composition sized from a standards
  table; pedestrian squares mapped as areas; inland water. Wharves and
  piers are over water here and are not yet a layer.

The builder checks the rings against a mirror of the engine's land test
and named probe points fixed before the first build
(`scripts/world-data/cities/sydney.json`); `native/eo-water/tests/sydney_shoreline.rs`
checks the same probes through the engine's own oracle.
