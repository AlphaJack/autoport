# Plan

## Left to do

- [ ] New cars (M2)
  - [ ] Vehicle Forge installed package (`package.json`): its `own_body` path is left out, and with
        it `omitVisuals`, `importedWheelAssembly`, `donorWheelCatalog`, `componentCatalog` and its
        one painted appearance (Autoport paints every copied appearance). Port of
        `research/startup_family.py` `extend` (own_body), `startup_component.py` `prepare`/`finish`,
        `component_catalog.py` `link_donor_info`, `startup_weights.py` `compact` (~800 lines): clone
        the donor's body visual row (`77f2b89e`), body part row (`0caef606`) and the group's part
        list; rewrite each preset's weighted component groups (`3aace08d`/`6442e507`), nulling roof,
        option, plate, wheel and Deviant-front groups; pick the appearance with the fewest drawables
        holding the private body part; set `plateType` to `VPT_NONE`; link the package's
        `vehicleinfostr` against the donor's component catalog and merge 6-9 schema types and their
        pools into the table; compact the weights for schafter3/italirsx; validate the spawn.
        Keys named so far: `chassis` (body group), `bumper_f`, `induction`. Unnamed title hashes:
        plate group `a239ac32`, default-spawn tags `518e5c1c`, `4f9263bb`, `cc751d74` (and the
        Deviant's `61cf93d6`, `68090f3c`), Deviant front parts `bdf5723a`, `b4335eb6`, `a148b8e1`,
        rear caliper `84d34f89`. Pinned byte positions: the schafter3 and italirsx component
        catalogs read from `levels.rpf` at 73,902,698,496 (10 zlib streams) and 74,050,953,216 (6),
        checked by SHA-256 (`component_catalog.py` `donor_catalog`). Waiting on the user's go
- [ ] Car mod IR, left:
  - [ ] readers: Czft class sheet (the stock class sheet of `group=` is not in the local title). A V
        mod's `vehicles.meta`, `carvariations.meta` and `carcols.meta` rows are read as XML
        (`TableId::V`), but no title table takes them yet
  - [ ] car copies' add-on files (new cars' data files, `stream/` files) are `Car` assets that
        `carcopy::install_merged` sorts into new and stock by the title's names; labels and stock
        files replaced whole are rows (`read::rows::vicerpf_rows`)
  - [ ] a dry run of a converted add-on with its own handling row on the local title (whether
        `psin_fragment` takes the handling list car copy's patch makes, and the game loading the
        linked row)
