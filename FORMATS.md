# Formats

## Supported formats

Car mods for VI come in many formats: some only need a loader, others ship an installer or script that
changes the game's files. Autoport loads them all the same way: drop the archive in `cars/`. It never runs
a mod's installer or scripts.

Making a car yourself? Use one of the two recommended formats at the top of the table: they need nothing
but a loader. See [MODDING.md](MODDING.md).

Status, on Linux (PengVIn) and Windows (VISE) alike: 🟢 loads, 🟡 loads, but part of it can never load
(the note says why), 🔴 recognised but not loaded (the log says why). Install type: "Declarative" when
the mod's files just need a loader, "Imperative" when its own installer or tool has to run.

| Format | Vehicle Type | Installation Type | Example | Status |
|---|---|---|---|---|
| [VISE package (`vise.mod.json`, `tables/`, `entries/`)](#vise-packages-in-a-pack-packagesid) (recommended) | Add-on | Declarative | none found yet | 🟢 |
| [VISE package (`stream/`, `.dgtex`)](#vise-package-stream-dgtex) (recommended) | Replacement | Declarative | [2019 BMW M2 Competition](https://gta6-mods.fr/en/2019-bmw-m2-competition-f87-replace/) | 🟢 |
| [s21carloader (`s21car.json`)](#s21carloader-s21carjson) | Add-on | Declarative | [Bugatti Chiron Pur Sport](https://gta6-mods.fr/en/bugatti-chiron-pur-sport/) | 🟢 [^s21] |
| [vise-vfs new cars with their catalogue (`stream/`, `lights_and_vehicleinfo.zmt`)](#vise-package-stream-dgtex) | Add-on | Declarative | [V Cars Pack 1](https://gta6-mods.fr/en/v-cars-pack-1/) | 🟢 |
| [AmericasM resource (`resource.toml`)](#americasm-resource-resourcetoml) | Replacement | Declarative | none found yet | 🟢 |
| [AUTOPAK1 (`car.dat`)](#autopak1-cardat) | Replacement | Imperative | [Audi ABT RS7-R](https://gta6-mods.fr/en/audi-abt-rs7rreplaces-obey-animus/) | 🟢 |
| [Before/after blocks (`.antes`)](#beforeafter-blocks-antes) | Replacement | Imperative | [BMW M 1000RR](https://gta6-mods.fr/en/bmw-m-1000rr/) | 🟢 |
| [Bikepack (`.bikepack`)](#bikepack-bikepack) | Add-on | Imperative | [Holocatt's HD Electra Glide Police](https://gta6-mods.fr/en/holocatts-hd-flhtp-electra-glide-police/) | 🟢 |
| [Car recipe (`installer/car.json`)](#car-recipe-installercarjson) | Replacement | Imperative | [BMW M2 1.3.0](https://gta6-mods.fr/en/2019-bmw-m2-competition-f87-replace/) | 🟢 |
| [Czft (`.zft`, `.ctex`)](#czft-zft-ctex) | Replacement | Declarative | [Dodge Charger 2018](https://gta6-mods.fr/en/dodge-charger-2018-replace/) | 🟢 |
| [Czft (`car.txt`)](#czft-cartxt) | Add-on | Imperative | [Ford Fusion 2016](https://gta6-mods.fr/en/ford-fusion-2016/) | 🟢 |
| [Kagasaki byte ranges (`.dat`)](#kagasaki-byte-ranges-dat) | Replacement | Imperative | [BMW M4 Competition](https://gta6-mods.fr/bmw-m4-competition-%e0%b9%81%e0%b8%97%e0%b8%99-cypher-v1-0/) | 🟢 |
| [Keystone data mod (`mod.json`)](#keystone-data-mod-modjson) | Add-on | Declarative | none found yet | 🟢 |
| [Loose add-on sets (`stream/addon/`, `_vehicleinfostr.zmt`)](#loose-add-on-sets-streamaddon-_vehicleinfostrzmt) | Add-on | Declarative | [Mercedes A45 S](https://gta6-mods.fr/en/mercedes-a45-s-en-4k/) | 🟢 |
| [LNcarLoader (`lncar.json`)](#lncarloader-lncarjson) | Add-on | Declarative | none found yet | 🟢 |
| [mod-loader-ext (`rpf/`, `files/`)](#mod-loader-ext-rpf-files) | Replacement | Declarative | none found yet | 🟡 [^loaderext] |
| [Multivia recipe (`multivia.dat`)](#multivia-recipe-multiviadat) | Add-on | Imperative | [Principe Multivia 1200](https://gta6-mods.fr/en/principe-multivia-1200-add-on-based-on-ducati-multisr/) | 🟢 |
| [OASIS (`.viCAR`)](#oasis-vicar) | Replacement | Declarative | none found yet | 🟢 |
| [OASIS (`.viCAR`)](#oasis-vicar) | Add-on | Declarative | none found yet | 🟢 |
| [OASIS independent install (`vi-workshop-independent/`)](#oasis-independent-install-vi-workshop-independent) | Add-on | Imperative | none found yet | 🟢 |
| [OpenSix Lite (`opensix-lite.txt`)](#opensix-lite-opensix-litetxt) | Replacement | Imperative | [Honda CR-X SiR](https://gta6-mods.fr/en/1991-honda-crx-si-r-blista-replacement-mods/) | 🟢 |
| [OpenSix Lite car fix (`edits-*.bin`)](#opensix-lite-car-fix-edits-bin) | Replacement | Imperative | [Real Vehicles Pack Car Fix 2.2](https://github.com/AyThunder13/GTA6-real-vehiclesv2.2) | 🟢 |
| [OpenSix package (`.o6mod`, `.o6veh`)](#opensix-package-o6mod-o6veh) | Add-on | Imperative | [Kawasaki Ninja H2](https://libertycity.net/files/gta-6/252195-kawasaki-ninja-h2-add-on.html) | 🟢 |
| [Patch list (`patches.txt`)](#patch-list-patchestxt) | Replacement | Declarative | [BMW M3 Touring](https://gta6-mods.fr/en/bmw-m3-touringreplaces-all-jugular/) | 🟢 |
| [s21 DLL (`.dll`)](#s21-dll-dll) | Add-on | Declarative | [Royal Enfield Bullet 350](https://gta6-mods.fr/en/royal-enfield-bullet-350-addon/) | 🟢 [^s21] |
| [s21 shared lists (`.s21diff`)](#s21-shared-lists-s21diff) | Add-on | Declarative | [zVipeer's Fast and Furious Pack](https://github.com/dsvipeer/zVipeers-Fast-and-Furious-Pack-GTA6/releases/tag/v1.0) | 🟢 [^s21] |
| [s21 shared grafts (`shared/shared.json`)](#s21-shared-grafts-sharedsharedjson) | Replacement | Declarative | [Grotti Carbonizzare steering wheel](https://libertycity.net/files/gta-6/251815-grotti-carbonizzare-steering-wheel.html) | 🟢 |
| [Sound banks (`audio.rpf`)](#sound-banks-audiorpf) | Replacement | Imperative | [Ducati Streetfighter V4 S](https://gta6-mods.fr/en/ducati-streetfighter-v4-s-replaces-lectro/) | 🟢 |
| [Valet (`valet.ini`)](#valet-valetini) | Add-on | Declarative | none found yet | 🟢 [^valet] |
| [Valoria recipe (`recipe.bin`)](#valoria-recipe-recipebin) | Replacement | Imperative | [Valoria Real Vehicles Pack](https://gta6-mods.fr/en/valoria-gta-vi-real-vehicles-pack/) | 🟢 |
| [Vehicle Forge (`rvr-package.ini`, `package.json`)](#vehicle-forge-rvr-packageini-packagejson) | Add-on | Imperative | [Lamborghini Revuelto](https://gta6-mods.fr/en/lamborghini-revuelto-add-on/) | 🟢 |
| [ViceHook package (`vicemod.json`)](#vicehook-package-vicemodjson) | Replacement | Imperative | none found yet | 🟡 [^vicehook] |
| [vicerpf (`vicerpf-mod.json`, `liste.txt`)](#vicerpf-vicerpf-modjson-listetxt) | Add-on | Imperative | [SEAT Leon 1M TDI](https://gta6-mods.fr/en/seat-leon-1m-tdi/) | 🟢 |
| [vicerpf (`vicerpf-mod.json`)](#vicerpf-vicerpf-modjson-listetxt) | Replacement | Imperative | none found yet | 🟢 |
| [XOR delta (`.delta`, `.pmdelta`)](#xor-delta-delta-pmdelta) | Replacement | Imperative | [Saveiro](https://gta6-mods.fr/en/saveiro/) | 🟢 |
| [AmericasM and vise-vfs new cars (`stream/`)](#americasm-resource-resourcetoml) | Add-on | Declarative | none found yet | 🔴 [^nodonor] |
| [CarsVIMod showroom car (`index.json`, `.glb`)](#recognised-not-loaded) | Add-on | Imperative | [Datsun 240K GT 1972](https://github.com/Lqpv/CarsVIMod-Showroom) | 🔴 [^project] |
| [OASIS project (`.oasis`)](#recognised-not-loaded) | Add-on | Imperative | none found yet | 🔴 [^project] |
| [V resources (`.yft`, `.ytd`)](MODDING.md) | Replacement | Declarative | [Audi RS6 Avant GT](https://www.gta5-mods.com/vehicles/audi-rs6-avant-gt-2024) | 🔴 [^v] |
| [Vehicle Forge project (`.vehicle`, `.vadd`)](#recognised-not-loaded) | Add-on | Imperative | none found yet | 🔴 [^project] |
| [VI-VehicleMods car patch (`.vmpatch`)](#recognised-not-loaded) | Replacement | Imperative | none found yet | 🔴 [^ps5] |
| [Vice City Studio mod (`vicerpf-mod.json`, `vcs/`)](#vice-city-studio-mod-vicerpf-modjson-vcs) | Add-on | Imperative | [Yamaha TMAX 560](https://vicecitymodz.com/assets/3) | 🔴 [^studio] |
| [VICS one-file mod (`.dll`, `.so`)](#vics-one-file-mod-dll-so) | Add-on | Declarative | none found yet | 🔴 [^studio] |

## Notes

[^s21]: The tints load only when the player sets `allow_unsigned_archives = 1` in `vise-vfs.ini`
    ([details](#built-at-start-s21build)).
[^valet]: Its dents and kept parts are set by a script of the package: one dent scale for the whole
    car, and every piece kept on, not only the joints named ([details](#dents-and-kept-parts)).
[^vicehook]: Loose files at the top of `data/` or under a folder vise-vfs keeps for itself
    (`textures/`, `.vise_cache/`, `patches`, `.disabled`) never load: vise-vfs serves no file there
    ([details](#vicehook-package-vicemodjson)).
[^loaderext]: Files under a folder named `patches` or `.disabled` never load: vise-vfs serves no file
    there ([details](#mod-loader-ext-rpf-files)).

[^nodonor]: New cars with no stock car to build on (no catalogue, declaration or `vehicleinfostr` made
    from a stock car's): nothing gives them a place in the game's vehicle list.
[^project]: A 3D project, not a finished mod: its own tool has to build it into a car first.
[^v]: Cars made for V: convert them first ([MODDING.md](MODDING.md)).
[^ps5]: Made for the PS5 version of the game, whose files differ from the PC's.
[^studio]: Read as a vicerpf mod, and refused when it is made with Vice City Studio's additions to
    vicerpf (`.vcsadd` changes, files ending in its `VCSVIRT`, `VCSLIKE` or `VCSDEP` tag), which only
    the studio's own vicerpf applies. All 8 car mods of vicecitymodz.com checked (2027-01-02) have them;
    a mod of vicerpf's own files loads ([details](#vice-city-studio-mod-vicerpf-modjson-vcs)).

## Pack formats

What Autoport reads, from the packs in `mods/` and their installers' source (checked 2026-12-27).
All integers are little endian. "Raw" bytes are what the archive stores on disk; "decoded" bytes
are a resource after the game's decompression.

gta6-mods.fr's "Install with 6Mods" button (beta) opens its closed Windows installer (`6Mods-Setup-<v>.exe`)
on the page's own archive; the site's API (`/wp-json/sixmods/v1/mod/<id>`) gives each mod a `loader` (`vise`:
VISE's `plugins/`; none for the GT3 RS 992). Car archives go in Autoport's `cars/` as downloaded.

### Kagasaki byte ranges (`.dat`)

Seen in Kagasaki's BMW M4, Revuelto and Porsche 911 GT3.

Read by `M4Mod.ps1`, `RevueltoMod.ps1`, `GT3Mod.ps1` (`Read-Mod`).

```
magic[8]            ASCII, per pack: M4CYMOD1, REVUMOD1, GT3MOD01, ...
count: i32
count x {
  offset: i64       in levels.rpf
  size:   i32       1 ... 8,000,000
  old_sha256[32]    the stock bytes at offset (size bytes)
  new_sha256[32]    SHA-256 of data
  data[size]        raw bytes to put at offset
}
free text           credits, e.g. "BMW M4 Competition for VI (replaces cypher) v1.0 - ..."
```

- The installer checks `levels.rpf` is 76,155,065,056 bytes (1.0.2.1).
- Its "ModsFolder" mode inflates each `data` (skip 2 bytes, then deflate) into `car/<offset>.bin`
  plus a `patches.txt`: the decoded form of the same ranges.
- The stock model: the trailer's `(replaces <name>)`, or the script's `in place of the X (<name>)` /
  `(spawn name: <name>)` / `game and spawn <name>`.
- Where VISE cannot serve byte ranges (Windows), Autoport applies the ranges to the stock bytes of
  the archive entries they fall in and writes those entries loose (see
  [Loose entries](#loose-entries)). On 1.0.2.1, 1,518 of the 1,526 ranges of the local range packs
  fall inside one entry each (none encrypted, none on an archive index): 1,498 `.zft`, 13 `.zmt`, 7
  `.zdr`. A range spanning entries, or landing on an index, sets the pack aside there.
- Header-less variant (Ducati): no magic or count, records run to the end of the file. The target
  archive is the one the script names (`audio.rpf` or `levels.rpf`).

### XOR delta (`.delta`, `.pmdelta`)

Seen in RDTK's Saveiro (`Iluminacao/Saveiro.delta`) and Trailblazer (`Perfil/Catalogo.pmdelta`).

One range of one archive; served bytes = stock XOR delta. The archive is the `.rpf` the
installer names most. What to check comes from the pack:

- A JSON manifest beside the delta (Trailblazer `manifesto.json`): `offset`, `length`, `original`
  (SHA-256 of the whole stock archive), `files` (sizes by name), `components` (the delta's own
  SHA-256). The whole archive is hashed once; `cache/game-hashes.tsv` remembers it by size and date.
- Otherwise the installer's assignments (Saveiro `Instalar.ps1`, read as text): `$offset`, the
  delta's length, the archive's size, and three SHA-256: the delta's, the stock range's, the result's.

Both hit shared tables (Saveiro: lights in `levels.rpf`; Trailblazer: the catalogue in `packs.rpf`),
so they clash with any other pack changing the same bytes.

### Before/after blocks (`.antes`)

Seen in RDTK's BMW M1000RR (`luzes/75268529648.antes` + `.bmw`).

Two files per block, named by the block's decimal offset: the stock bytes (`antes`, `before`,
`orig`, `original`, `stock`, `vanilla`) and the pack's, of the same size. The archive is the `.rpf`
the pack's scripts name most (`BMW.py`, read as text).

### Loose models and `.dgtex` (LaFerrari, SVJ Roadster, M1000RR `modelos/`)

`RSC8` resources named after a stock model (or `<model>_...` parts) lying outside any known layout,
which an installer would copy to vise-vfs' `stream`: staged as stream files. `.dgtex` files:
staged in the package's `textures/`, which vise-textures scans.

### AUTOPAK1 (`car.dat`)

Seen in hazey's BMW M5 E39, Porsche 911 GT3 RS and VW Golf R.

`files/car.dat`, read by `files/mod.ps1`.

```
"AUTOPAK1"
string name         string = len: i32, UTF-8 bytes
string car          stock car's display name, e.g. "Pfister Comet S2"
string spawn        stock model name, e.g. "comet7"
count: i32, count x { string path, size: i64 }     game files and their expected sizes
count: i32, count x {
  file: i32         index into the list above
  offset: i64
  size: i32
  old_sha256[32], new_sha256[32], data[size]       raw, as above
}
sha256[32]          of everything before it
```

The same zip also ships `Files for your own mod loader/cars/<car>/patches.txt`: the decoded form, for
[patch list](#patch-list-patchestxt) loaders.
Autoport uses `car.dat` and sets the `patches.txt` copy aside.

hazey's own loader (Hazey Car Loader 1.3, `files/loader.ps1`, only his cars) writes `car.dat` into the
game files, with a backup. Its `files/shared.dat` (`HZSHARE1`: count, then per block `file: i32`,
`offset: i64`, `size: i32`, `count: i32`, count x the SHA-256 of the cars' parts it combines, its own
SHA-256, `data[size]`) holds one block: the table at `levels.rpf` 0x1134f387d0 (51,568 raw bytes) with
both the S65's and the M5 E39's changes, so both load. Autoport makes that block itself
([tables two cars change](#tables-two-cars-change)): decoded, its merge and `shared.dat`'s are the same
752,328 bytes. The loader also lets six table offsets in `levels.rpf` (its "light dots") go when another
mod changed them.

Hazey Car Loader 2.0 (2027-01-01, `RandomNoob402/Hazey-Car-Loader-2.0` `215a711` and its Python edition
`33daa86`) reads the same `car.dat`, with its backup in `Hazey Car Loader data/` of the game folder, and
the same `shared.dat`; its car packs (`RandomNoob402/cars` `8184144`) are the same files as before. A
`SOUND/` folder next to `files/` is the car's own engine sound
([Own engine sound](#own-engine-sound-hazeys-sound)), for the replaced car.

### OpenSix Lite (`opensix-lite.txt`)

Seen in the Honda CR-X SiR and the 157-car pack (Politohh/gta6-real-vehicles-pack). An installer appends
each `<file>.bin` (or `<file>.o6tail`, possibly in `.part<n>` pieces) to `<file>.rpf` before its trailer;
`opensix_lite.dll` then patches the game's decrypted copy of each archive's table.

`<file>.o6meta`, little-endian: `O6LITE1\0`; +0x08 u64 stock archive size; +0x10 u64 stock
`LastWriteTime` (FILETIME, the installer rewrites it); +0x18 u64 where the appended data starts (stock
size - trailer); +0x20 u64 `.o6tail` size (0 in the CR-X: the installer fills it); +0x28 SHA-256 of the
`.o6tail`; +0x48 SHA-256 of the list; +0x68 the stock archive's 64-byte header.

`opensix-lite.txt` (OpenSix `Rpf9Redirect.ToLine`):

```
# pack <name>
redirect <archive id> <record at> <chunk row at|-> <record> <row kind> <chunk items|->
add <archive id> <row kind> <chunk items> <column id>=<row> ...
```

The archive id is the nested archive's header u64 at +0x10. Offsets count from the table after the
64-byte header. The record (20 bytes for resources: system size, graphics size, stored / 16, offset / 16
from the archive's start) replaces the entry's; the chunk row's offset and count are pointed at the new
8-byte chunk items (row kind = the chunk table's format). Autoport checks the stock size and header,
reads each redirected entry from the game with the data laid at +0x18, and stages it as a loose file.
A table (type 11, `.zmt`) whose name is not known is staged as byte ranges instead: vise-vfs takes no
`0x<key>.zmt` by its number (the 157-car pack has 76). Its stock entry gets the redirected bytes, each
changed chunk recompressed in its room ([whole tables as byte ranges](#whole-tables-as-byte-ranges)),
in `ranges/ranges.json` with the shared tables, but where those change the same bytes (logged). One
whose decoded size or blocks change, or that does not fit, stays a loose file (logged).
The data (`<file>.bin`, `<file>.o6tail` or its parts) is looked for beside the `.o6meta`, then at the
top of its pack, in the pack folder holding the pack's archive, and loose in `cars/`.

The Honda CR-X SiR 0.6 (and, by its lists, its author's CBR600RR, ZX-6R and Fireblade) ships the
list in a second form, in `data/`: `pack.txt` (`format=2`, `id`, `title`, `donor`, `spawn`,
`stickers`, `streams`) and `lines.txt`, a line each `<game file>\t<tag>\t<line of the list>`, beside
`levels.bin`, `packs.bin` and their `.o6meta`. Its installer (`Mod.ps1`, `Select-Lines`) writes the
lines that count for the mods installed into an `opensix-lite.txt`: tag `*` for every install,
`@<mods>:<installed>` (`,` and `+` between ids) when, of `<mods>`, exactly `<installed>` are there;
each line's record places its data as if its mod were the only one. Autoport reads each pack alone:
the `*` lines and those whose `<installed>` is the pack's `id` (the CR-X: its 181 `levels` lines and
one of its eight `packs` lines), then rebuilds them as above. A list with no `.o6meta` beside it is
not read: `data/older/<id>/` keeps the lists of the author's other mods' older versions for its
installer. Left out: `stickers.bin` (a pack whose `stickers` names mods: runs written over the
game's `ttdb_vehicles_loose_1_1.ttpf`; the CR-X has none). The CR-X zip also holds
`Honda-CRX-Blista-ZFT Install.zip`, the same car as a VISE package (`packages/honda-crx/`: its
`vise.mod.json`, `stream/blista2*.zft`, `tables/tables.json` with two `S21DIFF1` diffs of the
`models` and `register` entries), which its README says never to install beside the list: a zip
inside a zip, not read.

An `add` line (OpenSix `Rpf9Addition`, run by the larp plugin's `larp_addons.cpp`) is a new entry at the
end of the archive's table: its chunk items (`-` with row kind 0: none) and its value of each column it has,
as the table stores it (column ids are the table's: `73BCB72DCE74F11F` its 64-bit name key,
`BA180AFB232D1B4B` the 20-byte resource record, its data appended as the redirects' is,
`97C27D974803FFEC` and `D07A10F04686160D` lists in the stock table). The 157-car pack's 402 are `.zdr`
(type 2) with two chunks, none of whose keys is in its redirected bodies. Autoport reads each from the
game with the data appended and stages it by key, `addon/0x<key>.<ext>`, as s21's new entries are: VISE
registers them by key (add-by-key, VISE #608, PR #613).

### OpenSix Lite car fix (`edits-*.bin`)

Seen in the Real Vehicles Pack Car Fix 2.2 ([AyThunder13/GTA6-real-vehiclesv2.2](https://github.com/AyThunder13/GTA6-real-vehiclesv2.2)),
a fix of the 157-car pack ([above](#opensix-lite-opensix-litetxt)). Its `fix-cars.ps1` copies the
pack's installed `levels.o6tail` and `packs.o6tail`, runs `carfix.exe <copy> <edits>` on each with its
files of edits joined (`edits-1.bin` to `edits-4.bin` for `levels`, `edits-packs-1.bin` and
`edits-packs-2.bin` for `packs`), checks the copies' SHA-256, puts its own `opensix-lite.txt` in place
of the pack's and writes each `.o6meta`'s data size and hashes anew. `carfix.c`, shipped as source,
is the reference:

```
u32 decoded size, then zlib of:
"DFX2", u32 blocks
blocks x { u64 position in the .o6tail, u32 packed, u32 unpacked, u32 mode, u32 damage edits, u32 patches }
then each block's data:
  mode 3: varint new position, varint new packed size, varint new unpacked size
  damage edits x varint: (distance from the one before / 2) * 2 + (1: ff ff, 0: 00 00)
  patches x { varint distance from the one before, varint length, bytes }
```

Varints are 7 bits a byte, low bits first. Modes: 0, a zlib stream unpacked, changed and packed again
into exactly its size (empty deflate blocks fill it); 1, bytes stored as they are, changed in place;
2, the one patch is the new stored block; 3, a block that grew: unpacked, made the new size with
zeros, changed, then packed into the new packed size at the new position, past the end of the
`.o6tail` (4,001,467,296 bytes in 2.2, from 3,581,246,160), the old block left as it is.

The 2.2 edits are 1,277 blocks of `levels.o6tail` (491 zlib, 672 whole, 114 moved) and 135 whole
blocks of `packs.o6tail`. Each starts a chunk of an entry the fix's list redirects, of that chunk's
stored size and, but for whole blocks, its decoded size (checked on 2026-12-31, each archive's place
in the game file inferred from the blocks). The list differs from the pack's only in the records and
chunk rows of the moved entries.

Autoport reads a list with such files beside it (`edits[-<stem>][-<n>].bin`, `<stem>` `levels` when
none, the files joined in the order of `<n>`) as a fix. Each of its sections goes with the section of
the same name of an OpenSix Lite pack in `cars/` that redirects the same records, adds as many entries
and has data for each file the edits change: that section is set aside, and the fix's is rebuilt as
the pack's are, over the pack's data. A chunk a block starts is decoded from the changed block
instead of the stored bytes: nothing is packed again, and a moved block's new place is never read.
A block of another size or codec than its chunk's refuses the section (edits for other data); a fix
with no such pack is refused. The data is not hashed against `fix-cars.ps1`'s list: the blocks'
sizes and their chunks' have to agree.

### OpenSix package (`.o6mod`, `.o6veh`)

Seen in GrayFox's Kawasaki Ninja H2. Read as [OpenSix](https://github.com/mybugga/OpenSix) installs it
(`src/OpenSix.Core/Formats/Gta6/Packages/`, `Port/Gta6VehiclePort.cs`; checked 2026-12-31).

`.o6mod` (`Gta6ModPackage`): a zip of `package.json`, an optional `icon.png` and `licence.txt`, and
the items' files under `content/`:

```json
{ "format": 1, "id": "<guid>", "name": "Ninja H2", "version": "1.0", "author": "...", "game": "gta6",
  "minOpenSix": "0.9.1", "items": [ { "type": "vehicle", "file": "content/ninjah2.o6veh" } ] }
```

A newer `format` is refused, as OpenSix refuses it. Item types: `vehicle`, and `ped`, `prop`, `weapon`,
`animation`, `particles`, `asset`, `sounds`, `replace`, `texture` and `asi`, which Autoport does not
load (the log names them).

`.o6veh` (`Gta6VehiclePackManifest`; OpenSix also installs one alone, `opensix gta6 vehicle-install`):
a zip of `manifest.json` and one headerless resource per entry:

```json
{ "version": 1, "name": "ninjah2", "donor": "carbonrs", "class": "motorbikes",
  "entries": [ { "entry": "carbonrs_hi", "file": "carbonrs_hi.bin", "flags": 124693423272961270, "kind": 3 } ],
  "displayName": "Ninja H2", "makeName": "Kawasaki", "lampMoves": { "headlight_l": [0.14, 0.12, -0.04] },
  "wheelSizes": { "wheel_lf": [0.29, 0.1] }, "paints": { "226": 3015070442 }, "size": 1, "shift": [0, 0, 0] }
```

Each entry is one of the donor's models (`<donor>`, `_hi`, `_mid`; kind 3, a `.zft`) rebuilt with the
new vehicle in it. `flags` are its two size words, the graphics one in the high 32 bits: the `.bin` is
`(flags & 0x7FFFFFF0) + (flags >> 32 & 0xFFFFFFF0)` bytes. OpenSix adds the entries to the class's
archive as `<name>`, `_hi`, `_mid`, registers the name with the donor's presets (its larp plugin) and
by default points the donor's entries at them too: the donor then looks like the new vehicle (the H2's
readme says so of the Carbon RS).

Autoport builds it as a car copy of `donor` named `name` ([below](#new-cars-vicerpfs-car-copy)), shown
as `displayName`, with each entry under the `RSC8` head of its size words ([Loose
entries](#loose-entries)) as `<name>[_hi|_mid].zft` over the copy's; the donor stays as it is.

`lampMoves`, `size`, `shift` and `wheelSizes` go in the copy's class file, as OpenSix sets them in
the class registry (`Gta6VehicleRegistry.MoveLights`, `SetSize`; `write/class_shape.rs`). In the
class item (`35113883`) every lamp glow point (`d54faeac`, x, y, z, w) grows `size` times, one off the
origin then moves by `shift` (at the origin it is unused), and each lamp bone of `lampMoves` moves the
points of its lamp group (`25491bf3`, keyed by the bone's `joaat`; the value's low 16 bits the first
point, the next 16 how many) as far as the bone moved. In the vehicle record (`06b510a2`) each wheel
row (`ec2ac8cc`, 28 bytes: the bone's `joaat`, width, radius, width, rim radius, two more) of a bone of
`wheelSizes` (radius, width) takes the model's width and radius, its rim radius scaled as the radius.
A bone of no lamp group or wheel row is named in the log and not used, as OpenSix does (its
`_glass` bones have none). OpenSix also sets the record's box from the models' bounds; Autoport keeps
the donor's.

Left out, and named in the log when the pack sets them: `makeName`, `ownWheels`, `paints`, `rim`,
`sirenMounts` and `seatMove`. OpenSix makes them of its own copy of the donor's `vehicleinfo` and of
shared files, built at install from the game's: `ownWheels` takes the shared parts with a model (all but
the rims and tyres, from `common_vehicle`'s slots) off the copy's configs and spawn setups, `rim` puts
one rim in place of every donor rim they name, `sirenMounts` keeps the donor's roof light bars on,
`paints` adds the model's materials to `common_vehicle`'s paint and livery slot lists, and `seatMove`
gives the vehicle a seat and layout of its own (`Gta6VehicleInfo.Copy`, `Gta6VehicleMetadata`,
`Gta6VehicleSeats`). A name that is not lower case letters, digits and `_`, an entry of another kind,
one that is not a model of the donor, or lamp moves, wheel sizes, a size or a shift that are not
numbers refuse the vehicle.

### Patch list (`patches.txt`)

Seen in VIda LARP and [vodka-carpacks](https://github.com/weedude12/vodka-carpacks) (VIda LARP 1.3's loader for
VODKA: `cars\<pack>\patches.txt` beside `vodka.exe`, the "cars folder" some pages ship for).

```
# comments
<archive>\t<offset, 0x hex or decimal>\t<size>\t<file relative to patches.txt, \ separators>
```

Each `file` is the decoded contents of one chunk of a resource: `offset` is where that chunk's
stored (compressed) bytes start in `archive`, counting into nested archives, and `size` is the chunk's
decoded size. Checked on 1.0.2.1: all 248 lines of VIda-R34 (216 resources of the vehicles archive
in `levels.rpf`) and all 179 of the VW Golf R (152 resources in two nested archives of `levels.rpf`
and `packs.rpf`) start exactly on a chunk and have its decoded size.

Autoport rebuilds each entry at start: it reads the game's own copy with vicerpf-core (keys from
the game's `game_scarlett_master.exe`), puts the pack's chunks in place, and writes it loose (see
[Loose entries](#loose-entries)). A line that does not fall on a chunk of the player's game stops the
whole car (another game version). Output is cached in `cache/rebuilt/` until the pack or the
game's files change.

### Loose entries

How Autoport writes an archive entry as a file vise-vfs takes, named `<name>.<ext>` (`ext` from the
executable's type table) or `0x<16 hex name key>` when the name is not known:

- A resource (the entry has a resource column, `ba180afb232d1b4b`): `RSC8`, a version byte
  `(sys & 15) << 4 | (gfx & 15)`, `1f 00 00`, then the column's first two words as stored (`sys`,
  `gfx`: block sizes with the version nibbles in their low 4 bits), then the decoded entry, whose
  length must be `(sys & 0x7FFFFFF0) + (gfx & 0xFFFFFFF0)`. Seen on the game's loose files: `.zft`
  `62 1f`, `.zdr` `b1 1f`.
- Any other entry (e.g. type 11, `.zmt`, in the nested `levels.rpf` archives): the decoded bytes as is.

Names: archives store only a 64-bit key of each name. Autoport tries the stock models
(`<model>`, `_hi`, `_mid`, `_lo`), then leading `_`-separated parts of the pack's file names with the
same suffixes (`elegy_aerial_histr_01_1139c4ed80.bin` -> `elegy_aerial_histr_01_hi`): all 216 of the
R34. The rest are written as `0x<key>.zft`, which vise-vfs reads as the entry's key (3 of the Golf R's
150 are named). The game registers the tables of `vehicle_metadata.rpf` by name, and vise-vfs finds no
slot for them by number (`no stock asset of this type has this number`; seen for `0xd5ad9b21ad36303a.zmt`
and for the compact class sheet `0x92769c3150ab96c9.zmt`), so a staged `0x<key>.zmt` of a table whose
name Autoport knows (`lights_and_vehicleinfo`, `vehiclecontent`, `common_vehicle`,
`vehicles_cars_compact`) goes in the package by that name.

### s21carloader (`s21car.json`)

A car is `mods/<car>/s21car.json` (in the Linux port's packs `s21carloader/cars/<car>/s21car.json`,
[below](#s21carloader-linux-port)):

```json
{ "name": "golfgti",
  "grafts": [ { "file": "levels.rpf", "archive": "<hex>", "name": "<hex>", "ty": 3,
                "like": "<hex>", "h32": 0, "virt": 0, "needs": ["<hex>"], "path": "golfgti_hi.zft" } ],
  "register": "...", "parts": [ { "kind": "models", "path": "golfgti.s21models" } ] }
```

- `name`/`like`/`archive` are 64-bit name keys (`crates/autoport-ir/src/hash.rs`).
- `ty`: 3 model (`.zft`), 2 part model (`.zdr`), 11 table (`packs.rpf`), 17 ray-tracing data.
- A graft may leave out `ty`/`like` and take its bytes `from` another entry (`from_archive`).
- The files a car ships, and what Autoport makes of them (checked on zVipeer's Gol G4 1.2 and
  Subaru BRZ, the Fast and Furious Pack's Lancer, the Porsche 911 GT3 R 992):
  - `<car>[_mid|_hi].zft`, and `<16 hex>.zdr` wheels: grafts, new loose models
    ([below](#built-at-start-s21build)); `<car>.s21reg`: the register fragment;
  - `parts` (s21build `SHARED`), each merged into its shared list: `models` (`.s21models`,
    `S21PSIN1`), `walk` (`.s21walk`, `navmeshes.rpf`), `tints` (`.s21tints`, XML in `common.rpf`),
    `rig`, `rims` (`.s21rims`, `S21PSIN1`) and `handling` (`.s21handling`, `S21PSIN1`), and the Linux
    port's four ([below](#s21carloader-linux-port)); another kind is left out (logged), as s21build
    refuses it;
  - `vehicleinfo`, `handlinginfo`, `lights`, `hullinfo`, `vehicleinfostr` (`.s21diff` or a whole
    `.zmt`): grafts of type 11, the car's sheets;
  - `rt_<key>.s21diff`: a graft of type 17 into `pack/core_bvh4/core_bvh4.rpf`, its name the key of
    one of the car's models and its `like` the donor model's: staged as `<model>.zbft`, unless it is
    the donor's tree as it is (an empty diff, as LCK Car Maker writes): that is left out (logged), as
    the game builds a model's tree from the model when it has none and a tree whose geometry hash
    does not match the model is no use (vicerpf `docs/FORMAT.md`, "Ray tracing trees");
  - `dials.s21diff` (no `like`, `from` itself): the game's list of live dials (`data.rpf`), with the
    car on it; `.s21patch`: texture patches ([below](#s21-shared-lists-s21diff)).
  - A file of an s21 kind (`.s21*`) in the car's folder that `s21car.json` does not name is left
    out (noted), as s21build reads only what it names.
- Keys only a pack's own plugin reads:
  - `"live_dials": "yes"` (zVipeer, from the Gol G4 1.2 and the BRZ on, instead of a `dials.s21diff`):
    `mods/0-zvipeer-cars.dll` (38 KiB, shared by his cars) writes the list of live dials for the cars
    that are on at start, as an s21 shared graft of its own (an `S21DIFF1` of `data.rpf` entry
    `aa7997c3187b98b9`, through `s21build --get`). That list is data: a `PSIN` table whose root
    `{reference, count, capacity}` points at its rows (390 in 1.0.2.1, `0x38` bytes each, keyed by a
    model's 64-bit key), the same rows the game hands its live displays at start (Valet's `f_listed`
    adds to them there). The DLL is not run; Autoport copies the donor's row under the car's key as
    for Valet's `[gauges]` ([below](#valet-valetini)): the car's key is its model graft `<car>.zft`'s
    `name`, the donor's that graft's `like` (Gol G4: `94f2b19acf97833e` like `81c17fd1616d25f4`).
    Not when the car ships a `dials.s21diff` or a `screens` part, or its `valet.ini` asks `[gauges]`;
    logged either way;
  - hazey's standalone cars (`hazeyloader.dll` and `hazeyloader/hazeybuild.exe`, his fork of
    s21carloader 1.3, source in the pack): `"content": false` keeps the car off the car list
    (`vehiclecontent`), as hazeybuild does, since such a car has no `vehicleinfo` or `lights` sheets of
    its own; `"sound"` (a stock car) is the engine sound `hazeyloader.dll` sets in the game's memory:
    Autoport sets it the same way ([Engine sound](#engine-sound-of-new-cars)), as it does for
    LNcarLoader's `"audio"`; `"title"` and `"model"` are its menu name and model key for that
    plugin. Both files are a loader the pack bundles, not used; a sound plugin
    (`.asi`) and Luau scripts beside them are set aside too. A car's own recorded engine sound
    (`SOUND/` next to `mods/`, or `mods/<car>/hazey-sound/`) plays through VISE
    ([Own engine sound](#own-engine-sound-hazeys-sound)); its `"native_sound"` (Hazey Car Loader
    2.1) is checked and left out ([Own sound in the game's audio](#own-sound-in-the-games-audio-hazeys-hzsound)).

#### s21carloader Linux port

The s21carloader Linux port 1.3.0 for PengVIn (the F1 pack,
[Chicken-debug/f1-cars-gta6](https://github.com/Chicken-debug/f1-cars-gta6); its source is not
published) is a PengVIn mod, `s21carloader/` in PengVIn's mods folder: `libs21carloader.so`,
`s21build` and `mod.toml` (abi 1.6), its cars in `s21carloader/cars/<car>/`, laid out as on Windows.
Autoport reads them as any s21 car (a folder with `s21car.json`, wherever it is); the loader and the
builder are a loader the pack bundles, not used. What the port adds (its `s21build`'s `SHARED`; the
F1 cars' part files decode as Autoport reads `S21PSIN1`):

| Part kind | File | List | What Autoport does |
|---|---|---|---|
| `raiden_models`, `furia_models`, `sultan_models` | `.s21models` (`S21PSIN1`) | the models list of the class sheet of the stock car each is named after: `vehicles_cars_electric`, `vehicles_cars_super`, `vehicles_cars_sedan` (keys `19722dfab6027c69`, `54c94199e39e395b`, `f2ca2e00dbf7dfeb` of `levels.rpf`, each in a nested archive of its own), as `models` is `vehicles_cars_compact`'s | appended to that sheet found by its name, as other class sheets' rows (`write/shared.rs`), staged as `stream/_shared/<sheet>.zmt` |
| `screens` | `.s21screens` (`S21PSIN1`) | the live displays' list (`data.rpf` entry `aa7997c3187b98b9`, [above](#s21carloader-s21carjson)): the car's one `0x38`-byte row keyed by its model's key | appended to that list (`SHARED` in `ir/parts.rs`), staged as `stream/_shared/0xaa7997c3187b98b9.zmt`, as Valet's `[gauges]` row is; Valet's `[gauges]` and `"live_dials"` then add no row |

- A graft's file need not be an `.s21diff` or a `.zmt`: the F1 cars' `lights.bin` (type 11, 4,064
  bytes, no `RSC8` header) is the car's whole lights sheet, staged as `<car>_lights.zmt`. Their
  ray-tracing grafts are `rt[_mid|_hi].s21diff` with a `from` in another archive of `core_bvh4.rpf`.
- The pack's other files go as any pack's: `textures/*.dgtex` to vise-textures, `scripts/*.luau`
  run from the VISE package with the pack's cars
  ([as kiki's are](#loose-add-on-sets-streamaddon-_vehicleinfostrzmt)), `install.sh` never run. Its
  `f1-sound/libf1_sound.so` is a PengVIn plugin (53 MB; exports `pengvin_mod_entry`; `src/engine.rs`
  and "the game's rpm so far" in its strings; a 48 MB read-only segment, 16-bit PCM where sampled)
  that makes the F1 cars sound like the Honda V6 of the RB16B from recordings, as its `mod.toml`
  says: native code, left out (logged as a PengVIn plugin not loaded).

#### s21 shared lists (`.s21diff`)

- `.s21diff` (`S21DIFF1`): a stock entry plus changes; checked against the stock entry by size and
  FNV-1a (`s21build/src/main.rs:diff_apply`). `.s21patch` (`S21PTCH1`, Golf GTI, Delta S4, 205 liveries):
  same-length byte ranges of `data/ttdb/vehicles/ttdb_vehicles_loose_1_1.ttpf`, each checked by FNV-1a
  against stock: texture data plus one 16-byte pool record. Little-endian: magic, u32 flags, u32 parts,
  u64 file size, u32 path length, the path; per part u64 offset, u64 old length, u64 new length, u32
  starts, u32, u64 FNV-1a of the old bytes, the starts (u64 each), the new bytes. The texture data
  parts are whole stored (zlib) chunks of one texture, the record part that texture's record with
  another format byte (+4) at the same address (the Golf GTI's, the Delta S4's and the 205's, checked
  on 1.0.2.1). Autoport turns each patched texture into a vise-textures `.dgtex` (replace) at start:
  its chunks inflated, under the patch's record; a record that moves the texture's data is refused.
- A folder with `.s21diff` files and no `s21car.json` changes another car's shared lists
  (the Mustang ships `dials.s21diff` for `andfurious`, `conste`, ...).

#### s21 shared grafts (`shared/shared.json`)

- `mods/s21carloader/shared/shared.json`, or LNcarLoader's (or hazey's) `mods/<loader>/shared/shared.json`: a
  `grafts` list as in `s21car.json`, applied whatever cars are on (s21build `main.rs`). LNcarLoader
  (`LNcarLoader.dll`, `LNbuild.exe`) is s21carloader's successor and reads the same folder.
- A graft with `"like": null` replaces the stock entry `name` of type `ty` whole: its file has no
  `RSC8` header, `virt` is its virtual block's size, `needs` adds textures to the stock entry's list.
  The Carbonizzare steering wheel ships `carbonizzare_hi.zft` and `carbonizzare_mid.zft` this way.
- Autoport stages each as a loose file of the stock entry's name in the pack's `stream/` folder, under
  the stock entry's `RSC8` header with the graft's sizes; the stock list and the `needs` go in its
  `.needs` sidecar. A graft with a `like` (a new entry with no car to add it) is left out (logged).

#### s21 DLL (`.dll`)

- `mods/<car>.dll` is an empty on/off switch (about 14 KiB in s21 packs). A bigger DLL (`r8.dll`,
  62 KiB) is a plugin.
- A car packed in a DLL: its data section holds each file's name followed by its
  bytes, `s21car.json` last, then a table of `u64` records `(name VA, name length, data VA, data
  length)`, VAs with the image base. Found from the record pointing at the name `s21car.json`.

#### Valet (`valet.ini`)

[Valet](https://github.com/H4zeyaf/Valet) (a version of s21carloader 1.3, by H4zeyaf) reads
`mods/<car>/valet.ini` beside `s21car.json`, the car's `.dll` staying an empty switch, and does what it
asks in the game's memory as it runs (`src/loader/features.c`, `docs/valet-ini.md`). An INI file as
Windows' `GetPrivateProfileString` reads it: sections and keys in any case, the first of each counting,
a value cut at `;`. A player's `mods/<car>.ini` goes before the car's `[gauges] on` and `[sound] like`.
Without `[car] code` (the car's 64-bit name code) Valet leaves the car alone, and so does Autoport.
Valet reads it from a car folder only, not from a car packed in its DLL.

`crates/autoport-read/src/read/formats/valet.rs` reads it; `write/valet.rs` puts what is data in the
car's rows, with the s21 car's own:

| Section | What Valet does | Autoport |
|---|---|---|
| `[car]` `code`, `donor` | the car's and its donor's 64-bit name codes | read, for `[gauges]` |
| `[names]` `text1`..`text7` (`<label hex> <words>`) | texts set through a script hook (ViceHook's or VISE's `textLabelSet`) | labels of every language's `global` text table |
| `[gauges] on` | the donor's row of the game's list of live displays, once more under the car's code (`f_listed`) | the same row added to that table, `data.rpf` entry `aa7997c3187b98b9`: its root list `_0x311423E5` of items `_0x69D5BF05`, each keyed by `_0x0B939623` (the model code's bytes), as a patch; not when the car ships its own `dials.s21diff` |
| `[roof] on` | room for 64 convertibles instead of the game's 11 (`f_roofs`): the size the game asks its pool settings for by the key `f9e0c186`, replaced in code | that pool's row of `data/gameconfig` (`{u32 key, i32 size}`, 11 in 1.0.2.1) raised to 64, with the vehicle model pool |
| `[sound] like` | the engine sound the game's code picks for the car, changed in code (`f_sound`) | the same, in the game's memory ([Engine sound](#engine-sound-of-new-cars)) |
| `[item]` | the car's own catalogue item added to the game's lists in memory (`f_items`): a copy of `copy`'s row in the item catalogue (`+0x58` of the list at exe `0xabb75a0`, 0x68 bytes, `kit` at `+0x30`) and of `prices`' (or `copy`'s) in its `+0x110` list, the price data's lists (`0xabb9aa8` `+0x18`, `+0xc0`, and with `prices` `+0x30`, `+0x60`), the award list `e3a29974`, the unlock flags and the index of internal names | the same rows, through VISE's mod shop items (VISE #792, 1.3.0, `docs/modshop-items.md`): one `modshop/<car>.modshop.json` per car (`id` `autoport.<car>`), an `items` row `{ item, copy, prices, kit }` each (`write/modshop.rs`), which VISE copies from `copy`'s item and name rows (with `kit` in place of its kit) and `prices`' price and unlock rows, award lists among them, at startup. Without `prices` VISE copies `copy`'s price rows, where Valet fills two of the price lists only with `prices`. Left out: the index of internal names (not a file VISE edits; logged), and an item Valet would not add (its `code` not the hash of its `id`, no `kit` or `copy`). The log says when the car's register names the item |
| `[part1]`..`[part24]` | mod shop items of the car's own, added as `[item]` (`name`, with a script hook, labels its short and long name) | as `[item]`: an `items` row `{ item, copy, kit }`, the part's `part` as `kit`; left out without `part` or `copy` |
| `[spoiler]` | a spoiler joint turned with the speed (`spoiler.h`) | left out: runs each frame in the game |
| `[dents]` `print`, `ends`, `middle` | the share of each dent that shows, `ends` at the front and rear and `middle` at the doors (0 to 1, the player's `<car>.ini` over the car's), the car known by its undamaged corners (`dents.h`) | one dent scale for the whole car, by the package's script ([below](#dents-and-kept-parts)): approximated |
| `[keep]` `print`, `joints` | the parts of up to 6 joints never come off, with the strength -2 in the model's part records (`keep.h`) | every breakable piece of the car kept on, by the package's script ([below](#dents-and-kept-parts)): approximated |
| `valet_lights.txt` | strength, reach and size set on each light of the car's lamps as the game makes it (`f_lights_file`, `f_made`) | a light preset of the car's own, which its lamp rows name ([below](#lamps-valet_lightstxt)) |
| `valet_glow.txt` | more points of light for the car's lamps, added to the car's line of the shared models list in memory (`f_glow_file`, `f_points`) | the same in the car's model item of its `.s21models` fragment, merged into the list with VISE ([below](#points-of-light-valet_glowtxt)) |

#### Lamps (`valet_lights.txt`)

`valet_lights.txt` beside the car's `valet.ini` has `group <name>` lines, then `lamp <code hex> <group
number> <lumens> <reach> <along> <across> [<smoke 0 or 1> [<x> <y> <z>]]` lines; the player's
`mods/<car>.ini` scales a group's lumens by `[lights] <name>` and the haze by `[lights] haze` (0 to
100, else 1), and `[lights] on=0` turns them off. `read/formats/valet_lights.rs` reads it as Valet's
`f_lights_file` does (each line from its start, a lamp line with 6, 7 or 10 numbers and a group named
before it, the first 8 groups and 96 lamps) into the car IR's lamps (`crate::ir::lamps`).

Valet sets each light of a lamp as the game makes it (hook at 0x14014ae85, 1.0.2.1). Where the
light comes from [V, binary and `am_lights_proxy.ztyp`]:

- A lamp row of the car's `lights.zmt` (type `ba860a07`, 64 bytes): +0 the lamp code (Valet's
  `lamp`), +8 u64 the preset's key, +0x10 its group, +0x30 the offset on the joint (Valet's `x y z`).
- 0x14014a8e0 looks the key up among the archetypes the game has loaded, takes the archetype's light
  extension (`7af058f7`), the group of +0x10 (`76402c3c`, 24 bytes: key, array of rows), and copies
  each of its lights, made at load from the group's rows (`f54b227b`, 672 bytes; 0x14079b160).
- The keys are archetype names (`veh_proxy_marker` = `b852aeb4c73a422c`, group `20f1cded`: the Golf
  GTI, 205, Constellation, Delta S4, Puma and Fusion all use it) of `am_lights_proxy.ztyp`
  (`levels.rpf`, nested archive `611ed07d4850d4cc`, entry `7a6dfc4212c5aa60`; 55 archetypes). So a
  preset is shared, and Valet's change reaches every car with the same lamp code.

| Valet | light (0x130) | row (`f54b227b`) |
|---|---|---|
| lumens x group strength | +0x2c f32 | +0x138 f32 |
| reach | +0x0c f32 | +0x148 f32 |
| along / across (`f_half`) | +0xc0 / +0xc2 f16 | +0x274 / +0x276 f16 |
| smoke 0 sets 0x800000; 0x40000 cleared | +0x98 u32 | +0x140 u32 |
| haze, when not 1, scales | +0xe0 / +0xe2 f16 | +0x270 / +0x272 f16 |

What Autoport does instead (`write/valet_lamps.rs`, from `s21cars.rs` as the car is built):

- Reads the game's `am_lights_proxy.ztyp` once and checks its record types by the file's own schema:
  `CMapTypes` (`d98bb561`, 80 bytes, archetypes at +0x18), `CBaseArchetypeDef` (`82d6fc83`, 184
  bytes: +8 64-bit name, +0x78 name, +0x90 extensions, +0xa0 guid, +0xa8 id), the light extension
  (64 bytes, groups at +0x20), the group (24 bytes) and the light row (672 bytes, the fields above).
  Otherwise the car's lamps are left out, with why, in its notes.
- Matches each lamp row of the car's `lights.zmt` with the first lamp line whose code is its and,
  with `x y z`, whose offset is within 0.0002 (`f_there`).
- Writes `stream/<pack>/addon/<car>_valet_lamps.ztyp`: the game's file whole, its archetype list
  holding only a copy of the preset the first matched row names (as VISE's `stream-prop` `make`),
  named `<car>_valet_lamps` (64-bit name, name, guid and id), its drawable and other extension kept;
  its light extension has one group per lamp line and preset group it matches, keyed
  `<car>_valet_lamp_<n>` (n from 1; `_<m>` after it for a second preset group of the same line), each
  with that preset group's rows and Valet's values set as in the table. The new rows and groups go
  at the end of their pools, which move to the end of the file (`_grow_block`); the size the game
  keeps (+0x4E) becomes 0 and the file is padded to 64 KiB, so nothing lies across its memory blocks
  (about 2.2 MB a car).
- Points the matched rows (+8, +0x10) at that preset. No other car's lamps change: Valet changes
  every car's with the same code unless `x y z` is given.
- Leaves a row as it is, logged: a preset the game tells by its key as it makes the lights
  (0x14014ab81..0x14014abd4: `3c034112c0ae7d80` siren, `2c9f9d6292f4c1ac` headlight,
  `e9e7bce0e111fc4e`, `f2b6d0cbe6b1e19b` searchlight), or a preset group the file has not; a lamp
  with no row is logged too.
- 0x1424e8620 gives each preset key a lamp kind from
  `platform:/data/lighting/vehiclelightdata` (6 for a key it does not list), so a new key may lose
  its kind (brake or turn lamp); the car's own list at +0xbc/+0xc0 of its light component (whose
  writer was not found) would go before the preset; VISE registers an add-on `.ztyp` and asks for it
  at start, which must be before the car's lights are made.

#### Dents and kept parts

Valet changes the game's code for them; Autoport puts them in the car IR (a per-car runtime node,
`crate::ir::runtime`, filled by `write/valet.rs` `runtimes`) and writes one Luau module for all
cars that have one, `scripts/lib/autoport_runtime.luau` in the package, which its entry
`scripts/main.luau` requires first (`require("@/autoport_runtime")`; `write/runtime.rs`, the body
`write/runtime.luau`). It starts with a table of the cars by the 64-bit model code
`ENTITY::GET_ENTITY_MODEL` gives (`[car] code`; the log says when that is not the name code of the
car's model), and with VISE alone:

- looks at the vehicle pool once a second (`VISE::_POOL_SNAPSHOT`, `_POOL_SNAPSHOT_AT`, at most
  1024 vehicles), and handles each vehicle once, by its handle; one gone is forgotten;
- `[dents]`: `vise.vehicle.durability.set_vehicle_dent_scale(vehicle, scale)`, which scales the new
  bend of each hit (VISE `core/include/vise/vehicle_durability.hpp`), with one scale for the car.
  Valet scales the corners of the car's soft body back towards their place, `ends` for the two
  outer rows of corners (about 2.4 and 1.5 m from the middle) and `middle` for the inner one (about
  0.5 m), blended between 0.6 and 1.3 m (`dents.h` `dn_share`). Autoport takes the mean of the
  three rows: `(2 x ends + middle) / 3` (Valet's sample, 0.4 and 0.8: 0.53), at least 0.001 (VISE
  takes 0 as no scale of the script's). The front, rear and doors then dent alike, and only new
  dents are scaled, where Valet scales the whole offset. A car whose shares are not from 0 to 1, or
  both 1, is left as the game has it, as Valet does. VISE offers the
  function but answers every call `not_supported` (no verified way from a vehicle to its deformation
  data in 1.0.2.1, `core/src/vehicle_durability.cpp`), which VISE now documents
  ([#778](https://github.com/letilav0/VISE/issues/778), `401d4174`: "until the vehicle-to-metal
  offset is verified and linked"): the script logs that once, and the dents stay the game's until a
  VISE does it;
- `[keep]`: `VISE::_SET_ENTITY_CAN_BREAK(vehicle, false)` (VISE 0.9.0, 1.0.2.1 only), which keeps
  every breakable piece of the vehicle and of the parts fitted to it on: the whole car, not only
  the joints `[keep]` names, and not a part fitted after the vehicle was handled (VISE
  `docs/luau-cookbook.md`, "Keeping a Vehicle's Pieces On"). The strength -2 in the model's part
  records, which Valet's other hook reads, is the model's own and loads with it.

What the VISE it runs on lacks (no `vise.vehicle.durability`, a native not offered or turned off
after a fault, an answer other than a vehicle gone) is logged once in VISE's log as
`autoport: dents: left out; ...`, `autoport: keep: left out; ...` or
`autoport: dents and kept parts: left out; ...`,
and left out; with nothing left to do, the script stops looking.

#### Points of light (`valet_glow.txt`)

Lines from their start: `bar <lamp code, hex> <first point> <how many>` and
`point <x> <y> <z> <how far along the bar>`, up to 64 bars and 4000 points, other lines passed by
(`f_glow_file`). Valet then finds the car's line of the shared models list in the game's memory
and, in it, adds the points after the line's own and points each bar's lamp at its share of them
(`f_points`). That line is the car's model item, which an s21 car ships in its `.s21models`
fragment (`S21PSIN1`): reflected type `35113883`, 0xb0 bytes, the model's 64-bit name code at +8,
its points `_0xD54FAEAC` at +0x70 (an array `{u32 count, u32 capacity, u64 reference}` of 16-byte
points x, y, z, w) and its lamp groups `_0x25491BF3` at +0xa0 (a hash map `{u32 groups, u32 count,
u64 reference}` of 0x110-byte groups: 16 control bytes, below 0x80 where a slot is taken, then 16
slots `{u32 lamp code, u32, u16 first point, u16 how many, u32}`), both names in the class sheets'
own schema (`LSCH`).

`read/formats/valet.rs` `glow` reads the file into the car's `Glow` node (`crate::ir::glow`), by
`[car] code`; when the cars' shared tables are made, `write/s21build/glow.rs` puts it in the item
of that code in the car's models fragment: the item's points copied with the file's after them
(in place when they end their part of the fragment), the count and capacity raised, and each bar's
lamp's slot set to `{item's count + first, how many}`; no slot is added, so the map keeps its hash
order. The list with the fragment goes to the game as the cars' other models do
([below](#built-at-start-s21build)). Valet's "more points than the shared list has room for" does
not bind here: the points are an array the item points to, and Valet's builder (`vc.rs`
`psin_append`) and Autoport append the fragment's parts to the list freely.

Left out, as Valet leaves them, with a line in the log: a file with no bar, or a bar past its
points; an item whose points are not one array (count and capacity apart) or none, more than 8000
with the added, no lamp group or more than 16, a bar's lamp with no slot in the item, or a slot
whose own range goes past the item's points (then nothing of the file is used). Also when the
car's models fragment holds no item of its `[car] code`.

#### Built at start (s21build)

`crates/autoport-write/src/write/s21build.rs` ports s21carloader 1.3's builder (`src/builder/`, MIT,
THIRD-PARTY.txt): `S21DIFF1`, the register merge (`reg.rs`) and the car list and shared lists (`vc.rs`).
`crates/autoport-core/src/load/s21cars.rs` builds every s21 car (folder or DLL) at start into
`cache/s21/<key>` and stages it like a car copy:
- grafts with a `like` (models, the car's sheets) as new loose files in `stream/<pack>/addon/`, with
  the `RSC8` header from `virt` and the `like` entry's resource words; sheets get Vehicle Forge's loose
  names `<car>_<file>.zmt` and the 32-bit keys of `<car>/<file>` in them become those of `<car>_<file>`;
  an entry whose name is not known is staged as `0x<16 lower hex>.<ext>`, which VISE PR #613 registers
  under that key; each new model gets a `.like` naming its `like` entry ([above](#the-vise-packages-autoport-writes));
- the register fragments, the car list (`vehiclecontent`), the shared lists (models, walk, rig, rims,
  handling) and whole-table grafts into the game's tables, once for all kept cars and car copies,
  staged as for car copies (`stream/_shared/`, `overrides/platform/data/`). A pack of shared lists
  (`.s21diff`, no `s21car.json`) wins over a car's own copy of the same table. The register is the
  vehicle catalogue (`lights_and_vehicleinfo`), so the cars' records are its rows. The tints list
  (an untyped XML entry of `common.rpf`) has no name or type to stage it by and does not fit its
  room, so the cars' tint items go to vise-vfs as `tints` parts of `tables/tables.json` (VISE
  [#675](https://github.com/letilav0/VISE/pull/675), 1.3.0): vise-vfs puts every package's items
  after the stock list's last, rebuilds `common.rpf` with them and has `vise_core.dll` switch the
  game's archive signature check off in memory, so packages keep each other's tints. It does so only
  when `vise-vfs.ini` sets `allow_unsigned_archives = 1` (off by default: the tints are then left
  out, one line in `vise.log`), so whenever Autoport writes tints it logs a line asking for that
  setting. When vise-vfs cannot take them (a graft replaces the list itself), the tints are left
  out: a `common.rpf` rebuilt by Autoport would load only with the check off, which Autoport does not
  switch off. A whole graft into an archive with no type column (the
  Constellation's `game_common` audio metadata) is staged at the path the game opens it by
  (`overrides/audio/config/game_common.dat581.rel`, as for sound banks);
- the texture names a new entry's list would hold (its donor's list in the game's index, plus
  its `needs`): a loose file carries no list, so they are written as `.needs` sidecars, as for
  Czft's name-only textures. The Golf GTI's 9 and the
  205's 1 `needs` are keys of `data/ttdb/vehicles/` pools (checked on 1.0.2.1).

On Linux this goes through PengVIn's port of VISE. New entries known only by key, as the Golf GTI's
and the 205's three wheel `.zdr`, are staged as `addon/0x<key>.<ext>`, which VISE registers by key
(add-by-key, VISE #608, PR #613). A car whose `.dll` switch is renamed `.disabled` is off.

### LNcarLoader (`lncar.json`)

LNcarLoader ([cmury10/LNcarLoader](https://github.com/cmury10/LNcarLoader) 1.0.1, `LNcarLoader.dll`,
`LNbuild.exe`) is s21carloader's successor. A car is `mods/<car>/lncar.json` (any case) beside its
three models:

```json
{ "name": "mycar01", "displayName": "Grotti My Custom V8", "baseCar": "carbonizzare",
  "audio": "carbonizzare", "raytracing": "full",
  "models": { "hi": "mycar01_hi.zft", "mid": "mycar01_mid.zft",
              "low": { "path": "mycar01.zft", "virt": 65536 } } }
```

The builder (`src/builder/src/main.rs`, `process_declarative_car`) reads `models` and `raytracing`;
its README spells them `zfts` and `rtMode`. Autoport reads both spellings. A manifest without
`baseCar` is laid out as an `s21car.json` (`grafts`, `register`, `parts`): refused, with a note to
rename it. Made into a car copy of `baseCar` named `name` ([below](#new-cars-vicerpfs-car-copy)):

| Key | LNbuild | Autoport |
|---|---|---|
| `name` | the car's name (64-bit key of it lowercased) | the copy's name, lowercased; letters, digits and `_` only |
| `displayName` | Menyoo's `names.json` | the copy's shown name (default `name`) |
| `baseCar` | register, five `packs.rpf` sheets, walk and tints rows cloned from it | `car copy`: its records, content list and handling rows, labels, and catalogue rows cloned from it |
| `audio` | `joaat(audio)` (default `baseCar`) as `audioNameHash` (`e59aa857` +0x0fc) | the same, by the field's name, in the catalogue row and the copy's `vehicleinfo`; `""` keeps the stock car's; the game looks the sound up by the model's name, so `audio` is also set in its memory ([Engine sound](#engine-sound-of-new-cars)) |
| `models.hi`, `.mid`, `.low` | a path, or `{ "path", "virt" }` | over the copy's `<car>_hi.zft`, `_mid`, `<car>.zft`; with its `RSC8` header as it is, else under the copy's model's header with its own sizes (`virt`) |
| (models' textures) | the model's external texture keys plus the stock model's list, as the new entries' list | the stock model's list (`.like`), and the keys of the textures of the game the models' shaders name outside their own dictionary (`inspect_zft`, read from each model's virtual block) in a `.needs` sidecar beside each model: vise-vfs holds those while the model is loaded |
| `raytracing` / `rtMode` | `core_bvh4.rpf` shapes cloned from `baseCar` as they are (`full`: each tier's; else `_hi` and the low one) | not cloned (logged): the stock car's tree as it is, which the game has no use for on another model, as an s21 car's donor copy ([above](#s21carloader-s21carjson)): the game builds a model's tree from the model when it has none |
| `modelsPart`, `modelsDonor` | an `S21PSIN1` models list part, renamed | left out (logged): the copy's models list names its models |
| `patches` | `S21PTCH1` files (`.s21patch`), made `CARPATCH` files for the plugin | read as an s21 car's ([below](#s21-shared-lists-s21diff)): same-length byte ranges of the game's files, each checked against the game's bytes; a texture pool's made `.dgtex` replaces |
| `enabled` | `false`: off | `false`: off |

`mods/LNcarLoader/cars.json` (`enabled`, `disabled`, `auto_enable_new`) turns cars on and off: a car
it lists as `disabled`, or that it does not list as `enabled` with `auto_enable_new` false, is off.
Read when the pack ships it. LNcarLoader's `shared/shared.json` is s21's
([above](#s21-shared-grafts-sharedsharedjson)).

Unlike LNbuild, the copy gets no walk or tints rows of its own, as other car copies.

### Bikepack (`.bikepack`)

Seen in the NR750.

A zip: `pack.json` (`name`, `title`, `base` the donor, `credit.license`, `handling`, `lamps` and `box` edits)
and `bike/*.zft` (`RSC8`, all 5 local packs), plus one `.zmt` per record (`vehicleinfo`, ...), its
keys already the new car's (`<name>/vehicleinfostr`). Built as a car copy of `base` with the pack's
models and records over it ([below](#new-cars-vicerpfs-car-copy)). A `handling` key is `<record
type>/<field>[.<field>]` (hex hashes, `[i]` a list's item), its value the numbers: set in the
copied handling record (Bike Installer `lists.py` `Handling.add`; a list of another length, such as
the gears, is written whole). A lamp is two points, where it was and where it is: each lamp point of
the copied class item (`35113883`, field `d54faeac`) moves as the nearest lamp's first point moves;
`box` (lower then upper corner) is that item's `9c727d67` (Bike Installer `lists.py` `asset_map`, which
writes them at fixed offsets of the row; the fields were matched to them by value on a car copy).

### VISE package (`stream/`, `.dgtex`)

Seen in the Celta 2014; `.dgtex`: [Loose models and `.dgtex`](#loose-models-and-dgtex-laferrari-svj-roadster-m1000rr-modelos).

`mods/stream/...`: files replace the game's by name (`akane_hi.zft` -> model `akane`).
`mods/stream/.../addon/...`: new files registered with the streamer.
A name the game does not have is a new car wherever it sits (it needs catalogue entries);
`<stock model>_...` is one of that car's parts, replaced by name.
New cars beside a whole vehicle catalogue the pack ships (`lights_and_vehicleinfo.zmt`, the V Cars
packs'; both ship the same one) load: given the game's folder, the records it adds to the game's
(`Reg::own`) go in the register fragment vise-vfs merges at its start, as a Czft add-on's do, and
the catalogue is no longer staged whole, so other packs' rows are kept. Its add-ons need no donor.
A catalogue that changes any of the game's records, or does not read, stays whole. vise-vfs's merged
register (the game's, with the register fragment) would replace it, so when Autoport hands vise-vfs a
fragment, it merges the fragment into the first such catalogue itself (`s21build::register::merge`)
and stages that in its place, with no `register` in `tables/tables.json`: the Golf R Mk7.5's 48
changed records are kept beside the s21 cars' and add-ons' rows (checked with made-up registers
only). When the merge fails, it stays whole and loses, as before.

The V Cars packs 1.3 (Pack 1, 2, 3 and the Vigilante) keep their cars in `mods/stream/gta5-pack1/`
but stage the files the packs share in a copy each: `mods/gta5cars/<NNNN-pack>/files/<path>.bin`
(`files/` standing for the pack's root), which the pack's own plugin (`plugins/gta5cars-<pack>.asi`,
not run) puts in place at start. The copy is read in place of those files: of the kept packs'
copies, the one the plugin picks (0010 for Pack 1, Pack 2 and the Vigilante, 0015 for Pack 3).
The packs' copies differ only in the handling table (Pack 3's has one more row change, the BR8's
grip); all four catalogues are the same file.

How the plugin picks (the 1.4.0 loader of Pack 1 1.5 and Pack 2 1.7, the two `.asi` the same
file, a Rust build, read with objdump, not run): it lists the folders of `mods\gta5cars\` that hold
a `files` folder (the plugin's loop at RVA `0x3B7C`), sorts their names (only for its log, "packs found in
mods: ..., sets: ..."), and keeps (RVA `0x8490`) the one whose name is a 4-character number (the text
before the first `-` is 4 bytes, read as a `u32`), `-` and a non-empty name, with the highest
number, of equals the greatest name (a byte compare): `max` over `(number, name)`. Each pack's
plugin is the same code, so every installed pack's plugin picks the same copy, not its own; its log
says "using <folder>: copied <n> files" or "already in place". Autoport picks as this plugin does
(`StagedCopy::chosen`, `read/scan/staged.rs`): of the 1.3 packs the Vigilante's `0010-vigilante`
over `0010-pack1` and `0010-pack2` (Pack 3's `0015-pack3` over all); the 1.3 plugins themselves
were not at hand to check that they pick the same way.

Pack 1 1.5 and Pack 2 1.7 keep that layout, the same folders and the same staged files; only the
copies' numbers changed: `0018-supercars` and `0020-pack2` (their 1.3 was `0010-*`), so with both
installed Pack 2's copy is used.
Their handling tables (3,932,704 bytes) and audio metadata are the same file; their catalogues
differ (46,858,256 and 46,989,328 bytes; 1.3's 45,285,392), as do their `gta5cars_parts.luau`
(Pack 2 1.6 gave the Glendale and the 9F their parts). Both plugins are now the 1.4.0 loader
(Pack 3 1.3's hooks, below, now in Pack 1 and Pack 2 too): the changelogs of 1.4 ("the pack now
raises that room as the game starts") and Pack 2 1.5 ("waits for VISE") name those two hooks.
- `lights_and_vehicleinfo.zmt`: staged in each V Cars pack's folder and read as above, the same
  records once. It holds the rows of all 65 cars of the seven packs (1.0.3's held 25: Pack 1's and
  Pack 2's), installed or not: a row whose car has no files adds records nothing streams, as the
  packs' own install does; only installed cars are add-ons and count for the vehicle model pool.
- `platform/data/vehiclehandling.zmt`: the game's handling table with each car's row appended (the
  PSIN blocks grown at their ends, one array moved), taken as an `S21PSIN1` fragment of rows into
  the shared tables with the other new cars' (`load/copies.rs`); left out, logged, when it is not
  the game's with rows appended. 1.0.3 shipped it loose (`mods/platform/data/`), which Autoport
  did not read.
- `audio/config/game_common.dat581.rel`: staged whole in `overrides/` (below). 1.0.3 shipped it
  loose too, also not read.
- `scripts/*.luau.bin` and `plugins/car_traffic.asi.bin`: set aside, as any pack's scripts and
  plugins. The pack's own plugin (`gta5cars-<pack>.asi`, read with objdump, not run) also hooks
  the game's code, three ways (1.0.2.1 places):
  - the two calls of the pool size lookup (`+0x50CEF40`, `{name key, size}` rows read from
    `data/gameconfig`) for `CVehicleModelInfo`, at `+0x5ABBD40` (the pool) and `+0x5CA7ECC`
    (the sum of the model pools): it answers at least 512. That is the row Autoport raises in
    `data/gameconfig` by each new car it loads, so no hook is needed;
  - Pack 3 1.3 and the 1.4.0 loader (Pack 1 1.5, Pack 2 1.7): the asset stores' size calls
    (`mov rcx,[rdi+8]; mov edx,[rdi+0x10]; mov r8d,eax; mov r9d,esi; call`, 35 in the game), answering at
    least 96,000 for `FragmentStore` (the `.zft` store; 64,600 in the game's `data/gameconfig`).
    Autoport raises that row to 96,000 too whenever it adds models (`write/gameconfig.rs`);
  - the same packs, the "wait for VISE before reading the sound list" of Pack 3's 1.3 changelog: the
    two file device calls (`+0x643CD0`, at `+0x259FC7F` and `+0x259FCB5`) of the audio metadata
    loader (`+0x259FBC0`, which opens `audio:/config/<name>.dat<n>.rel`) are hooked: when the pack's
    `mods/audio/config/game_common.dat581.rel` exists and `vise_core.dll` is loaded, the first call
    waits (1 ms polls, up to 30 s) until vise-vfs's file device hook is in (the game's
    `fiDevice::GetDevice` thunk, `+0x968480`, no longer a jump to its own body at `+0x968490`), so
    the game reads the pack's file and not its own. vise-vfs puts that hook in when VISE loads its
    plugins (its early-attach watcher; it has no `vise_plugin_start_early`), so a game that reads
    its audio metadata before then reads the stock file whatever Autoport stages in `overrides/`.
    Not reproduced: it needs a hook.

vise-vfs takes a `stream/` file as one game entry: `0x<16 hex digits>` is its number, any other name
the name hash of its stem; of two files of one entry and type it keeps the first by path
(`stream_index.hpp`, "stem collision"), whatever the packs' order. Autoport stages one per entry
(`crates/autoport-write/src/write/entries.rs`): its own shared tables (`_shared`, `_tables`) first,
then the packs in load order; each other copy is left out and logged. Vehicle catalogues are all
read as above; of those that change the game's records the first stays and the others are left out.
Whole copies are not merged: the Golf R Mk7.5 ships `common_vehicle`, `lights_and_vehicleinfo` and `vehicles_cars_compact` grown
(20,381,696, 27,197,440 and 97,776 bytes; the game's are 16,266,704, 26,083,328 and 59,552), so
another pack's byte changes to the game's copies (the M2 1.3.0's recipe) have no place in them: with
both, the first pack's table loads.

A pack may ship a VISE of its own (the Golf R's `ZoomStream`: `vise.ini`, its core renamed
`ZoomStream.dll`, `plugins/`): those are loaders the pack bundles, never used; its `mods/stream` and
`mods/textures` load as any other.

#### VISE packages in a pack (`packages/<id>/`)

A folder with a `vise.mod.json` (VISE `docs/modding-guide.md`), as car packs ship for
[Hazey Car Loader 2.0](https://github.com/RandomNoob402/Hazey-Car-Loader-2.0), which copies the
files of `packages/<id>/` of the types it lists into VISE's `packages/`, but for its `scripts/` and
`plugins/` (`code/app/stream.ps1`, `StreamRows`). Seen in CarBox's BMW M4 (only `scripts/`, `assets/` and the manifest).
`autoport convert --type addon` writes one ([MODDING.md](MODDING.md)), which loads from `cars/` as
it is. Its folders:
- `stream/`: a VISE package (`stream/`), read as any `stream/` folder (above), but its new cars, when the
  package's register `clone` rows name each of them (`as`), are ready: vise-vfs builds their
  catalogue rows from their donors' (each model's `.like` staged beside it); `textures/`: its `.dgtex`, as
  [loose models and `.dgtex`](#loose-models-and-dgtex-laferrari-svj-roadster-m1000rr-modelos).
- `scripts/` and `plugins/`: set aside, as Hazey's loader leaves them and as any VISE package's
  are (only flat `scripts/*.luau` of no package run from Autoport's package); `assets/`, which only
  those scripts load, with them (logged).
- `ranges/ranges.json` (`vise.byte_ranges.v1`, `read/formats/byte_ranges.rs`): byte ranges, served
  as a range pack's ([`ranges/ranges.json`](#the-vise-packages-autoport-writes), its `expect` or
  `expect_sha256` checked against the game). A manifest vise-vfs rejects (it does not parse, a key it
  does not know, a path it does not take) is left out whole, a range it skips (data file missing,
  empty or past 64 MiB, `expect` not as long as the data) alone; logged.
- `overrides/<mount>/<path>`: whole game files, staged at the same place in Autoport's package.
- `patches/` (`.vpatch.json`, `preset.json`): staged whole in `patches/<pack>/`, where vise-vfs reads
  them (to four folders deep) as from the pack's own package; their `priority` and `id` order them.
- `tables/tables.json` (`vise.table_merge.v1`) and `entries/entries.json` (`vise.stock_entries.v1`),
  read as VISE 1.3.0's vise-vfs reads them (`read/formats/vise_rows.rs`, `src/table_merge.hpp`,
  `src/stock_entries.hpp`): a manifest that does not parse, is past 1 MiB, has a key it does not
  know, a path it does not take (empty, absolute, `.` or `..` segment, past 250 bytes, `:*?"<>|`),
  a list past 256 items or a value out of its limits is left out whole; a data file missing, past
  64 MiB or that does not decode, alone; logged. Autoport writes one VISE package, so it merges the
  packages' rows into its own `tables/` and `entries/` as vise-vfs merges packages
  (`ir/vise_package.rs`), in VISE's package order `(load_order, id)` (their `vise.mod.json`), after
  the packs' own cars, when the game folder is known:
  - `register` (an `S21REG01` fragment), `vehicles` and `parts` go on a car of no name, merged with
    the other cars' rows: one register fragment, the names joined, each list's parts joined (the
    same part once), handed to vise-vfs or merged by Autoport as any car's
    ([`tables/`](#the-vise-packages-autoport-writes)).
  - `diffs` of stock entries: checked against the game as vise-vfs checks them (the entry there,
    of the type `ext` names, the stock bytes the diff was made for); one that fails is left out.
    Two diffs of one entry are joined into one, applied in package then manifest order, so the
    later wins where both change a byte; one naming another archive for the entry than the first,
    or made over other stock bytes, is left out. A diff of a shared table (`entry` a table's name
    or key) is left out: Autoport merges the tables' rows itself. An entry another car of the packs
    already changes keeps that car's (logged).
  - `clone` rows: carried into Autoport's manifest. Of two clones of one name into one table the
    earlier package's is kept; a clone of the register into the name of one of Autoport's add-ons
    (cloned first) is left out, as is one past 256 clones. A clone of a table Autoport stages whole
    (the register patched or built over a pack's catalogue, the walk list patched) is left out:
    vise-vfs's merge of that table would replace Autoport's copy. A register `set` number past 32
    bits leaves its clone out. A `handling` clone (VISE 1.3.0) keeps its `set` numbers as given.
  - `entries`: joined into Autoport's `entries/entries.json`, each by its `key` or its `name` (VISE
    1.3.0; the name's hash counts as its key), with its `diff` (an `S21DIFF1` below `entries/`,
    staged in `entries/diffs/`; one missing or that does not decode leaves its entry out); of one
    key the earlier package's is kept, and those past 256 are left out.
  - the models they add (the `vehicles` names, the names of the `register` fragment's records, the
    `as` of `register` clones) count for the vehicle model pool of `gameconfig`, each once with the
    packs' own add-ons.

  With no game folder, all of this is left out, with one row per package (`reason`: no game folder).

### Loose add-on sets (`stream/addon/`, `_vehicleinfostr.zmt`)

Seen in the Mercedes A45 S (its page links Vehicle Forge) and the Ford Mustang GT3, both by kiki:
`mods/stream/addon/<car>.zft`, `_hi`, `_mid` (`RSC8` 0x62) and `<car>_vehicleinfostr.zmt` (`RSC8`
0x03), Vehicle Forge's add-on set ([below](#vehicle-forge-rvr-packageini-packagejson)), with no
`rvr-package.ini`, `package.json`, vehicle catalogue or `index/addons.tsv`. Their own plugin
(`kiki_voitures.asi`, `kiki_mustang.asi`) adds the car to the vehicle catalogue at start: it holds
the catalogue's changes zlib-compressed in a form of its own (the Mustang's writes
`mods/stream/lights_and_vehicleinfo.zmt`). That is all it does for the script: the Mustang V3's
exports only `vise_plugin_init`, imports only file, path and hash calls (`KERNEL32`, `bcrypt`), and
its texts are about the catalogue (strings read, not run). The Mustang V2's holds those changes as
two zlib streams (at file offsets `0x40c80` and `0x4d300`, 26,083,560 and 26,084,532 bytes inflated,
the first naming `kiki_mustang`, the second `kiki_a45`; the game's catalogue is 26,083,328 bytes), in
a layout not read yet. Autoport builds the car's rows itself (below), cloned from the donor's, so the
plugin is neither run nor shipped.

The pack's Luau script (`scripts/kiki_<car>.luau`) needs VISE alone. It finds the car by its model
(`vise.mm3_64("kiki_<car>")`, the name of the copy below) and, with VISE's natives and `vise.*`:

- plays the `.wav` loops below `scripts/sounds/<car>/` by the engine's rpm
  (`vise.audio.engine_bind`: idle, low, mid, high), the start and, on the A45, pops and bursts
  (`vise.audio.play_at`), at the car's rear for the camera (`vise.audio.listener`);
- on the Mustang, makes the dashboard: its 26 props (`mtdb_*.zdr`, models of `mtdb.ztyp`, drawn with
  `mods/textures/mtdb_*.dgtex`) spawned with `VISE::_CREATE_OBJECT_TRACKED` and attached to the car
  (`ENTITY::ATTACH_ENTITY_TO_ENTITY`): a logo at start, then the needle turned by the rpm, speed and
  gear as digits, the shift lights;
- opens or drops panels in crashes, takes off wheels a garage fits, keeps the car where it was
  parked in the save (`vise.gameui.save_set`), and offers spawning and keys through the KIKI MENU
  mod (`kiki_menu.luau`, `vise.exports`); without that mod a subtitle says so once, and Autoport's
  menu spawns the car.

Autoport carries such scripts, for any pack (`ir::script`, `write/pack_script.rs`): a
`scripts/<name>.luau` directly in a folder named `scripts` that is no VISE package's (no
`vise.mod.json` beside it), of at most 1 MiB, loading no module of its own, is a module of the
package, `scripts/lib/autoport_pack_<folder>_<n>.luau`, which the entry runs after the runtime
module, each on its own (one that fails to load is logged in VISE's log and left out). The module
is the script with one statement before its first line, after its `--!` directives (its lines keep
their numbers): `local vise = require("@/autoport_packs").view("<folder>");`. Through that view
(`scripts/lib/autoport_packs.luau`, `write/pack_script.luau`):

- a sound path (`vise.audio.play`, `play_at`, `engine_bind` loops) names the pack's copy,
  `@/assets/<folder>/<path>`: a package script's plain path names VISE's own `scripts/` folder
  (VISE `plugin.cpp`, `resolve_audio_path`), where a flat script's sounds are;
- its `vise.storage` keys are `<folder>/<key>`: the package's modules share one storage file, where
  flat scripts have one each;
- its tick and unload handlers run from one of each per pack: VISE takes 8 per script
  (`handler_limit`) and the entry has 2, so the scripts of at most 6 packs run (the next are left
  out, logged); one that fails is stopped alone, logged.

The files below the scripts' folder that they load (`.wav`, `.opus` and the `.txt` credits beside
them, not `lib/`) go in `assets/<folder>/`; the props beside the set (its folder's `.ztyp` and
`.zdr` files) in `stream/<folder>/addon/`, where vise-vfs registers an add-on `.ztyp` and its models
(VISE `docs/custom-props.md`); the `.dgtex` in `textures/<folder>/`, as any pack's. The package's
files outside its asset folders stay within VISE's caps (2048 files, 32 MiB): a pack past them is
left out, logged. The log says what went in, e.g. `mustang-gt3-V3.zip: 1 VISE script(s) run from
the package (kiki_mustang.luau), with 7 file(s) they load in assets/<folder>/ and 27 prop(s) in
stream/<folder>/addon/`. The picture KIKI MENU shows (`scripts/sounds/kiki/<car>.png`) is left out:
that mod loads it from its own folder.

The same author's [Golf 7 R stage 4](https://gta6-mods.fr/en/golft-7r-stage-4/) (V5, V9) and
[Skyline R34](https://gta6-mods.fr/en/nissan-skyline-gt-r-r34-2-fast-2-furious/) (V3, V8) have no
car of their own: the script (`scripts/golf7r.luau`, `scripts/skyline.luau`) attaches the props of
`mods/stream/addon/` (`golf_<part>.zdr`, `r34_<part>.zdr`, a `.ztyp` each) to the bones of a stock
car it finds by model (`tailgater2`, `elegy`), and plays its `.wav` files. The `stream` folder is
read as a VISE package (`stream/`) (no car: its props go in whole, where vise-vfs registers them), its
`.dgtex` as textures, and the script is carried as above. V9 and V8 add `<prop>.zdr.needs`
sidecars (the stock texture keys a prop holds, 5 for the Golf, 8 for the R34, under a `#` comment
line), staged beside the props as the pack ships them, and use `vise.storage`;
the R34 loads VISE's shared module `world_helpers`.

Engine sound: the wav engine plays over the game's engine sound of the car and does not silence it,
as in the pack's own install, where the new model gets the game's spare sound: no native of 1.0.2.1
turns a vehicle's engine sound off, no field of the audio objects is known to, and VISE's
`mute_stock_engine` is not in a release yet ([PLAN](PLAN.md#pending-on-dependency-updates), VISE
[#793](https://github.com/letilav0/VISE/issues/793)). So the car keeps
its donor's engine object in the merged `game_common.dat581.rel`
([below](#engine-sound-of-new-cars)), under the wavs, as any add-on. The pack's own copy in VISE's
`scripts/` folder, if left there beside Autoport, runs too: two engine sounds and two dashboards.

The set's `vehicleinfostr` is its donor's with the owner slot set to the car's model key, as
PROJECT OASIS's ([below](#oasis-vicar)): both cars' are `phoenix/vehicleinfostr` (130,544 bytes on
1.0.2.1), the A45's with 4 more bytes changed. A `stream` folder whose new cars are each such a
complete set, and that ships no catalogue, is read as one car copy per car: at build, the donor is
the stock car whose `vehicleinfostr`, owner slots cleared, differs from the set's in the fewest bytes,
at most 64 (`write/oasis.rs` `nearest`); its models and data files go over the copy, as for a
Vehicle Forge add-on, and the copy's catalogue rows are cloned from the donor's. Files beside the set
that are no part of it are left out (noted). A set none of whose stock cars is that near is
refused with that reason; new cars without such a file stay as before (🔴, no donor known).

### Sound banks (`audio.rpf`)

`audio.rpf` has no type column. Its sound banks start `ADAT` and are written as `.awc`. Its metadata files
are V-style `.rel` files: first `u32` the type (`581`, `20`, ..., as `151` in `game.dat151.rel`), then the data
length. They are opened by path, `audio:/config/<name>.dat<n>.rel` (the executable has `audio:/`, `config/` and
`%s%s/config/%s.dat`), and the entry's key is the name hash of `config/<name>.dat<n>.rel`. The names are in a
text entry of the same archive, one `<group>:<name>:<kind>` line each (`BaseCommon:game_common:GameObjects`).
In 1.0.2.1, `audio.rpf/224809cfb0444ed7` holds 18 entries; `game_common.dat581.rel` is
`0x1f59393d72ae05bb` (19,947,076 bytes), `optamp_common.dat20.rel` `0x50834383f0e47910`. The same list is in
[PercyStar #18](https://github.com/rpatty-dev/PercyStar/pull/18). Written for VISE as
`overrides/audio/config/<name>.dat<n>.rel` (vise-vfs's loose mount, `mods/<mount>/...`).

These packs also change audio metadata files shared by every car (`game_common.dat581.rel`). Where
they are staged as files (Windows), one file per path holds every kept pack's ranges over the stock bytes, the
higher priority pack's winning where two overlap (the log says where; `write/overlay.rs`).

`game_common.dat581.rel` (type 581) is laid out as vicerpf reads audio settings
(`src/audiosettings.rs`, `crates/autoport-ir/src/audio.rs`); 1.0.2.1's reads to its last byte and
writes back the same bytes. After the type: the objects' data (a word `045a88ea`, then the objects,
each starting with its type, a byte), the groups, a part of 4 bytes not read, an index of the
objects by the `joaat` of their name (`{u32 key, u32 offset}`) and one by their 64-bit name hash
(`{u64 key, u32 offset}`, the same 115,183 objects at the same offsets), both sorted by the key's
low byte and then the key; then three lists of places (offsets in the file, 8 past the data's: the
third's hold group numbers), the names of other files' objects (`{u32 name, u32 flags}`) and the
places that hold an index among them. An engine (type 9) is keyed by its model's name (`akane`,
`jugular`). 285 of the 288 objects of type 255 are sorted key lists: the word `7fffffff`, a count,
records `{u32 key, u32 offset}` or `{u64 key, u32 offset}` sorted by key, and, but for the data's
last object, two words `0` and `1`. Two of them hold the type 9 objects (260 of the 262), by 32-bit
and by 64-bit key. Their offsets are in no place list: a list stays valid only while what it names
does not move.

The V Cars packs 1.3 ship the whole `game_common.dat581.rel` with sounds of their own: the game's
file (1.0.2.1) with objects appended to its data, and the indexes and place lists grown with them,
and 132 names more. They add three objects per car for 66 cars (types 9, 168 and 139; the type 9 one
keyed by the `joaat` of the car's model name, `adder_gta5`, the name the game looks the sound up
by), and copy 4 of the game's sorted lists (type 255) to the data's end, with 66 items more each;
no byte of the game's data changes; the index points at the copies, the old ones stay where they
were. A car's own sound then plays by its model's name, and the engine sound hook (below) leaves
these cars alone (they have no donor). The Lamborghini Revuelto add-on C41 (`registry/<variant>/mods/`
of its [Vehicle Forge](#vehicle-forge-rvr-packageini-packagejson) package; both variants hold the
same file, 19,952,536 bytes) ships one made the same way: one type 9 object (116 bytes at the
data's end) keyed by its model's name (`joaat` `afa2e334`, 64-bit `b2002d3d29a819e5`,
`lamborghini_revuelto_workshop_gta5`), the vitello's (`78529595`) with 8 bytes more (`u32` 0, `u32`
1), so it plays the vitello's sounds; 2 of the type 255 lists (`fe43d92c`, `d854b167`) copied to the
end, grown by 8 and 4 bytes; and 2 values changed in place in lectro's type 139 object (`joaat`
`4e160836`, 64-bit `c2cd4ac2f982ae7f`, reached from lectro's type 9 `26321e67` through its type
168 `6052b957`): the `i32` at +0xD8 300 -> 500 and at +0xDC 0 -> 800. Those two are the [Ducati
Streetfighter V4 S](https://gta6-mods.fr/en/ducati-streetfighter-v4-s-replaces-lectro/) v21 sound
pack's change: its `ducati-sound.dat` ranges over `audio.rpf` change exactly those bytes of this
file. Both packs are Kagasaki's: the Revuelto's file was likely made over a game with the Ducati
pack installed. Served whole, it carries the change. What the two fields are is not known; of the
253 type 139 objects (540 bytes each), most hold multiples of 100 there. Two such files are merged
into one (`read/audio.rs`, `write/audio.rs`): each pack's whole file is read against the game's as
what it changes: its own objects (bytes, places, the names they use, the key lists that list them)
and the bytes it changes in place in the game's objects. A file that keeps no byte of the game's
data, moves an object other than a key list, or changes a place stays whole and loses, with a line,
as before. Of a file that adds objects, the changes in place are left out with a line: they are
the game's it was made over (the Revuelto's are the Ducati pack's). One file, served whole at
`overrides/audio/config/game_common.dat581.rel`, then holds the game's data with every pack's
changes in place, each pack's objects appended (an object two packs add the same, once; of two
that differ, or two changes of one byte, the first pack's in load order, with a line), each add-on's
engine sound (below), and each key list that gets objects copied past them with its records in
order; both indexes point at the copies and are sorted again, the names table gets the new names
once. Checked against the packs' files: with the game's, the V Cars pack's and the Revuelto's read
this way, the merged file holds every object of each with the same bytes and every key list with
the same records (a list copied as the data's last object loses its two words in the packs' own
files, and keeps them in the merged one). A pack's byte ranges of `audio.rpf` (a sound pack, such as
the Ducati pack's `ducati-sound.dat`) that fall in this file's stored bytes are laid into it too
(`session/fold.rs`): they are laid over the archive's stored bytes, the entry is read as the
game reads it (decompressed and decrypted), and what that changes in the game's file joins the
packs' changes in place, in load order (of two changes of one byte, the first's, with a line). An
add-on whose donor's object they change gets the changed bytes in its copy. The log names each
pack's ranges laid in and the objects they change (`<pack> / <component>: N byte range(s) of
audio.rpf laid into game_common.dat581.rel; changes object(s) 4e160836 +0xd8 (1 byte(s)), 4e160836 +0xdc (2 byte(s))` for the Ducati pack).
Its other ranges of `audio.rpf` (sound banks) are served as they are; those in the file are
served too, unread while the whole file stands in for it. Ranges that cannot be laid in (one
across the file's start or end, one that does not check against the game's bytes, a change the
file's reading refuses, such as a place) are hidden by the whole file, with a line saying why.

### Engine sound of new cars

The game (1.0.2.1) picks a vehicle's engine and exhaust sound by its model's 64-bit name hash among
the objects of type 9 of each loaded audio objects file, so a new model gets a spare one;
`audioNameHash` in the catalogue does not change that. Two ways give it its donor's:

- **Data** (`write/audio.rs`): in the merged `game_common.dat581.rel` (above), each new model gets
  a copy of its donor's type 9 object under its own names (`joaat` and 64-bit hash of its model
  name, lowercase), in every key list that lists the donor, with the donor's places and names. A
  model that has an object of its name (a V Cars car) keeps it; a donor with no type 9 object of
  its name gets no copy; each is logged. This needs only VISE (vise-vfs serves the file).
- **Hook**, only for the new models the merged file does not hold (no game folder known, the
  game's file not read, a donor with no type 9 object of its name, the file not written): the
  hosts set the donor's sound in the game's memory, as Hazey's `hazeyloader.dll` does
  (`crates/autoport-runtime/src/sound.rs`, after its `loader/source/hazeyloader.c`). With every new
  model in the file, no hook is put on. The log's line for a model in the file ends `, from
  audio/config/game_common.dat581.rel`. Not covered either way: a game that reads the audio
  objects before vise-vfs serves `overrides/` (PLAN.md, VISE issue) gets no copy; the hook no
  longer stands in for those models. VISE puts the hook on (its function hooks, `register_hook`,
  ABI 1.6); Autoport writes no game code. It stays until VISE
  [#774](https://github.com/letilav0/VISE/issues/774) (an engine sound alias per model) is
  released.

- **Donor**, per new model that loaded, the first of: the car's own (an s21 car's `"sound"`, Hazey's
  cars; or `"audio"`, LNcarLoader's, in `s21car.json` or `lncar.json`), Valet's `[sound] like`, the stock car it is made from or like
  (a car copy's donor, an s21 car's model grafts' `like`), its catalogue rows' donor. Each is logged
  (`<car>: engine sound of <donor> (...)`). The sound id is the donor's name's `joaat`.
- **Where**: the game's sound lookup, `lookup(audio, spare)`, found through its one call by the
  bytes around the call (as LNcarLoader's `k_car_audio` finds that code; in 1.0.2.1 the call is at
  `+0xDEF2C3` and the lookup at `+0xDEF480`). The lookup first takes the sound id at `audio + 0x62C`
  when not 0 (and clears it), then the model's name, then `spare`; an id with no sound falls through to
  the model's name. VISE hooks the lookup at its entry (Hazey redirects the call; the arguments are
  the same): for a vehicle (`audio + 0xB0`) whose model (`+0x20`) has a name hash (`+0x60`) of ours
  and an id of 0, the hook writes the donor's id there, then calls the lookup as it was (VISE's
  `original`). A set id is never overwritten. `expected` is the lookup's first 7 bytes as read: its
  own (`push rsi; push rdi; push rbx; sub rsp,0x30`), or another mod's jump (an engine swap mod's
  detour, which VISE chains after the hook) and the bytes after it.
- **Windows** (`autoport.asi`, `crates/autoport-vise/src/sound.rs`): the lookup is found in the
  image's memory after the launch's work on the early thread (else at init, in the image VISE's
  `target_image` names); at init the plugin asks VISE for the hook.
- **Linux** (`crates/autoport-pengvin/src/sound.rs`): the `PengVIn` mod finds the lookup in the
  game's own bytes (`original_bytes`, under any other mod's patch) in its init; when the port starts
  the plugin, the plugin asks the port's VISE for the hook, a link in `PengVIn`'s detour chain of the
  lookup.
- Left alone, logged: the code not found once (another version of the game, or a mod that rewrote it,
  such as LNcarLoader's own fix; on Windows a patch over it is named with the module it leads into),
  the call going out of the game (another mod redirected it, such as Hazey's loader before the
  lookup was found), the lookup starting with neither its own first bytes nor a jump, a VISE
  without `"hooks"`, or VISE refusing the hook (its log says why).

### Own engine sound (hazey's `SOUND/`)

Hazey Car Loader 2.0 ("HAZEY AUDIO | SCHEMA 1", its `SOUND.txt` and `code/app/sound.ps1`) plays a car's
own recorded engine over the game's. It loads no new pack format: standalone cars are s21 cars
([above](#s21carloader-s21carjson); its hazeybuild 3 leaves out one car that does not read or clashes
with another and builds the rest), replacements are [AUTOPAK1](#autopak1-cardat), [range `.dat`](#kagasaki-byte-ranges-dat) and
[`.antes`](#beforeafter-blocks-antes) packs, and VISE cars are [`stream/`](#vise-package-stream-dgtex) files;
what it adds is the sound pack (`read/formats/hazey_sound.rs`, `read/scan/hazey_sound.rs`).

- **Where**: `SOUND/` (any case) next to `mods/` of a pack holding one s21 car, else
  `mods/<car>/hazey-sound/`; `SOUND/` next to the `files/` of a `car.dat`. Below it, the one folder
  holding `idle.wav` (at any depth: the S65 3.1's `SOUND/scripts/s65w222_v12/`); two such folders:
  left out.
- **Files**, beside `idle.wav`: the loops `idle`, `low`, `mid`, `high` (all four needed); the gear
  shifts `dsg1`, `dsg2`, `down1`, `down2` (none, the `dsg` pair, or all four); the effects `pop1` to
  `pop3`, `turbo` (after a pull, when the throttle lifts) and `start` (entering at rest). Each
  `.wav` at most 24 MiB. Other files there (the pack's own `.luau` and `.asi`, a preview `.wav`) are
  not read.
- **`rpm.txt`**, beside the loops: five increasing RPM values of three to five digits up to 25000,
  `810,2250,4100,6100,6900`: the RPM each loop was recorded at, then the reference RPM. None:
  `850,2100,3500,5300,5550`.
- **`sound.json`**, beside the loops or at the top of `SOUND/` (one of them, at most 8 KiB):
  `schema` (1), `rpm` (the same five values, over `rpm.txt`), `volume` (over 0, at most 1; none:
  0.70), `model` (16 hex digits, the replaced car's model: it must be the `car.dat`'s car, and names
  it when the `car.dat` names none); other keys are left alone.
- **Model**: an s21 car's `model` in `s21car.json` (hazey's cars), else its name's key; a
  replacement's replaced car's key (`name_hash` of its spawn name, as 2.0's table of its nine cars).
- **WAV**: made mono, 48 kHz, 16-bit PCM (`crate::wav`, after 2.0's `ToWave`): PCM of 8 to 32 bits or
  32-bit float, 1 to 8 channels, 8 to 192 kHz; a loop past 20 seconds is left out, an effect past
  four seconds is cut with a 10 ms fade. MP3 and OGG are not taken.
- **Scripts in it**: the pack's own Luau (the S65's `SOUND/scripts/S65W222_V12.luau`) is data to 2.0,
  which never runs it; Autoport does not run it from the package either (as it does other packs'
  [flat scripts](#loose-add-on-sets-streamaddon-_vehicleinfostrzmt)), so the sound plays once.

2.0 copies the files into VISE's shared `scripts/hazey_audio/<model>/` and writes
`scripts/HazeyAudio.luau`, which registers each model with VISE's audio library
(`Audio.register_model_engine`, `near` 2 m, `far` 55 m) and plays the effects with
`vise.audio.play` (its `effects.luau`); its own `HazeyGear.asi` reads the player's gear in the
game's memory and plays the shifts. Autoport writes the same as the VISE package
(`write/engine_sound.rs`): the files in `assets/engine/<model>/`, and the module
`scripts/lib/autoport_engine.luau`, which the entry requires, with the same calls by `@/assets/...`
paths. It needs VISE's `vise.audio.engine_bind` and no hook. Each model's first car
in load order plays; its files and the packs' own scripts with theirs stay within 24 MiB (VISE skips
a package whose files outside its asset folders pass 32 MiB); a car past that is left out, logged. Left out, logged: the gear shift
sounds, as VISE gives a script no vehicle's gear (a `vise.vehicle` gear read, or a gear change
event, would let the module play them). The game's own sound of the car stays as it was (an
add-on's donor's, [above](#engine-sound-of-new-cars)): under the recorded engine on the player's
vehicle, as VISE's `mute_stock_engine` is not in a release yet
([PLAN](PLAN.md#pending-on-dependency-updates), VISE [#793](https://github.com/letilav0/VISE/issues/793)),
and alone where VISE's audio does not play: other vehicles of the model than the player's, or a VISE
without its Luau plugin.

### Own sound in the game's audio (hazey's `.hzsound`)

Hazey Car Loader 2.1 (`code/app/native.ps1`, `22f4aac`) and the builder its cars bundle
(`source/builder/src/snd.rs`, and `add_sound` in `main.rs`, of the
[BMW M2 G87 Vorsteiner 0.2](https://github.com/RandomNoob402/cars), the first car with one) put a
standalone car's own recorded sound in the game's own audio, with no VISE. In `s21car.json`:

```json
"native_sound": { "path": "g87v.hzsound", "archive": "c77eec9f45a6040c",
                  "bank": "ab078a58ffb04356", "name": "g87v" }
```

- `archive`, `bank`: the sound bank (`.awc`) the car's recordings go in, the entry `bank` of the
  archive `archive` nested in `audio.rpf`; `name`: the sound `hazeyloader.dll` gives the car (its
  `joaat`). No `path`: no own sound.
- The player's choices, files in the car's folder: `native-sound-off` (the donor's sound, `"sound"`,
  plays) and `native-sound-volume.txt` (a number of decibels, -20 to +10, added to each volume).
- The file (`read/formats/hzsound.rs`, into `ir/hzsound.rs`), little-endian: `HZSOUND1`, then four
  parts, each with its size (`u32`) before it:
  - objects, added to `game_common.dat581.rel` ([Sound banks](#sound-banks-audiorpf)): the game
    file's length (`u32`) and FNV-1a (`u64`), its count of names, the new objects (size, bytes,
    appended to the game's data), then, each with its count: index records by 32-bit name
    (`{u32 key, u32 offset}`, offsets in the new data) and by 64-bit name (`{u64 key, u32
    offset}`), the three place lists (offsets in the new data), names (`{u32 name, u32 flags}`,
    appended to the name table) and the places holding a name's index (one past the game's count
    names one of the car's);
  - records, the same over the game's sound list `config/sounds_common.dat166.rel` (`audio.rpf`
    key `eea904bacae41bbe`, beside `game_common`; of type 166, it has no index by 64-bit name);
  - bank: the game bank's length and FNV-1a, the new bank's size (at most 1,064,960 bytes, or the
    game's if larger: "one of 1.28 MB gave a silent engine"), a count of pieces, each a kind and a
    length (`u32`) then the new bytes (kind 0) or a start in the game's bank (kind 1);
  - volumes: a count of offsets in the records' new data, each after `06 03 00 04`: an `i16`, in
    hundredths of a decibel.
- The M2 G87 0.2's (495,883 bytes, checked): 7 objects (its engine, type 9, keyed by its model's
  name `g87v` both ways) and 14 names; 301 records and 337 names; a bank of 522,240 bytes made
  1,046,528 (646 pieces); 5 volumes. Made over 1.0.2.1's `game_common.dat581.rel` (19,947,076
  bytes, FNV-1a `98330fd79aa9624a`) and `sounds_common.dat166.rel` (15,574,463 bytes,
  `93be9eea65e772e3`). It adds to no key list (type 255).

What Autoport does (`load/native_sound.rs`, as the shared tables are made): reads the file and
checks the three game entries by length and FNV-1a (`read/native_sound.rs`), as the builder does; one that differs is
refused with a line naming it (`made for another game version: the game's audio.rpf/<entry> is ...`).
Then the sound is left out, with a line: the objects and the records could be served (the whole
files by the paths the game opens them by, as the merged `game_common.dat581.rel` is), but the
bank cannot: it grows, so byte ranges cannot hold it, and `audio.rpf`'s entries have no type for a
loose file to replace them by. Its objects (the engine object keyed by the car's model) and
records without it would play recordings the game does not have, so the car keeps its donor's
engine sound (`"sound"`, [Engine sound](#engine-sound-of-new-cars)), as the builder leaves a sound
out that does not fit. `native-sound-off` is logged as switched off.

### V car mods' metadata (`autoport convert`)

`handling.meta`, `vehicles.meta`, `carvariations.meta` and `carcols.meta` next to the model or in its
`dlc.rpf` (`read/v_meta.rs`). Taken where the game has a field known to be the same:

- `handling.meta`: the car's record (`vehicles.meta` `handlingId`, else the one record), the 13
  values with a named field in the game and a known unit (`crate::ir` `FIELDS`); an add-on gets them
  in a handling row of its own; a replacement keeps the stock car's row and logs them.
- `vehicles.meta`: `type` tells a bike from a car; `audioNameHash` is the engine sound
  ([above](#engine-sound-of-new-cars)); `vehicleClass` is the catalogue model field `vehicleClass`,
  an enum whose entries have V's class names: 22 of V's 23 are in 1.0.2.1's catalogue by their name
  hash (`VC_OPEN_WHEEL` is not, and is left out). An add-on gets it in the model record of its own
  `vehicleinfo` and register piece, by the field's and entry's names in the game's catalogue
  (`write/catalogue.rs` `set_model`); a replacement keeps the stock car's rows and logs it.
- Every other field of the car's `vehicles.meta` item (`gameName`, `vehicleMakeName`, `flags`,
  `wheelType`, ...) is left out and logged by name: no field of the game is known to be it.
- `carvariations.meta` (colours as V palette indices, kits, lights and sirens by id) and the
  `carcols.meta` kits and lights they name: the game's paint is a colour on each appearance, and no
  table of V's palette, kits or siren sets is known in it; left out and logged.

### The VISE packages Autoport writes

One package per car pack, `packages/autoport-<pack>/`, and one shared package, `packages/autoport/`:

```
<data>/vise/packages/autoport-<pack>/vise.mod.json     {"schema":"vise.mod.v1","id":"autoport-<pack>","load_order":<n>,...}
<data>/vise/packages/autoport-<pack>/stream/<folder>/...    the pack's files of ready stream, carloader and loose-model packs
<data>/vise/packages/autoport-<pack>/textures/<folder>/...  their .dgtex files
<data>/vise/packages/autoport-<pack>/stream/<folder>/<model>.needs   stock textures a model needs
<data>/vise/packages/autoport-<pack>/overrides/common/sdk_addons/<file>   its add-on sets, second link (below)
<data>/vise/packages/autoport-<pack>/overrides/<mount>/<path>    its whole game files ([ViceHook](#vicehook-package-vicemodjson), [VISE packages](#vise-packages-in-a-pack-packagesid))
<data>/vise/packages/autoport-<pack>/patches/vehicles.vpatch.json   its add-ons' changeset declarations
<data>/vise/packages/autoport-<pack>/patches/<folder>/...   the patches of the pack's VISE package (above)
<data>/vise/packages/autoport-<pack>/tables/tables.json    its add-ons' catalogue rows: register fragment and clone rows (below)
<data>/vise/packages/autoport-<pack>/ranges/ranges.json    its byte ranges (below)
<data>/vise/packages/autoport-<pack>/modshop/<car>.modshop.json   its cars' mod shop items ([Valet](#valet-valetini))
<data>/vise/packages/autoport-<pack>/scripts/main.luau      its entry, when it has one of the modules below
<data>/vise/packages/autoport-<pack>/scripts/lib/autoport_runtime.luau   its cars' dents and kept parts ([Valet](#dents-and-kept-parts))
<data>/vise/packages/autoport-<pack>/scripts/lib/autoport_engine.luau    its cars' own engine sound ([hazey's `SOUND/`](#own-engine-sound-hazeys-sound))
<data>/vise/packages/autoport-<pack>/assets/engine/<model>/<clip>.wav   its WAVs
<data>/vise/packages/autoport-<pack>/scripts/lib/autoport_packs.luau     the pack's own scripts' view of VISE ([loose sets](#loose-add-on-sets-streamaddon-_vehicleinfostrzmt))
<data>/vise/packages/autoport-<pack>/scripts/lib/autoport_pack_<folder>_<n>.luau   a pack's own script
<data>/vise/packages/autoport-<pack>/assets/<folder>/...   the files it loads (sounds)

<data>/vise/packages/autoport/vise.mod.json              {"schema":"vise.mod.v1","id":"autoport","load_order":0,...}
<data>/vise/packages/autoport/scripts/main.luau          the VISE Menu page (entry)
<data>/vise/packages/autoport/overrides/audio/config/game_common.dat581.rel   audio metadata, merged (above)
<data>/vise/packages/autoport/overrides/<mount>/<path>   a game file several packs change by ranges, merged (the first pack's package keeps its own)
<data>/vise/packages/autoport/stream/_shared/<table>     whole tables new cars share, and the raised vehicle model pool (below)
<data>/vise/packages/autoport/tables/tables.json         rows of the tables new cars share (below)
<data>/vise/packages/autoport/entries/entries.json       stock entries of the VISE packages in the packs
<data>/vise/packages/autoport/stream/_tables/<table>     tables two cars change, merged (below)
<data>/vise/packages/autoport/overrides/platform/data/<table>   the same, for data.rpf tables opened by path that vise-vfs does not merge
<data>/vise/packages/autoport/ranges/ranges.json         the shared tables' byte ranges (below)
```

`<pack>`: the pack's name without its archive extension (`.zip`, `.7z`, `.rar`), lowercase, each
run of characters other than `a`-`z` and `0`-`9` one `-` (a subset of what VISE takes in a package
id), without a `-` at either end or a leading `autoport-`; `pack` when nothing is left; cut so the
id stays within VISE's 64 bytes. Two packs whose names come out alike (`golf.zip` and a `golf`
folder) each get `-` and 8 hex digits of the hash of their name. `load_order` is the pack's place in
Autoport's load order from 1 (the first pack wins a clash, as the earlier package wins a whole file
in VISE, `(load_order, id)`), the shared package's 0, so its merged files win over the packs' own.
`<folder>`: up to 16 letters of the pack's name, `_`, 8 hex of its hash (VISE skips paths over 250
bytes). `crates/autoport-write/src/write/package.rs`.

At every start Autoport removes every folder of `packages/` named `autoport` or starting with
`autoport-` (a link by such a name is removed as a link; what it leads to stays) and writes the
packages anew; each removed folder is logged. A package VISE Manager turned off
(`packages/.disabled/<id>/`) is not written, and its pack's cars do not load.

Each pack's package is a VISE package of its own: copied alone into another VISE's `packages/`, it
loads the pack's cars without Autoport, but for what only the shared package holds, which VISE
cannot yet take from several packages:
- `game_common.dat581.rel`: the game's sound objects with every pack's and each add-on's engine
  sound, one whole file ([Engine sound of new cars](#engine-sound-of-new-cars)). Per package once
  VISE merges sound objects, or takes engine sound aliases per package (VISE #774,
  `audio/engine_aliases.json`, on main, not released).
- Each language's text table (`<language>_final.rpf/global`), whole: VISE merges no text labels
  (VISE #780, on main, not released).
- The vehicle model pool raised in `data/gameconfig` for every pack's new models together
  ([New cars](#new-cars-vicerpfs-car-copy)): no VISE feature adds to a pool from several packages.
- The shared tables Autoport merges for new cars ([New cars](#new-cars-vicerpfs-car-copy), and the
  rows and stock entries of the VISE packages in the packs): vicerpf patches, labels and entries
  replaced whole, and the tables two cars change ([Tables two cars change](#tables-two-cars-change)),
  merged with the game's by Autoport, with their byte ranges.
- A game file several packs change by ranges, merged: of the packs' own whole files, one at a
  place, the first pack's package keeps its own, which loads without the shared package.
- The VISE Menu page spawning the cars: optional.

A package past VISE's caps (4096 files, 2 GiB or 16384 entries in its asset folders) is skipped
whole, so what would pass them in a pack's package is left out of it, car by car, model by model or
folder by folder, and logged.

Autoport needs VISE 1.3.0 or later (its `vise-bundle.json` version; on Linux PengVIn's port of it,
the `version` of its `mod.toml`), the first whose vise-vfs serves `tints` parts of `tables.json`
(VISE #675, with `allow_unsigned_archives = 1`), the merged models list and register by their name
(VISE #785, #686) and `clone` rows built from the stock register (VISE #673), with `vise_table_merge.dll` beside
`vise-vfs.asi` in VISE's plugins folder (`plugins_dir` of `vise.ini`, default `plugins`, where the
Runner Bundle ships it): without that helper vise-vfs skips the table merge (`plugin_entry.cpp`,
`resolve_table_merge_helper`), so Autoport then writes nothing. It also writes:
- `ranges/ranges.json` (`vise.byte_ranges.v1`; `crates/autoport-write/src/write/ranges.rs`): the raw
  ranges of each range pack that checks out against the game, each with `expect_sha256`, the SHA-256
  of the game's bytes it replaces, so vise-vfs skips it after a game update; and the shared tables'
  ranges (no game file is staged whole with them). Data files are cut at 64 MiB and named by their
  SHA-256; at most 512 MiB in all. With them, the redirected tables of
  [OpenSix Lite](#opensix-lite-opensix-litetxt) packs named by key only. Texture pools (`.ttpf`, vise-textures' reads), decoded ranges and
  packs past the budget are rebuilt as files.
- `<model>.needs` beside each `.zft`, `.zdr` and `.zdd` of a pack: the stock texture keys its kept
  components need held (Czft's name-only textures, s21 add-ons' `needs`), one per line.
- `<model>.like` beside each new model (`.zft`, `.zdr`, `.zdd` under `addon/`) whose donor is known
  (VISE #690): one line, the stock donor's name, whose texture list vise-vfs gives the model.
  A car copy's `<car>[_mid|_hi].zft` names `<donor>[_mid|_hi]`; an s21 graft's names its `like`
  entry by the stock model name that hashes to it, else, for a `.zft` or `.zdr`, by `0x` and its 16
  hex digit key (vise-vfs finds a donor by key only in a type the game looks up by 64-bit key, as it
  registers `addon/0x<key>` files). A donor named by name carries its list, so the s21 graft's
  `.needs` then holds only its own `needs`; one named by key keeps the donor's list in `.needs` too.

No `entries/entries.json` (`vise.stock_entries.v1`): a car copy's models are its donor's
bytes when the pack has none of its own, but vise-vfs serves an entry of that list as a new asset
from `mods/.vise_cache/entries/addon/`, where no `.like` names its donor, so the model would load
without the donor's texture list; and the copy's sheets (`vehicleinfostr`, `hullinfo`,
`handlinginfo`, `lights`) carry the car's own name, so they are not the stock entries' bytes.

A pack's own `.ztyp`/`.zcd` (VIda-R34's, the R8's) are registered only by a VISE whose vise-vfs has
`e8d2627b` (a MapTypesStore request for add-on `.ztyp`/`.zcd`).

### Vehicle Forge (`rvr-package.ini`, `package.json`)

Add-on declarations, in Vehicle Forge's layout. Vehicle Forge `b1e9ac9` (its latest, 2026-12-27) installs
them with Studio's "Compile & Install": it writes the models, a whole `vehiclehandling` under `sdk_addons/`
(the changeset's `HANDLING_FILE` pointed at it, `vehicle_runtime/layered_startup.py`) and the vehicle
catalogue, for its own packages only, and plays on its VISE fork, Vise Forge 0.9.10-forge.1 (official
VISE 0.9.7 needs the user's own export of the changeset).

An add-on vehicle `<stem>` (`[a-z][a-z0-9_]{1,47}`) is a closed set of loose resources: `<stem>.zft`,
`<stem>_hi.zft`, `<stem>_mid.zft` (type 3, `RSC8` version `0x62`, key: low 64 bits of MurmurHash3
x64_128 of the stem), `<stem>_vehicleinfostr.zmt` and, optionally, `<stem>_handlinginfo.zmt` (type 11,
`RSC8` version `0x03`, key: Jenkins one-at-a-time of the name without `.zmt`). Sources: VISE
`plugins/vise-vfs/src/stream_hook.hpp` (`parse_startup_resource_manifest`), Vehicle Forge
`vehicle_runtime/stock_vfs.py` (`stream_keys`), `research/metadata_control.py` (`hash32`),
`vehicle_runtime/startup.py` (header check).

The stock vehicle changeset `common:/changesets/ccs_core_vehicle_nonrpf.meta` (`common.rpf` entry 173,
1,590 bytes, plain XML, SHA-256 `419b78c9...738a3`) is `CDataFileMgr__ContentChangeSetDef` with a
`fileList` of 7 `Item`s (`filename`, `fileType`), none `STREAMING_FILE`; `HANDLING_FILE` is
`$(target)/data/vehiclehandling`. Vehicle Forge adds, per add-on, one item per model:

```xml
<Item><filename>common:/sdk_addons/<stem>.zft</filename><fileType>STREAMING_FILE</fileType></Item>
```

(`_hi`, `_mid` alike; tables are not declared), and serves `common:/sdk_addons/` from its own files.
Two transports in Vehicle Forge `b1e9ac9`:
- private (`startup.py`, `reference_host.py`): the edited changeset as a whole file, the files in
  `<runner data>/data/7952987A/storage/settings/vise_addons/sdk_addons/`, which vise-vfs mounts as an
  extra `common:/` device (`native_probe_1021.cpp`, `publish_control`: root `Z:/settings/vise_addons`),
  and a startup list `resources.tsv` (`<file>\t<hex key>\n`) for VISE's early registration. That
  path runs only when the launcher sets `VISE_PRIVATE_STARTUP_ADDONS=1` (core, `core_dll.cpp:7889`),
  `VISE_PRIVATE_EARLY_FRAGMENTS=1` (vise-vfs, `plugin_entry.cpp:1818`) and `VISE_STARTUP_RESOURCES`
  = the list's path (`stream_hook.cpp:1050`); VISE's code calls it a private development entry.
- layered (`layered_startup.py`, `stock_vfs.py` `_mounts`): the set in `mods/stream/addon/` and again
  in `mods/common/sdk_addons/`, and the items added by a `vise.xml_patch.v1` patch. This is what
  Autoport writes (`crates/autoport-ir/src/vise/changeset.rs`). The patch engine parses `mod` and an
  op's `path` (`xml_patch_engine.hpp`, `parse_patch_document`, `fill_op`); VISE's guide says `id` and
  `xpath`, which the code does not read.

Both transports also rewrite the vehicle catalogue (next section); declarations alone add no car.

An add-on as Studio installs it, `<library>/<stem>/` (`research/startup_package.py` `build`), is the set
above plus `package.json`: `version` 1, `build`, `modelId` (the stem), `modelHash`, `donor`,
`infoKey`, `files` (SHA-256 of each file of the set), `startupBody` (SHA-256 of its catalogue), and
Vehicle Forge's own catalogue and handling edits when made (`vehicleClass`, `modelYear`,
`occupantLayout`, `omitVisuals`, `paintRGB`, `materials`, `handlingOverrides`, ...; with
`privateHandlingInfo` the set has its own `_handlinginfo.zmt`). Autoport checks every file against
`files` and builds the set as a car copy of `donor`, as for `rvr-package.ini` ([below](#new-cars-vicerpfs-car-copy)).
`handlingOverrides` are set in the copied handling record: Vehicle Forge writes each at a pool and offset
(`compiler/handling_catalog.py` `FIELDS`), which on 1.0.2.1's `vehiclehandling` are named schema fields
(`read/forge.rs`, `write/forge.rs`). `vehicleClass` (a symbol such as `SPORT`) is the model field named
`vehicleClass` (Vehicle Forge's `hash32`, Jenkins one-at-a-time with the case kept), an enum whose
entry `VC_<symbol>` gives the value (`startup_family.py` `apply_class`); Autoport sets it in the
copied model row by those names (`write/catalogue.rs` `Set`). `modelYear` (-1 or four digits) is the
model field `year` (a signed 32-bit number): the field at the place Vehicle Forge writes it, whose
stock values are the years Vehicle Forge checks per donor (phoenix 1977, deviant 1972, schafter3
2008, italirsx 2020; checked on 1.0.2.1's table). `occupantLayout` (`super_low`, `schafter3`) is the
model field `layout` (a 32-bit key) copied from the stock model the layout comes from (tempesta,
schafter3; `compiler/donor_profiles.py` `LAYOUTS`, whose pinned values are those models' `layout` on
1.0.2.1).
Vehicle Forge's own package checks are repeated, and a package failing one is refused
(`read/forge/checks.rs`): its four donors (phoenix, deviant, schafter3, italirsx), `build` 1.0.2.1,
`componentCatalog` naming the donor, `modelHash` and `infoKey` of the model id, the exact set of
files, the layouts each donor takes, its nine classes, the attachments `omitVisuals` may name, the
handling overrides' limits and those each fixed profile takes, overrides and `handlingRevision`
only with a private handling clone, no visual, wheel or paint edit on schafter3 and italirsx, and
retained windows with all panels on the deviant. Not repeated: its pins of the game (the donors'
stock year and make, the layout models' class and layout, the donor files' SHA-256); Autoport reads
those values from the game.
`paintRGB` (sRGB bytes; without it, the linear colour of the first `materials` row whose
`nativePart` is 36, Vehicle Forge's paint part, made sRGB as `compiler/native_materials.py` `srgb`
does, `vehicle_runtime/startup.py`) is the appearance field `colour` (red, green, blue, alpha bytes;
alpha 255 in all 3,879 stock appearances, kept): Vehicle Forge's own note names the field's hash, and
`joaat("colour")` is it. Vehicle Forge keeps one appearance of the donor and paints it, as Autoport
does on the own body below. `materials` is otherwise the model's own, compiled into its `.zft`.
`labelVersion` 1: the package's own names. Vehicle Forge renders them from `identity` (`name`
without a leading `manufacturer`, then ` (<modelYear>)`; `compiler/identity_text.py` `labels`) and
stores them in `localization` by key (`%08x` of `hash32("vsdk_name_<model>")`,
`"vsdk_make_<model>"`). Autoport renders them the same way and refuses a package whose
`localization` is neither rendering (`vehicle_runtime/library.py` `verified_labels`). The keys go in
the copied model row's fields `gameName` and `vehicleMakeName` (named by `joaat` of the names; 0
without a make, as `startup_family.py` `extend` does), and the texts in every language's text table
as the car's American English labels (`read/forge/labels.rs`). The name is also the copy's shown
name. Vehicle Forge serves its texts from its own `vehicles.lang`.

The [Lamborghini Revuelto](https://gta6-mods.fr/en/lamborghini-revuelto-add-on/) add-on (C41,
Kagasaki's own installer, `installer.py`) ships an `rvr-package.ini` (`name`, `template` vitello,
`[files]` SHA-256s) with its set in `addon/`, in a `package/` folder outside any `stream` folder:
read as a `stream` folder of its own. Beside it, `registry/<variant>/mods/` (`revuelto-only`,
`with-g9`: with or without the author's other car) is what the installer copies into the game's
`mods/`: the vehicle catalogue and the handling table with the car's rows, which the car copy
builds instead, and the audio metadata `audio/config/game_common.dat581.rel`, which gives the car
its own engine sound object ([Sound banks](#sound-banks-audiorpf)). Of the first variant by name,
the audio metadata is staged whole in `overrides/` (`read/scan/registry.rs`); the rest of the
registry is set aside (the report counts it). The package's other files (`rvr-materials.json`,
`rvr-collision.json`, the VISE bundle it ships) are not read.

Its update C69 (v1.1, Kagasaki's `installer.py`) is no package of its own: `payload/` holds the
package's changed files (`rvr-package.ini`, `rvr-materials.json`, the three models in `addon/`),
`patch/` zlib XOR patches of the prepared install's catalogue and handling per variant, and
`manifest.json` what it updates. That names the package only by the car's model name (`model`) and
SHA-256s: of its files (`assets`, each by its path below `package_prefix`: `old`, `new` and the
`payload` replacing it), of the audio metadata (`audio`, kept) and, per variant (`variants`), of the
prepared install's files with their patch (`files`: `old`, `new`, `delta`, `delta_sha`, `length`
once inflated, `new_length`; `installer.py` `patch`: the inflated patch XOR the file, the shorter as
zeros past its end, cut to `new_length`), with the car's catalogue record before and after
(`old_report`, `new_report`). No id or version of the package. `payload/` is read as a package (a
car copy) marked as an update (`read/scan/update.rs`, `read/forge/update.rs`). Once the packs are
read, each update is paired with the package whose car has its model name and whose files are the
`old` ones (`load/forge_update.rs`): a model of `addon/` the update replaces is matched by the
SHA-256 the package's own `rvr-package.ini` lists for it (that file matched first), so its 175 MiB
are not read at each start; the audio metadata of the variant read is checked, and that variant's
patches applied and their results checked against `new`. The update's car is set aside and its
models are read over the package's car (`load/copies/sources.rs`); the package's audio metadata
stays. An update with no such package in cars/ is refused: it needs C41 in cars/. The patched
catalogue and handling are left out with the rest of the prepared install, as the car copy builds
the car's rows: C69's lamp edits there (it adds `brakelight_l`, `brakelight_r`, `drlight_lf` and
`drlight_rf` to the car's record) reach the game only through its models, and the log says so.
Carrying them would take the patched tables' rows of the car, read as row changes against C41's
and set in the copy's rows.

Every installed package is built on its own body, as Vehicle Forge's `vehicle_runtime/startup.py`
builds it (`own_body=True`; `research/startup_family.py` `extend`), in the copy's catalogue rows
(`write/catalogue/body.rs`):
- the donor's body visual (`77f2b89e`, the one whose `+0x20` model is the donor's) and body part
  (`0caef606`, the one whose `elements` hold that visual) cloned with new keys: the visual draws the
  car's own model, the part holds it in place of the donor's and loses the attachments
  `omitVisuals` takes off (the visuals of `<donor>_<name>`, each there once), and the group's parts
  name the new part;
- one appearance: of those whose parts hold the body part once (the deviant's: and its flag at
  `+0x83`), the one whose other parts have the fewest visuals, first of equals. Its parts lose the
  roof and damage options (parts of one visual, `<donor>_roof` or `<donor>_dmg_mod_<part>_<001..003>`),
  the plates (the choices of slot `a239ac32`; the model's `plateType` is set to `VPT_NONE`), with
  `omitVisuals` naming `induction_hrmu_base_a` the Phoenix's blowers (slot `da2aa669`), and with
  `importedWheelAssembly` the donor's parts of those wheel families (`rims`, `tyres`,
  `brakediscs`, `calipers`: their slots' choices and Vehicle Forge's stock names). `paintRGB` paints
  that one;
- the presets that choose the body part (the Phoenix: one per parent; one nothing else names
  otherwise goes), the new part in its place, and their choices (`3aace08d`, weighted parts
  `6442e507`) of a roof, of a damage option or blower beside a choice of nothing, of the plate, of
  the deviant's bumper and grille, and of the car's own wheel families set to the stock choice of
  nothing (`null` at 100).
New rows go where pools can grow, which now starts at the first of the pools that lead up to the
root vector's with no room between them: on 1.0.2.1 the second part pool (119), where Vehicle
Forge's own body starts too. Each step refuses what Vehicle Forge refuses (a donor with no single
body visual or part, an attachment not there once, plate choices shared with another slot, wheel
parts in another slot, no donor rims and tyres to replace). A
prototype of the same steps on 1.0.2.1's table finds each of the four donors' body visual and part
(the Phoenix: 16 appearances, 12 presets, 5 of them choosing the body).

`componentCatalog` (`startup`, the donor, one variant) binds the donor's component catalogue under
the car's name, which Vehicle Forge links into the table from its own copy of the donor's
(`research/component_catalog.py`). The car copy's class file is that catalogue (its `35113883`
body and `06b510a2` wheel header under the car's name), so no pool is added. Vehicle Forge binds
the wheel header only with `donorWheelCatalog` 1 (`research/startup_component.py` `prepare`):
without it the class file loses it (`write/forge.rs`). A `donorWheelCatalog` other than 1, or
beside both rims and tyres of the car's own, is refused, as Vehicle Forge does. The copy's own
`vehicleinfo` (vicerpf's car copy: its own body element and chassis part, the donor's first
layout) stays as it is; Vehicle Forge writes none. `retainDonorWindows` and `panelSections` edit no
catalogue row (a check that the `vehicleinfostr` is the donor's clone; a record of the compiled
panels).

### The vehicle catalogue: `lights_and_vehicleinfo` (`packs.rpf`)

Nested archive `323df7ea46ec4c21` of `packs.rpf`, entry 662, key `6c515f365f7bdf08` = name hash of
`lights_and_vehicleinfo`, type 11, one zlib chunk at 0xA934010 (177,422,352), 9,105,758 bytes stored,
26,083,328 decoded. The decoded bytes of 1.0.2.1 hash to SHA-256 `717a52e0...a556d83b` (checked on
`game/packs.rpf`). Two tools edit this one table:
- Vehicle Forge: its "startup body" (`research/metadata_control.py` `ENTRY`, `STORED`;
  `metadata_append.py` `BASE_SHA` is that hash), rebuilt with its add-ons (`research/startup_family.py`
  `extend`) and written back into a private copy of `packs.rpf` in place: zopfli-compressed, padded to
  the stored size with empty deflate blocks (`pad_deflate`).
- Trailblazer: `Catalogo.pmdelta`, an XOR over the same raw bytes (XOR range delta, above).

The decoded resource (1.0.2.1 values checked on `game/packs.rpf`; what the writer relies on it
checks at run time, `crates/autoport-write/src/write/catalogue.rs`):

```
+0x10 "0DRP"   +32 u32 root reference   +40 u64 schema   +48 u64 enums   +56 u64 directory
+72 u16 schema rows (115)   +74 u16 enum rows (37)   +76 u16 pools (131)
pointer    0x5 in bits 28-31, the byte offset below
reference  offset << 20 | pool (1-based; bits 12-19 zero)
directory  per pool { tag: u32, size: u32, pointer: u64 }; tag = a schema type hash, or a type
           code for plain pools: 7 references, 0x10 NUL-ended strings, 0x4a 32-bit keys
schema     32-byte rows { type: u32, ..., +16 fields pointer, +24 size: u32, +30 fields: u16 };
           fields 16 bytes { name hash, offset, type, extra }; type 0x5c is an array whose element
           is the field numbered by bits 16-31; an array is { cap: u32, count: u32, reference: u64 }
root       pool 68 (d25ffb01), +40 an array of references: count = cap = 85,894, all of pool 6;
           a row is known when its reference is there
```

| Rows | Tag | Size | Pools | Fields the writer touches |
|---|---|---|---|---|---|
| group | `78814510` | 208 | 75 (367) | +8 family key, +24 model (name hash) |
| appearance | `51019114` | 144 | 41 (3,879) | +8 key, +16 family, +20 handling id |
| preset | `fc1c7000` | 240 | 56, 57 (4,772) | +8 key, +12 family, +16 handling id, +24 model, +124 parent preset |
| model | `e59aa857` | 1152 | 121 (327) | +8 name (string), dependency arrays at +64, +80, +96, +128, +144, +172 handling id |

A model's dependency arrays are one run of keys in a `0x4a` pool, and in all 327 the first is
`joaat("<model>/vehicleinfostr")`; in the six looked at (akane, deviant, italirsx, phoenix,
sanchez, schafter3) the next are `/hullinfo` and `/handlinginfo`, and the handling id is
`joaat("<model>")`. 37 models have more than one group and cannot be donors here.

Room: the pools from pool 6 (the root's vector) to the directory follow each other with fewer than
16 zero bytes between them and end at it; past the last structure there are 10,848 zero bytes to
the end. New rows go at the end of the pool of their type in that area, which is packed again, and
pools from its end move to those zero bytes when it is full; the size stays 26,083,328 (so the
entry's `RSC8` size words stay). One pool holds at most 1 MiB. Measured: phoenix (16 appearances,
12 presets), akane and italirsx fit; sanchez (58 appearances; 12,992 bytes of rows) does not.
That room binds only a whole catalogue copy: when vise-vfs takes the register (below), the same rows
go in an `S21REG01` fragment instead (`catalogue::fragment`), one block per pool with new rows, the
new models as records, and a fixup for each reference to a new row. vise-vfs appends the blocks
after the register's and relocates the fixups, so the limit is 1 MiB per block and per record list.

Clones (VISE #673): when vise-vfs takes the register, an add-on whose rows VISE's own clone
gives as the fragment has them is written as a `clone` row of `tables/tables.json` instead
(`catalogue/clones.rs`): `{"table": "register", "from": "<donor>", "as": "<car>", "set": {...},
"sheets": ["vehicleinfostr"]}`, with `"handlinginfo"` too for a car with a handling row of its own,
and its values in `set` by field name (an enum entry's name, a whole number, `[red, green, blue]`,
a key as `0x` and 8 hex digits). A field set only in the model or only in the appearances, where the
other rows have a field of that name too, is named with its row (`model/<field>`,
`appearance/<field>`, VISE 1.3.0). A value Vehicle Forge takes from another stock model's row (its
seat layout, `SameAs`) is read from that row of the table Autoport builds over and written as it is:
a key or an enum entry as `0x` and 8 hex digits (an entry by its name's hash), a whole number as
one. vise-vfs builds the rows from the player's own register (with the
packages' diffs) at each scan, after the package's own `register` fragment, so the package ships no
rows made from the game. VISE's clone is a port of the same cloning (same rows, same new keys
`joaat("<car>_<donor key>")`, same sheet and handling links); Autoport still builds the fragment
first, to check that the add-on clones (and log why not), then leaves the cloned ones out of it.
Kept in the fragment, with a log line each (`<car>: catalogue rows in the register fragment; not a
vise-vfs clone: ...`):
- a Vehicle Forge car with its own body (`own_body`): a clone copies the donor's body rows as they are
- a value taken from a model the table does not have once, or from a field of another type than a
  key, a whole number or an enum
- a field its rows do not have once, or one the clone writes itself
- a car or donor name of more than 15 characters, or other than lowercase letters, digits and `_`;
  more than 64 values; past 256 clones
- every add-on when the register is built whole over a catalogue a pack ships that changes the
  game's records (below), or staged whole (`stream/_shared/`): vise-vfs's merged register would
  replace that copy

### Czft (`.zft`, `.ctex`)

Seen in the Charger and the Bugatti's `.ctex`. `mods/carloader/<model>[_hi|_mid].zft`, `<model>.ctex`.
M7MDAPP (a copy of an older Czft) writes `mods/carloader/` models only.
Its own bookkeeping (`with.txt`, `with-<table>.zmt`, `tables.txt`: tables merged with another
mod's, made on the player's machine) is not read: Autoport builds its own shared tables from the game.
The models are loose `RSC8` files by name, as vise-vfs takes them.
Czft's loader serves every file of its folder (but `new/`, up to four folders deep) whose extension
is one of the game's resource kinds (`loader/src/lib.rs`, `EXTENSIONS`: `.zft`, `.zdr`, `.ztd`,
`.zmt`, ...) in place of the game's entry of that name and kind, not only models. The [Impala
1967](https://gta6-mods.fr/en/1967-chevrolet-impala-sport-sedan-396-turbo-jet/) V2.0 ships its class
sheet `vehicles_cars_muscle.zmt` (582,424 bytes; its README calls it the shared lighting catalogue)
beside its tulip models. Autoport hands each such file to vise-vfs whole in the pack's `stream/`
folder, as Czft serves it (a loose `.rpf` and the bookkeeping above are left out). As for any whole
table, another pack's copy of the same entry, or the one Autoport merges, loads in its place (logged).

#### `.ctex` (Czft `loader/src/tex.rs`, `app/Tex.cs`)

```
"CZTX"  version: u32 (1)  count: u32
count x {
  name: u64          the stock texture's key
  pieces: u32  bytes: u32
  pieces x { offset: u64, compressed: u32, size: u32, place: u32, 0: u32 }
  data[bytes]        the texture as the game keeps it (decoded, tiled); piece i is data[place .. place + size]
}
```

A texture with pieces takes the place of a stock texture: Czft picks one of 24 "carrier" livery
textures (2048 x 2048, four chunks each) of `data/ttdb/vehicles/ttdb_vehicles_loose_0_1.ttpf`
and `..._loose_1_1.ttpf`, and a piece's `offset` is where that chunk's stored bytes start in the pool.
Czft's loader turns the game's read of such a chunk into a copy of `data`. A texture with no pieces
only names a stock texture Czft's loader asks the game's streamer to load (the Charger's
`buffalo6_livery.ctex`: 364 names).

Autoport converts each texture with pieces into a vise-textures `.dgtex` (DGTX v2, action 1
replace) at start, from the game's own pools: the pool whose `ETPF` key list holds the name gives
the path and the 16-byte record (address bits cleared, as vise's `stream_texture.py` writes it), and
the pieces must be that pool's chunks one after the other from the record's address, with the same
decoded sizes (else: another game version, the component is refused). Alignment: 64 KiB when the
record's mode bits 1-4 are 0, else 4 KiB. Checked on 1.0.2.1: the Bugatti's `vitello.ctex` and the
Charger's `buffalo6.ctex` match their pools' chunks exactly. Name-only textures go into the
model's `.needs` sidecar, so vise-vfs holds them.

A `carloader/` folder with `.ctex` and no model (the Bugatti Chiron, an s21 add-on, ships
`carloader/vitello.ctex`: its car draws with the Vitello's textures, its readme says the car has
none without the `.ctex`) is not converted on its own: it would only change the stock livery it
takes over. It is converted once a new car of the same pack is built (s21 car, car copy); the stock
car whose textures it takes over shows them too, as with Czft.

Pool directory (`.ttpf`, vise `scripts/stream-texture/ttpf.py`): `"RDS5"`, `u32` chunk rows, `u64`;
rows `u64` (`(row & 0x3ffffff) x 256` file offset, `((row >> 30) & 0x3fffff) x 4096` address, a
chunk's size is the next row's address minus its own); at the next multiple of 256 after the rows,
`"ETPF"`, `u32 634`, `u32` count, `u32`, then count 16-byte records and count sorted `u64` keys.

### Czft (`car.txt`)

Seen in the Ford Fusion. `carloader/new/<car>/...`, or an installer's `car/<car>/` with `car.txt`
(`group=`, `donor=`, `title=`) and whole shared tables to merge.

Made a car copy of `donor=` named after the folder, shown as `title=` ([below](#new-cars-vicerpfs-car-copy)).
Used: the folder's `<car>[_mid|_hi].zft` and `<car>.ztd`, and its records (`vehicleinfo`,
`vehicleinfostr`, `hullinfo`, `handlinginfo`, `lights`, each where the copy has one) in place of the
copy's. Of the installer's whole tables next to the folder, each the game's table with the
car's rows appended (`installer/merge.cs`), `vehiclehandling.zmt` gives the car's handling row: the
row the game's table lacks under the car's name, where it differs from the one the copy cloned from
its donor (numbers set as a `.bikepack`'s handling values, other fields whole; a record type the
copy lacks is left out and logged; `table_diff.rs`, `czft.rs`). `<group>.zmt` (`car.txt` `group=`,
the class sheet, `PSIN`: the game's with the car's items appended) gives the car's items (by its
name), set in the copy's class file where they differ from it: every field that differs. Czft's
installer adds a car to its donor's class only (`group=` is the donor's; `app/NewCar.cs` `AddCar`
clones the donor's items of that sheet and refuses one without them), so the sheet has the donor's
items too and is the class the copy's file comes from; the Fusion's, the Vectra's and the Jetta's
do. One without them is logged as maybe of another class, and the car's items are taken all the
same. In the Fusion's (`vehicles_cars_sedan`, donor `meritlx`) the car's model item has its own 446
lamp points (the donor 225) and its own two lamp groups (part `101`, 0x110 bytes each, which index
the points), its box and car item the donor's. The copy's items list the car's three models
already (car copy). `merged.zmt` (the vehicle catalogue, a loose
resource) gives the car's catalogue records: those the game's catalogue lacks by structure and name
(`write/register.rs`), copied out as an `S21REG01` piece and merged into the catalogue after the s21
cars' records, in place of rows cloned from the donor's; records of the game's it changes are left
out and logged. The Fusion's adds 197 records of 18 structures (its group, 8 appearances, 12 presets,
its model and what they point to) and changes none; merged into the local game's, the
catalogue reads back with the car in it (a dry run of `Reg` and `catalogue::vehicle`, not the game).
Not used: `vehiclelist.zmt` (laid out as the content list, to which car copy's patch adds the car).
The piece's named records clash with an s21 car's and a car copy's kit and text code, as an s21
car's do (`plan.rs`).

### vicerpf (`vicerpf-mod.json`, `liste.txt`)

Seen in the BMW 320d E46 and the Seat Leon (G).

A vicerpf mod folder (vicerpf `docs/wiki/how-a-mod-is-laid-out.md`): files at their paths in the game,
each archive a folder of its name (`packs.rpf/packs/base/data/vehicles/vehicle_metadata.rpf/<car>/vehicleinfo.zmt`),
`stream/` for loose resources by name, `*.zmt.patch.json` for parts of data files (`xpath` + `add`),
`<entry>.like` for a new entry made like a stock one. `vicerpf-mod.json`: `name`, `build`, `cars`
(`name`, `shown`, `class`) the new cars, `files`.

- No new car, and nothing but stock-named `stream/` files: handed to vise-vfs as stream files (ready).
- New cars: put in the game as vicerpf's `install` would ([next section](#new-cars-vicerpfs-car-copy)).
- No new car but other archive entries: put in the game's tables as a car copy's are ([^vicerpf]); vicerpf
  itself rebuilds whole archives for them.

An installer's `modifs.zip` (Seat Leon `fichiers/installer.ps1`) builds such a folder at install
time. `liste.txt`, one line per file:

```
kind|path in the mod|size|SHA-256 of the result|SHA-256 of the source|zip entry
N   the zip entry as it is (e.g. `1.neuf` = vicerpf-mod.json)
=   the file of `vicerpf car copy <donor> <car>` output as it is (no entry)
C   that output with the entry's diff applied
M   a stock entry of the game (`vicerpf cat`) with the entry's diff applied
diff: { at: i32, n: i32, (at < 0: n bytes) }...   at < 0 takes the n bytes that follow, else n bytes of the source at `at`
```

The Leon is `car copy akane leon --shown 'SEAT Leon'` (vicerpf 0.15.0, its installer's script) plus
33 such lines. Autoport makes the folder the same way at start, checking every line's SHA-256.

A mod with no new car: its entries go in the game's tables at start with the car copies' and are
staged as theirs are; of two mods replacing one entry whole, the higher priority one's is kept. A new entry
made like a stock one (`<entry>.like`, the stock entry's name or path) goes in the package as an add-on file
by its name (`addon/<name>`): a loose resource with its `RSC8` head, from which vise-vfs reads its sizes, or
any file when the stock entry is no resource. A resource without that head is given one with the stock
entry's flags (vicerpf's rules): a sized file (VicePeds' `VRES`: `VRES`, u32 1, u32 virtual and u32
physical block bytes, the blocks) keeps its own sizes; a raw one keeps the stock entry's physical block
length and the rest is its virtual block (vicerpf `src/modpack.rs` `virt_of`, d7a5132). Nothing in a raw
file says where its blocks part, so when it is of another length than a stock entry with a physical
block that split is checked: each pointer in its virtual block (`0x5xxxxxxx` into the virtual block,
`0x6xxxxxxx` into the physical one, 8 bytes each) points inside its block, and no PSO region lies across
two of the game's memory blocks (vicerpf's `cut`). Left out (logged): such an entry of another type than
its stock one, a raw resource of another length that fails those checks or is too short for the stock
physical block, a raw model, texture dictionary, vertex buffer or clip of another length (vicerpf reads
their parts with files not vendored here, so the check can't run), a path the game has no entry at and no
`.like` for, and an
entry with no name or type to stage it by that does not fit its room as byte ranges
([below](#whole-tables-as-byte-ranges)).

vicerpf's loader `vicerpf_mods.dll`, which serves the archives vicerpf rebuilds from such a folder,
turns the game's signature check off (`vicerpf_mods.cpp`, `patchSignatureCheck`) with the same bytes
at the same place as `vise_core.dll` does for the tints, which takes a check found off already as
done; Autoport leaves it alone. A rebuilt archive and Autoport's package are two copies of game files:
Autoport reads the game's own archives, not the rebuilt ones, so one car in both loaders is two mods.

### New cars (vicerpf's `car copy`)

`car copy <donor> <car>` (vicerpf `src/newcar.rs`, vendored in `crates/vicerpf-cars`) writes a vicerpf
mod with a new car cloned from a stock one: its records under
`vehicle_metadata.rpf/<car>/` (vehicleinfo, vehicleinfostr, hullinfo, handlinginfo, lights; the class
file from the donor's `levels.rpf` archive as vehicleclass), patches adding it to `vehiclecontent`
(`packs.rpf`) and `vehiclehandling` (`data.rpf`), its label in each `data/lang/<language>_final.rpf`,
and the donor's models renamed. Autoport runs it on the game's own files
(`crates/autoport-write/src/write/carcopy.rs`). Checked once: for the Leon, all 18 files the installer takes
from `car copy` (`=` and `C` lines) are byte-identical to vicerpf 0.15.0's.

Sources, each made into such a folder at start and cached (`copies.rs`):
- a vicerpf mod folder: as it is;
- an installer's `modifs.zip` + `liste.txt`: `car copy`, then its lines (above);
- a Czft add-on (`car.txt` `donor=`): `car copy <donor> <folder name>`, the pack's
  `<car>[_mid|_hi].zft` (and `<car>.ztd`) over the copied models and its records over the copied
  ones, its own handling row, lamps, box and catalogue records ([above](#czft-cartxt));
- a `.bikepack` (`pack.json` `base`): `car copy <base> <name>`, the zip's `<name>[_mid|_hi].zft`
  (and `<name>.ztd`) over the copied models, its records over the copied ones, its handling values,
  lamps and box set ([above](#bikepack-bikepack));
- a Vehicle Forge add-on (`rvr-package.ini` `[package]` `name`, `template`, or an installed
  `package.json` `modelId`, `donor`): `car copy <template> <name>`, the models of its `addon/` folder, its `<name>.ztd` and its `<name>_vehicleinfostr.zmt`
  and `_handlinginfo.zmt` over the copied ones. Only when every new car of the `stream` folder has
  such a file;
- a loose add-on set (`stream/addon/<car>_vehicleinfostr.zmt`, nothing declared): as a Vehicle Forge
  add-on, its donor the stock car whose `vehicleinfostr` the set's was made from
  ([above](#loose-add-on-sets-streamaddon-_vehicleinfostrzmt));
- an `OpenSix` vehicle pack (`.o6veh`, alone or in an `.o6mod`): `car copy <donor> <name>`, its
  models over the copied ones ([above](#opensix-package-o6mod-o6veh));
- an `MVP1` recipe: `car copy esskey multivia` and `car copy sanchez multivia`, then the recipe
  over both ([below](#multivia-recipe-multiviadat)).
- an LNcarLoader add-on (`lncar.json` `baseCar`): `car copy <baseCar> <name>`, the models it names
  over the copied ones and its sound in the copy's `vehicleinfo` ([above](#lncarloader-lncarjson)).

Car copy names the copy's textures `<car>`; a `<car>.ztd` of the pack is the only one staged under
that name (the donor's own dictionary is not copied).

s21 cars are built by s21build instead ([above](#built-at-start-s21build)).

Delivery, all in the package:
- `stream/<pack>/addon/<car>_<file>.zmt` and `<car>[_mid|_hi].zft`: the new files. vicerpf names
  the records `<car>/<file>` inside a rebuilt `vehicle_metadata.rpf`; a loose file can't hold a `/`,
  and vise-vfs registers an `addon/0x<key>` file (VISE #613) only for a type the game looks up
  by 64-bit key, which `.zmt` is not (its key is 32-bit). So they get Vehicle Forge's loose names,
  the 32-bit keys of `<car>/<file>` in the records become those of `<car>_<file>`, and so do the
  content list's items. The models and `vehicleinfostr`/`handlinginfo` also form the add-on set of
  the changeset declarations (above).
- `stream/_shared/`: whole tables, every kept new car's patches applied in priority order:
  `vehiclecontent`, `vehiclehandling`, stock entries a pack changes (Leon: `vfxvehicleinfo`,
  `veh_core.zpt`), and `gameconfig`; and the vehicle catalogue (`lights_and_vehicleinfo`): s21 cars'
  records, then each declared car copy's rows cloned from its donor (`catalogue.rs`). Each is `RSC8` exactly when its stock entry is a resource, as
  vise-vfs `a5728c0d` and `53b3ba98` require of raw `.zmt` files.
- `tables/tables.json` (`vise.table_merge.v1`; `crates/autoport-ir/src/ir/vise.rs`) and its data
  files: the shared tables vise-vfs merges at its start, as rows instead of whole (the cars' names
  for `vehiclecontent`, s21 parts of the models, walk, rig, rims and handling lists, tint items
  ([above](#built-at-start-s21build)), `S21DIFF1` diffs of other stock entries), so another package's rows of the same table join them. vise-vfs serves
  its merged table over a package's whole copy, so a table goes there only when vise-vfs takes every
  row Autoport puts in it, and it is then left out of `stream/_shared/`. The register goes there as
  one `S21REG01` fragment (`register.s21reg`): the s21 cars' fragments, then the add-ons' and car
  copies' catalogue rows ([room](#the-vehicle-catalogue-lights_and_vehicleinfo-packsrpf)), but for
  those vise-vfs clones from the stock register itself, which are `clone` rows of the manifest
  ([clones](#the-vehicle-catalogue-lights_and_vehicleinfo-packsrpf)). Staged
  whole: the register when a graft or a patch by path changes it (the add-ons' rows are
  then built over that copy, in its room), a table that a vicerpf patch or an entry replaced by its path may change (car copies'
  patches), entries replaced whole, and diffs that change an entry's virtual size or of a type the
  game does not tell. The log names each.
- `overrides/platform/data/`: `vehiclehandling` and `gameconfig` again, since the game may open
  `data.rpf` tables by path (`HANDLING_FILE` is `$(target)/data/vehiclehandling`); not
  `vehiclehandling` when vise-vfs merges it, as it serves its merge at that path itself
  (`mods/.vise_cache/table-paths/`, the first `overrides/` root; VISE #686).
- `overrides/platform/data/lang/<language>_final.rpf/global.<ext>`: each language's text table with
  every kept car's shown name (its own for that language, else its American English one; a later
  car's wins for the same label). The languages are the nested archives of `data.rpf` holding a
  `global` text table, named from a list of known languages; one with another name is logged.
  Whole, as VISE has no merge of text labels (`VISE::_SET_TEXT_LABEL` changes only labels a table
  has; `tables.json` diffs keep an entry's size, and every language's table has one key): of two
  packages' copies of one, one is read (logged). VISE #625 proposes a `labels/` folder for this.

Why not vicerpf's way: `vicerpf mod install` rebuilds `packs.rpf` and `data.rpf`; vicerpf's docs say
archives a content changeset mounts are not loaded when served loose, so `vehicle_metadata.rpf`
can't be handed over as a folder. Shown names go by path only: a text table holds every label of one
language, and `global` has the same name in each language archive, so a stream replacement by name
could hit all of them.

`gameconfig`: when kept components add models, the `CVehicleModelInfo` pool is raised to the stock
size plus their number (never lowered; `gameconfig.rs`), the models the
[VISE packages in the packs](#vise-packages-in-a-pack-packagesid) add counted with them, once each.

### Whole tables as byte ranges

For the changed tables, written to `ranges/ranges.json` (no game file is staged whole with them; the
tints go to vise-vfs, above). An entry that does not fit its room is served by its copy in the
package: by its name in `stream/`, or by the path the game opens it by in `overrides/` (the tables
of `data.rpf`, the audio metadata of `audio.rpf`), which the game files Autoport rebuilt whole
before VISE 1.3.0 only repeated (the log says `not served as byte ranges: ...; its copy in the package by name or path
serves it`). An entry with no copy, untyped and of no known path (a graft of `audio.rpf`'s list of
metadata names, an untyped entry of `common.rpf` other than the tints), is left out, with a line
(`left out: ...; it has no name or type to stage it by`): the game loads an archive rebuilt whole only
with its signature check off. VISE [#808](https://github.com/letilav0/VISE/issues/808) proposes
replacing such `common.rpf` entries in the `common.rpf` vise-vfs rebuilds for the tints.
An entry vise-vfs merges from `tables/tables.json` (a table handed to it, an entry of its
`diffs`) is not served as byte ranges too: vise-vfs serves its merge in place of the stock entry, so
each change reaches the game once (one log line names them). Ranges stay for the entries vise-vfs
does not merge: a table Autoport stages whole, `gameconfig`. An entry's chunks keep
their stock stored + pad bytes: each changed chunk is recompressed (zlib best, else zopfli 15
passes), padded to exactly its stored size, else to stored + pad, with empty non-final deflate
blocks after the zlib header (5 bytes stored, 6 bytes fixed + stored; Vehicle Forge
`research/metadata_append.py` `pad_deflate`), encrypted as stored (CTR, its own inverse), and read
back to check (`rechunk.rs`, `Archives::rewrite_entry`). The trailer digest changes, but the game never
reads it (vicerpf `docs/FORMAT.md` column 0xB6F5BDB2C66DA2E9). A table whose decoded size changes is refused:
the archive's chunk table would change. Measured on 1.0.2.1: `gameconfig` with the pool raised fits
(chunk 2, 30,552 bytes, as zlib; chunk 1 only as zopfli, 24,628 bytes in 24,800, zlib -9 25,614), as does the Leon's `vfxvehicleinfo` (1 chunk); `vehiclecontent` and `vehiclehandling`
grow with every new car, so they don't, nor does the E46's `lights_and_vehicleinfo` (its virtual
block changes size, so would the index's size words). Stock `stream/` files a pack replaces whole
(`veh_core.zpt`) are not tried.

### Tables two cars change

Raw ranges in a table (entry type 11, `.zmt`; `game.rs` `TABLE`) are marked from the game before
planning (`load::mark_tables`), and two marked ranges don't clash: both cars load. hazey's S65 and M5
E39 both change `levels.rpf/53d561442fb2f882/f2ca2e00dbf7dfeb` (752,328 bytes decoded, 12 chunks).
After planning (`write/tables.rs`), each table more than one kept car changes is decoded with each
car's bytes, and the stock table gets every car's changed bytes, lowest priority first (the higher
priority car's win where two change the same byte; the log names them). It is served with the
[whole tables](#whole-tables-as-byte-ranges): as byte ranges recompressed in its stock room (`ranges/ranges.json`)
and as `stream/_tables/<name>.zmt` (vise-vfs). The cars' own ranges of it are taken out. A table that
can't be merged (a car's is another size, or the merge doesn't fit its stock room) keeps only the
highest priority car's ranges of it. Kept in `cache/_tables/` until a car sharing a table, its files
or the game's change.

### Two packs changing one car

Packs load in the order of their names and the first wins a clash (`plan.rs`). Two packs that replace
one stock car clash only on what both change of it, as their readers tell (`ir/aspect.rs`): its models
(and their textures), its sound, its handling, its catalogue (register records and its place on the
car list), its class sheet rows, its lamps, its labels, its walk, rig, rims, tints and live displays items,
or other files. A reader that does not tell counts as changing everything.

Byte ranges tell their own part, by the game file and the entry they fall in (`read/tables.rs`, from
the game before the plan): a range of `audio.rpf` (the Ducati sound pack's `.dat`) changes the sound;
one in a model or texture entry (`.zft`, `.ztd`, ...) the models; one in the handling table
(`vehiclehandling`) the handling; one in `lights_and_vehicleinfo` or `vehiclecontent` the catalogue;
one in a language archive's `global` text table the labels; one in the s21 lists (walk, rig, rims,
tints, live displays, the compact class sheet) their part; one in `am_lights_proxy` the lamps. Any other range of
another archive may change anything but the sound. A `stream` folder (or loose models, Czft's
`carloader`) of model files only changes its models; hazey's own engine sound adds the sound. So a
sound pack and a pack of the car's models both load, as do a pack of its handling and one of its
catalogue record; two packs of its models do not. Bytes (outside a table) and register records clash
as before, whatever the parts.

A pack that clashes is set aside whole, but for two kinds. One that only replaces models with files: a
car whose every changed part another pack kept before changes too goes from it, and one whose reader
tells it changes more than its models loses only its models when they are all another pack changes of
it. One whose byte ranges alone change the parts another pack kept before changes (hazey's MET SOUND
packs: the car's models and its engine sound in one `car.dat`): the ranges of those parts go (a range
the game does not tell goes with any of them), and the rest loads, unless what is left still clashes
(its bytes overlap a kept pack's, or its records) or nothing is left. The report says what it left
out: ``left out: `fast`, also replaced by <pack>, kept`` for a whole car, ``left out: `fast` models,
also changed by <pack>, kept`` for its models, ``left out: `fast` models (2 byte ranges of
levels.rpf), also changed by <pack>, kept`` for ranges, which the log also names with the pack's file
and the reason.

### Car recipe (`installer/car.json`)

Seen in the BMW M2 and M5 1.3.0 (shapowed). The pack no longer ships the files of the game it changes:
its `installer/install.ps1` builds them from the player's game, as described by `installer/car.json`.
Paths in it are relative to the `files` folder beside `installer`.

- `tables`: `file` (`cars/<car>/car/<key>.bin`, which the pack's `patches.txt` names), `archive`
  (`packs.rpf`), `size`, `parts` (`[offset, length, zlib]` of the archive file: a zlib piece loses
  its 2-byte header and is inflated; the pieces are joined), `changes` (`[offset, hex prefix of the
  SHA-256 of the old bytes, base64 new bytes]`) and `sha` (SHA-256 of the result). `extra` and
  `shaBoth`: more changes and their result when the recipe's `other` car is loaded too; `shaAlso`:
  results it may have when another mod changed the game file. A table that is not `needed` is left
  out when the game's bytes differ (`without` says what goes missing).
- `parts`: stream files (`mods/stream/<folder>/<part>.zft`) built from a stock one (`parts` pieces,
  `old` the hex prefix of its SHA-256) and `installer/parts/<patch>`: `CPD1`, a 2-byte zlib header,
  then deflate of `n: i32`, `k: i32`, `k` x `(to: i32, from: i32, len: i32)` copies of the stock
  bytes, then `n` bytes added (mod 256) to the output's bytes. `sha` is the result's SHA-256.
- `files`: the pack's own files with their SHA-256.

Autoport builds the tables and the parts in its cache (`car-recipes/`) at start, every hash checked,
then reads the pack's `patches.txt` over the built tables and rebuilds the resources as for any
`patches.txt`. The parts are served as vise-vfs files. Another game version is refused before
anything is served.

### Valoria recipe (`recipe.bin`)

`VRV1`, seen in Valoria Real Vehicles v2.

`scripts/recipe.cs`, which the installer compiles and runs. All `num` are LEB128.

```
"VRV1", then one raw deflate stream:
  archive: string      .NET BinaryReader string (7-bit length, UTF-8): "levels.rpf"
  count: num           1 ... 4096
  count x { at: num, stored: num (8 ... 16,000,000), size: num (1 ... 64,000,000), before[32], after[32] }
  for each block, until size bytes are made: { n: num, n new bytes, c: num, (c > 0: src: num) }
```

A block is one chunk of a resource: `stored` zlib bytes at `at` of `levels.rpf` that decode (skip 2
bytes, deflate) to `size` bytes whose SHA-256 is `before` (total of all <= 1,000,000,000). An op's `c`
bytes come from offset `src` of all blocks' stock bytes joined in table order. The rebuilt block (also
`size` bytes) has SHA-256 `after`. The installer writes `<at hex>.bin` per block and a `patches.txt`
over them; Autoport does the same in its cache (`recipes/`), then rebuilds the resources as for any
`patches.txt`. Checked on 1.0.2.1: all 208 blocks of the BMW M4 and 154 of the GT3 RS rebuild to their
`after` hashes (the Taycan's and Testarossa's stock blocks were not fetched).

### Multivia recipe (`multivia.dat`)

`MVP1`, seen in the Principe Multivia.

`files/builder.cs`. `"MVP1"`, `body size: i32`, a raw deflate body: `files: i32`, then per file `kind: u8`,
`path` (i32 length + UTF-8), SHA-256 of the result. Kind 0: `size: i32`, sources (`i32` count of
path + SHA-256), `ops: i32` x 9 bytes (`i8` source or -1 for new bytes, `i32` offset, `i32` length),
new bytes (`i32` length + bytes). Kind 1: a model from one source, with float transforms and its
engine's triangles re-indexed. Every source is a file of `vicerpf car copy esskey multivia` or
`car copy sanchez multivia` output. The result is a vicerpf mod adding `multivia`
(`crates/autoport-read/src/read/formats/mvp1.rs` decodes it, `crates/autoport-write/src/write/multivia.rs`
builds from it); `--shown` of its `install.ps1` is the shown name.
The recipe's own SHA-256 checks pass for all 20 files on 1.0.2.1 (dry run).
2.0.0 (`package.ps1`) also builds from six of the game's part models as they are (the Mammoth parts
are laid out like them), which its installer extracts with `vicerpf extract`: its sources
`donor/levels.rpf/<archive>.rpf/<key>.zft`. Autoport reads those entries from the game and hands
them over decoded with no loose `RSC8` head, as `extract` writes them; with all six, the recipe's
checks pass on 1.0.2.1 (dry run).

### OASIS (`.viCAR`)

PROJECT OASIS (zzXTion, PolyForm Noncommercial) shares a car as a `.viCAR`: a plain zip
(`desktop/GaragePackage.cs`, `Validate`), at most 16 entries:

```
workshop.json                 {"version": 1, "id": "<id>", "route": "replace" | "addon", "displayName",
                               "author", "hashes": {<entry>: <SHA-256>}, "engineSound", ...}
mods/stream/<id>/<id>.zft, <id>_mid.zft, <id>_hi.zft        route replace: <id> is the stock car
resources/<id>.zft, _mid.zft, _hi.zft, <id>_vehicleinfostr.zmt [, <id>_handlinginfo.zmt]
                                                            route addon: Vehicle Forge's add-on set
index/addons.tsv, index/resources.tsv                       route addon: VISE's add-on lists
badges/<id>.color.dgtex, <id>.normal.dgtex, <id>.vibadge    optional
bindings/lamps.zmt, preview.png, a notes `.txt` named in Chinese, project.viwork (the editable project, a zip)
```

A replacement is read as a VISE package (`stream/`). An add-on's `_vehicleinfostr.zmt` is the donor's with one
8-byte link cleared; OASIS names no donor and finds it from a table of those hashes
(`GarageAddonIndex.cs`). Autoport clears the same slot in each stock car's `vehicleinfostr` and
takes the one that matches (`write/oasis.rs`; in 1.0.2.1, 323 of the 327 cars have the slot, no two
alike, and 97 of them are OASIS's donors). Its models (`resources/<id>{,_mid,_hi}.zft`) go over
`car copy` of that car. Its `_vehicleinfostr.zmt` holds nothing of the car's own (the donor's bytes, slot
cleared), so the copy's is used; `index/` is VISE's lists, which the package writes itself. Its
`_handlinginfo.zmt` (optional) is read as the car's own handling row (`read/rows.rs`) and left out of
the package, which logs it: OASIS's own registration refuses a car with one
(`GarageRegistration.cs`, `Check`: it registers with the donor's handling), and with no pack found its
content is unchecked. It holds no handling values: it is Phoenix's `handlinginfo` (17,840 bytes after
the head) with its one entry moved to the car's key (`src/handling/03-input.js` `createBinding`;
`inspectBinding` checks the rest against a fixed digest). The car's values (five) go in a
`vehiclehandling.zmt` OASIS writes apart (`src/compiler/80-build.js`, `V.handling.create`), which a
`.viCAR` cannot hold (`Validate` refuses an entry it does not list), so there is no row of the
car's own to set in the copy's. Its editable project, `.oasis`, is a 3D source: recognised, not loaded.
Also left out: `bindings/lamps.zmt`, which OASIS keeps as compiler evidence, never as a loose file
(`src/features/03-export.js`), and the badges. The two `.dgtex` are new textures (key at +16) that only
OASIS's own VISE plugin asks the game for, wired by the `.vibadge` table it reads from
`mods/textures/VI-Workshop/` (`desktop/badges/plugin.cpp`, `metadata.hpp`).

### OASIS independent install (`vi-workshop-independent/`)

Seen in the Subaru WRX STI 2005 (an installer zip, `INSTALL.cmd` copying its `files/` into VODKA's
folder). PROJECT OASIS's independent install (`desktop/ProfileIndependent.cs`,
`IndependentUpload.cs`, commit `22079c9`) puts new cars with no donor in
`mods/stream/vi-workshop-independent/`:

```
addon/<id>.zft, _hi.zft, _mid.zft   the models
addon/vm<8 hex>.zmt                 the car's own vehicleinfo record (<8 hex>: the 32-bit name of <id>)
addon/vg<8 hex>.zmt                 its geometry
addon/<alias>.zmt                   its vehicleinfostr, hullinfo and handlinginfo, by names OASIS makes
                                    of the 32-bit names of <id>/<kind>
vehiclecontent.zmt                  the game's content list, its startup list grown by the 4 records'
                                    names (not the geometry's)
vehiclehandling.zmt                 the game's handling table with the car's row appended (the same
                                    file again as mods/platform/data/vehiclehandling.zmt)
vehicles_cars_<class>.zmt           the class sheet with the car's rows appended
```

beside `mods/audio/config/game_common.dat581.rel`, the badges in `mods/textures/VI-Workshop/`, the
menus (`mods/VIWorkshop/addons.tsv`, `WorkshopSession/VehicleForge/addons.tsv`: id, key, shown
name), the pack's plugins and its script. The content list's startup list names the car's records
(OASIS's `StartupNames` reads it).

Autoport reads one component per car of `addon/` that has its three models and its record
(`read/scan/independent.rs`), shown by the menu's name. `addon/` is staged as add-on files
(`stream/<pack>/addon/`). Each table beside it is read as the rows it appends to the game's
(`read/independent.rs`, `write/shared.rs`), not staged whole: the content list's startup list and the
class sheet's rows are merged by Autoport with the other cars' rows (vise-vfs takes only car names
for the content list, and no class sheet but the compact one), the handling row by vise-vfs with
the other cars'. A table that is not the game's with rows appended is left out, logged. The audio
metadata is read as the sound objects it adds, as the V Cars packs' ([Sound banks](#sound-banks-audiorpf)),
and the script (`scripts/<name>.luau`, with its `scripts/sounds/`) runs from the package as a pack
script ([Loose add-on sets](#loose-add-on-sets-streamaddon-_vehicleinfostrzmt)). The menus are
OASIS's own; Autoport's menu spawns the car.

Its pack's plugins (read with their sources, not run):
- `subaru-boot.asi` (cut down from Real Garages VI's `rgvi-loadout`, MIT), sent the car by the
  script's `subaru.boot` event every 2 s: when the car has a boot door, it sets the model info's
  word at `+0x36C` to the sedans' layout `0x92FF53C0` when it is 0, and sets the loadout and
  storage bits of the car's lock record. The layout goes in as data: the model field hashed
  `0x37B841D6` (`+1068` of a model definition, 0 in the car's record; `0x92FF53C0` in 17 of the 34
  stock sedans on 1.0.2.1, so it looks like where `+0x36C` comes from) is set in the car's own
  record when it is 0 and the pack ships the plugin (`_0x37B841D6` in the IR, the way vicerpf
  names a field by its hash). The model field named `layout` (`+256`) is another one; the car's
  record has the sedans' `0x5633CF1B` there already. The lock record's bits have no file-only way:
  left out, logged, until VISE [#783](https://github.com/letilav0/VISE/issues/783).
- `workshop-badges.asi` (OASIS, PolyForm Noncommercial): three hooks that add two new texture keys
  (the two `.dgtex`, wired by `<id>.vibadge`) to the car's model's texture list. vise-textures
  serves only keys a model asks for, so both are left out, logged, until VISE
  [#784](https://github.com/letilav0/VISE/issues/784).

### AmericasM resource (`resource.toml`)

Vonsek's gta5-to-gta6-asset-converter (`src/vehicle.rs`, `write_vehicle`), for AmericasM:
`resource.toml` (`[resource]`, `api_version = 2`, streamed files listed), `stream/<name>.zft`,
`_mid`, `_hi` (uncompressed `RSC8`), `stream/<name>.zmt` (the car's description, when it is new),
`data/driving.meta` and optional Lua scripts. Its `stream/` files are read as a VISE package (`stream/`): models under
stock names load as replacements.

### ViceHook package (`vicemod.json`)

ViceHook's mod package (ViceHook `docs/PACKAGE.md`; read by its `installer/install.ps1`,
`Read-Package`, which `install.bat -Mod <zip>` runs). A zip with `vicemod.json` on top (`id`, `name`,
`version` required; `id` letters, digits, `-` and `_`) and up to three folders, nothing else:

```
vicemod.json
asi/            plugins (.asi, .dll), copied beside ViceHook.dll
scripts/<id>/   a Lua mod (main.lua)
data/           a vicerpf mod folder (data/vicerpf-mod.json), or loose files: data/<mount>/<path>
```

The installer hands a `data/` with `vicerpf-mod.json` to `vicerpf mod install`, which rebuilds the
archives; else it copies `data/` to `loose\<id>\` of ViceHook's mods folder, where vicerpf's loader
`vicerpf_mods.dll` serves each file in place of the game's at `<mount>:/<path>` (`g` is the game
folder, so `data/g/common.rpf` is a whole archive). Streamed files go in `data/stream/<name>`: one
with a game file's name replaces it, a new name is added. ViceHook's own code reads no car files:
`src/addoncars.cpp` only guards the game's car register, and `src/rpfmods.cpp` runs vicerpf.

Autoport reads the package itself, with no ViceHook installed, and what it frames as the formats
they are: `data/stream/` as
[VISE package (`stream/`)](#vise-package-stream-dgtex), a `data/` vicerpf mod as [vicerpf](#vicerpf-vicerpf-modjson-listetxt).
`asi/` plugins and `scripts/` Lua mods are set aside, as in any pack. Loose files at other game paths
are whole game files: Autoport's package serves each at `overrides/<mount>/<path>`, where vise-vfs's
loose mount serves it in place of the game's `<mount>:/<path>`, as vicerpf's loader does (the first
folder is the mount, `g` the game folder; a `.rpf` too, while `vise-vfs.ini` keeps
`allow_rpf_overrides`, its default; VISE `plugins/vise-vfs/src/vfs_index.hpp`). Whole, not as byte
ranges: they replace files of the game folder and files inside its archives alike, and the package
needs no game to build them. vise-vfs takes no file at the top of `data/`, in `data/textures/` or
`data/.vise_cache/`, or in a folder named `patches` or `.disabled` (`layer1_skip_directory`): those
are left out and named in the log. Each counts towards the package's caps (above); of two packs
serving the same path, the first in priority order keeps it (`write/package.rs`, `stage`). A `vicemod.json` the installer
would refuse is an error for the pack. No car pack in this format was found on gta6-mods.fr or GitHub
(code search for `vicemod.json`, 2026-12-31): the packages there are plugins.

### VICS one-file mod (`.dll`, `.so`)

VI Car Studio's export of a mod as one file (elmaleek03/VI-Car-Studio,
`app/VICarStudio/Services/ModExport.cs`, `Pack`; read by its `pengvin/loader/src/carried.rs`): a `.dll`
for the Windows launchers with a mods folder, a `.so` for PengVIn. The file is the loader's binary (on a
`.dll`, then vicerpf's `vicerpf.exe`), then a gzip stream, then a trailer at its end:

```
VCSDLL01, u64 version, u64 builder place, u64 builder size, u64 data place, u64 data length   (.dll)
VCSCAR01, u64 data place, u64 data length                                                      (.so)
data (gzip): "vcs1", then per file { i32 name length, name, u64 time (ns), u64 size, bytes }, i32 0
```

The data ends where the trailer starts. Its files: `mod/vicerpf-mod.json` and each file it lists under
`mod/`, the licences, and on a `.so` also `vicerpf-<version>` (vicerpf's Linux binary) and a `README.md`.

Autoport tells one by its trailer and never loads it: it reads the trailer, unpacks
the data (names of at most 4096 bytes, no `..`, no `\`, sizes within an archive's caps) and writes
only the files below `mod/`, into its cache, where `mod/` is read as a
[vicerpf mod](#vicerpf-vicerpf-modjson-listetxt). One inside a pack with other car files is read as a
pack of its own. VI Car Studio shares Vice City Studio's code (its namespace `GTA6TechStudio`), so such
a mod is refused as [one of Vice City Studio's](#vice-city-studio-mod-vicerpf-modjson-vcs) is when
it holds the studio's additions. No exported mod was found (GitHub, 2027-01-02): the project's releases
are the studio itself.

### Keystone data mod (`mod.json`)

Keystone's mods (dazacode/keystone, `docs/spec/mod-json.md`, draft 0.1): `mods/<id>/mod.json` with
`"spec": 1`, and mods turned off in `mods/.disabled/<id>/`. A data mod for vicerpf,

```json
{ "spec": 1, "id": "me.car", "kind": "data", "framework": { "id": "vicerpf", "version": ">=0.8" },
  "entry": "package" }
```

names its package as `entry`: a folder with `vicerpf-mod.json`, or a `.zip` with it at the top or in
its one top folder (`tool/src/vicerpf.rs`, `package_name`), which Keystone's tool hands to
`vicerpf mod install`. Autoport reads the folder as any [vicerpf mod](#vicerpf-vicerpf-modjson-listetxt)
and the `.zip` as a pack of its own; an `entry` that leaves the mod's folder or is neither is an error
for the pack, and a mod in `.disabled/` is refused. Scripts, plugins and frameworks (`kind` other
than `data`) are the files of their own formats, set aside as any pack's. No car mod in this format
was found (GitHub, 2027-01-02).

### Vice City Studio mod (`vicerpf-mod.json`, `vcs/`)

Vice City Studio's mods (DVS-code/Vice-City-Studio; Torqsmith's GTA VI part builds on it), shared
on [vicecitymodz.com](https://vicecitymodz.com): a vicerpf mod folder made with the studio's own
vicerpf (vicerpf 0.3.0 with its changes, `third_party/vicerpf/VCS-CHANGES.md`), plus folders of the
studio's own (`ModActions.IsProjectDirectory`): `vcs/` (its mod loader's part: `cars.txt`, one line
`<new car>\t<stock car it was made from>` per car, `actions.txt` buttons, `scripts/*.lua`), and the
sources of its editors (`tuning/`, `liveries/`, `pictures/`, `vcs-sources/`, `skins/`,
`animations/`). vicerpf installs none of them, and neither does Autoport: they are no entries of the
mod.

A download with no `vicerpf-mod.json` is found by the studio's own rule (`Library.cs`, `RootOf`):
its folder is the one above the first `*.rpf` or `vcs` folder of a file's path, and its files are
those `mod init` lists, every file in a folder of it but the system's (`Thumbs.db`, `desktop.ini`,
`.DS_Store`). Such a folder inside or around another is refused, as is one of nothing but the
studio's own folders.

The studio's vicerpf reads more than vicerpf does: `<file>.vcsadd` JSON changes (`copies`, `lists`,
`values`, `records`, `words`, `handling`, `root_files`, `models`, `lit`/`unlit`: new cars merged into
the content list, the class files and the handling, sound words), and 16-byte tags at the end of a
file (`VCSVIRT\0` and the size of its virtual block, `VCSLIKE\0` and the entry it is made like,
`VCSDEP\0\0` and a texture it needs). Autoport reads neither, so a mod with any of them is refused,
naming its first such file. All 8 car mods of vicecitymodz.com checked (2027-01-02: `DRAG GTR`,
`tmax560`, `tmax560v1`, `tmax530`, `450 YZF no mark`, `lambo countach`, `m3-adro`,
`Honda Fit Jazz 2003-2008`) have a manifest, a `.vcsadd` and tagged files.

### mod-loader-ext (`rpf/`, `files/`)

mod-loader-ext's data mods (mexht/mod-loader-ext, its README and `src/mod_loader_ext.cpp`): each mod
a folder beside `mod_loader_ext.dll` in VIctory's or Darner's mods folder,

```
mods/mod_loader_ext.dll
mods/<mod>/mod.json                     optional: name, version, requires, files
mods/<mod>/rpf/<path>.rpf               a whole archive, served in place of the game's <path>.rpf
mods/<mod>/files/<path>                 a loose file, served in place of the game's <path>
mods/<mod>/.disabled                    the mod is skipped
```

Mods load in folder-name order, a later one winning a path. Autoport takes a folder holding `rpf/` or
`files/` as a mod when it has a `mod.json` that is not Keystone's or lies beside the loader: each
archive and file is a whole file of the game folder, served at `overrides/g/<path>` as a
[ViceHook package](#vicehook-package-vicemodjson)'s loose files are; one under a folder named
`patches` or `.disabled` is left out and named in the log, and a mod with `.disabled` is refused. The
loader itself is set aside. A whole archive is the one game version's it was rebuilt from. The one mod
found in this layout, the [DualSense input mod](https://github.com/mexht/dualsense-input-mod) 0.1.0
(`rpf/data.rpf`, `files/data/ttdb/ui/platform.ttpf`), changes no car.

### Recognised, not loaded

| Marker | Format |
|---|---|
| `*.vehicle` | Vehicle Forge project |
| `*.vadd`, or `vehicle.json` (`"schema": 1`, `model`) | Vehicle Forge's share file (`studio/project.py` `export`): the project and its GLB or glTF under `assets/`; Astra XO Modkit writes the same |
| `*.oasis`, or `project.json` (`"version": 1`, `"module": "vehicles"`) | PROJECT OASIS project (`src/ui/11-oasis-home.js`): `project.json` and `source.glb`, the car's id at `settings.values.id` |
| `*.vmpatch` (`VIMODPT1`) | VI-VehicleMods (lucienlmy, jailbroken PS5) `tools/import/make_patch.py`: a header (version, flags, stock and result sizes and SHA-256s, the archive's offset in its container, the range count, six string lengths), the strings (app path, container `levels_concat.rpf`, car, donor, game id, game version), then per range its offset, length, stored length and bytes (zlib when stored < length) |
| RSC7 (`.yft`, `.ytd`) | V resources |
| `index.json` (`"version": 1`, `cars`, each with a `.glb` `file` and `made`) | CarsVIMod's showroom (Lqpv/CarsVIMod-Showroom): per car its model, a `.glb` from the repo's `cars` release, and the settings CarsVIMod's workshop builds it with on the player's game (`made`: `car`, the stock car it is built on, `own`, `size`, `title`); one refused entry per car |