- [ ] Converter (`autoport convert`)
  - [ ] V car mods in `mods/`: only the RS6 Avant GT (4 variants). Legacy `dlc.rpf` over jugular converts
        (3 models; its `_hi` is simplified on a 5 mm grid to fit the donor's budget). Both Enhanced (gen9)
        variants are refused by `or-io` `Params::open`: a block with no other slots whose `other_refs`
        is not null (points at the samplers): [openrage #201](https://github.com/ragetools/openrage/issues/201),
        open with the fix in its diff.
        buffalo6 and asterope2 as donors: their models are not in the local title copy
- [ ] Hosts: one VISE plugin for both platforms
  - [ ] PengVIn's VISE port with upstream #588:
        [PR #387](https://git.gtahub.st/pengvin-community/pengvin-community-mods/pulls/387), approved,
        waiting on their in-game test. Next: upstream's vise-vfs features after 1.2.0, ranges through
        `register_vfs_override` (`repos/_prs/pengvin-vise-main.md`); then drop `autoport-pengvin`'s
        own range serving
- [ ] Dry run of the R8 on the local title: blocked on its donor's `core_bvh4.rpf` entries (nested archive
      `49ee96575cb0f264`), not in the local copy (Bugatti, Golf GTI, 205 and Constellation load)
- [ ] VISE upstream. On main, in no release yet: #611 (byte ranges), #613 (add by key), #614 (`.needs`);
      Autoport writes `ranges/` and `.needs` for a VISE after 1.2.0 (`write/ranges.rs`, `package::needs`)
  - [ ] #615 (shared-table merge at startup): [PR #624](https://github.com/letilav0/VISE/pull/624); once merged, write `tables/tables.json` from
        `&[Car]` in place of whole tables in `stream/_shared/`
  - [ ] generic package folders for add-ons ([#625](https://github.com/letilav0/VISE/issues/625), takes in
        #609): `tables/` row clones, `entries/` stock entries under new keys, `labels/<language>.json`,
        and a `vehicles` list in `vise.mod.json` for the model pool and the menu; would replace
        `write/catalogue.rs`, the shared tables of `copies.rs`, `spawn_menu.rs`, `addon_list.rs` and the
        s21-format pieces
  - [ ] `vise-bundle.json` features for each capability ([#626](https://github.com/letilav0/VISE/issues/626)); then drop the
        `version > 1.2.0` fallback in `read/runner.rs`
  - [ ] tints without rebuilding `common.rpf` ([#627](https://github.com/letilav0/VISE/issues/627))
  - [ ] s21 `.s21patch` livery patches of `.ttpf` pools: VISE refuses ranges on pools, so convert them
        to vise-textures `.dgtex` replacements (DGTX v2: key, pool record, BC data) in Autoport
  - [ ] s21 plugin DLLs (code, such as `r8.dll`): no declarative equivalent, stay unsupported
- [ ] vicerpf: VISE's `vise-vicerpf` (MIT, VISE Studio) is another copy of vicerpf 0.16.0's `src/` (models,
      textures, `.ttpf`, a trimmed `pso` and `texttable`; no car copy, patches or mod packs) over crates.io
      `vicerpf-core` 0.16.0, unpublished and with a git dependency: not one to take. Its `psin.rs` is
      ours byte for byte. To shrink ours: upstream Autoport's `vicerpf-core` changes (entry patches and
      additions, reads through a source, the `.reads` log) to vicerpf and depend on crates.io
      `vicerpf-core`, in place of the 0.2.1 copy
- [ ] Formats at 🟡 to 🟢:
  - [ ] s21 (folder, DLL, `.s21diff`) and OpenSix Lite: entries added by key load with a VISE release after
        1.2.0 (in the game: below); s21 tints need the tints proposal (above)
  - [ ] Czft `car.txt`: the class sheet reader (above)
  - [ ] Vehicle Forge: the `own_body` port (above)
  - [ ] OASIS add-on: install its `_handlinginfo` (read already) as the car's own handling row, as a Czft
        add-on's (`s21cars::handling_rows`)
  - [ ] vicerpf replacement: a new entry (`<entry>.like`) staged as `addon/<name>` or `addon/0x<key>`, built
        from its `like` entry as s21 grafts are; its very large files load as byte ranges with a VISE after
        1.2.0
- [ ] First CI run: nothing since the sans-IO, IR, types, byte-range, bench and `ranges/`/`.needs` commits
      was compiled; `Cargo.lock` was edited by hand (autoport-io, bench-support)
- [ ] Quadratic functions the scaling bench found: `overlay::owner_of` (scans every earlier run, so
      `tables::lay` grows with the square of the changed runs) and `report::render` (searches the
      plan's lists once per component, listed in the bench's `UNMEASURED`)
- [ ] Scaling bench: the stages that need a title or formats it doesn't build (patches.txt, VRV1,
      OpenSix, ctex, the overlay merge, rebuilds) are `UNMEASURED`
- [ ] Types left: Vehicle Forge's own checks (`read::forge::checks::package`) return text
      (`ForgeFault::Check`); VISE's `Ranges` trait returns `Result<String, String>`; `RowSet`'s bytes are
      `Vec<u8>`, so `rows::vicerpf_rows` copies each whole entry (`resource_file` takes a `Vec`); the
      messages check reads `Refused(..)` calls, and refusals are now written by `Display` impls it
      does not read
- [ ] Rename "title" to "game" everywhere (identifiers, docs, logs), with a conventions check; after
      the running agents land. `carcopy::Game` needs a new name first
- [ ] Time `autoport load --timings` on real packs locally once builds are allowed, then
      `std::thread::scope` where the time goes
- [ ] GitHub: the branch ruleset (needs the first push and passing checks); secrets
      `RELEASE_PLZ_TOKEN`, `GTAHUB_TOKEN`, `LIBERTYCITY_AGENT_KEY`; variable `LIBERTYCITY_FILE_ID` after the
      first manual libertycity.net upload
- [ ] Release (M7, M8): CI `windows` job and `release.yml` not run on GitHub yet; tag and assets
- [ ] Delete this file: fold what is left into code comments and FORMATS.md

## To check in the game

- PengVIn: byte ranges served by `register_vfs_override`; the port takes the plugin from `vise:register_plugin`
  and logs its lines.
- VISE: `autoport.asi`'s init returns before `vise-vfs.asi` loads, `GetModuleFileNameW` on the game image,
  the package picked up.
- vise-vfs reads a `0x<key>` stem as the archive's name key: Golf R's `0x<key>.zft` files replace their entries.
- s21 tints: the signature check found once and turned off (VISE and PengVIn), and `overrides/g/common.rpf`
  rebuilt whole loaded with the cars' tints.
- With VISE #613: the Golf GTI's and the 205's wheel `addon/0x<key>.zdr` files register as new entries, and
  the 157-car pack's 402 `add` lines' `.zdr`.
- An E pack and vise-vfs replacements in the same archive.
- Audio metadata `.rel` files in `overrides/audio/config/` are read, two sound packs' merged one too.
- The texture streamer requests for `.ctex` name-only textures and s21 add-ons' lists (`streamer.rs`).
- A VISE after 1.2.0: a range pack served from `ranges/ranges.json` (and skipped by `expect_sha256` on another
  game version); `.needs` sidecars holding the same textures as `streamer.rs`'s requests.
- An s21 graft's audio metadata in `overrides/audio/config/` (the Constellation's `game_common`).
- New cars (car copy, s21): vise-vfs finds loose type-11 add-ons from the content list's `<car>_vehicleinfo`
  items and `<car>_<file>` sheets; `vehiclehandling` is read through the stream replacement or the path;
  vise-vfs's loose mount reaches a file inside a nested archive (the text tables); `core_bvh4.rpf` ray-tracing
  data (type 17, `zbft`) is found as loose files; the car spawns.
- The package's `scripts/main.luau` (`write/spawn_menu.luau`): its VISE Menu page spawns each add-on, on
  Windows and on PengVIn's port; it records the add-ons the player drives in `vise.storage` (`owned.json`).
- Autoport's VISE Menu page (`menu/ffi.rs`): found (Windows by `vise-menu.asi`, PengVIn through the port's
  library), its rows save `settings.json`, the owned-pack warning, Rescan reruns the work on a thread and runs
  vise-vfs's Rescan row (`ext_vise_vfs/rescan_mods_mods_stream`).
- Whether a story save holding an add-on whose model is gone breaks (why `owned.json` keeps it loaded), and
  whether "driven" is a fair stand-in for "owned" (a garage's cars are not visible to scripts).
- PengVIn: VISE Menu lists Autoport's add-ons from `.pengvin/data/vise/VehicleForge/addons.tsv`; `vise:rescan`
  applies a package written after VISE started.
- Whether `stream/addon/` registration needs the changeset declarations at all.
- Catalogue: whether the five fields touched are all the game needs to accept a new model; whether it takes a
  larger table (new `RSC8` size words).
- Models from `autoport convert` (checked only by reading them back).
- An OASIS replacement and an AmericasM replacement through vise-vfs `stream/` (fixture-tested only).
- M4 + Revuelto + Bugatti + Golf GTI + R8 + Mustang together; enable/disable/save/load cycles, including
  disabling an owned add-on; alongside VicePeds, Leonida Outfitters, Kerosene and pandamart.
- Revuelto + Bugatti: the add-on cloned from unpatched Vitello bytes while the Revuelto replaces it.
- hazey's S65 + M5 E39 together: the merged table (`write/tables.rs`) served as byte ranges (PengVIn) and
  as `stream/_tables/0xf2ca2e00dbf7dfeb.zmt` (vise-vfs reads a `0x<key>` stem as the entry's key); both
  cars look right (hazey calls these bytes light dots).
- The Bugatti hand-converted to `stream/addon/`: models, tables, `zbft`.
