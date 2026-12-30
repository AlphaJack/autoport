# Plan

## Left to do

- [ ] VISE 1.2.2: shared tables and catalogue rows as `tables/tables.json` fragments; then the Principe Multivia's rows fit
- [ ] Czft class sheet reader; V mods' `.meta` rows into game tables
- [ ] vicerpf `.like` entries with no `RSC8` head (sizes unknown, left out)
- [ ] s21 `.s21patch` livery patches to vise-textures `.dgtex`
- [ ] Vehicle Forge `own_body` in Autoport until [VISE #625](https://github.com/letilav0/VISE/issues/625) ships
- [ ] M3 CS Touring: its two new `0x<key>.zmt` tables need [VISE #625](https://github.com/letilav0/VISE/issues/625) (PR in progress)
- [ ] Tints without rebuilding `common.rpf`: [VISE #627](https://github.com/letilav0/VISE/issues/627) (PR in progress)
- [ ] Converter: gen9 RS6 variants wait on [openrage #201](https://github.com/ragetools/openrage/issues/201)
- [ ] Tequila Native: add-ons crash at start (`tequila_native.dll` via RegisterStreamingFile); retest with VISE 1.2.2

## To check in the game

- Add-ons: they spawn from the package's VISE Menu page (Leon, VCPD Cruiser, 205, R8, Bugatti, Golf GTI,
  Mustang, Constellation); their wheels, `zbft` and audio metadata load
- Replacements not yet seen: Golf R (`0x<key>.zft`), M5 E39 + S65 merged table, Revuelto next to the Bugatti
- Autoport's VISE Menu page: pack switches, Rescan
- A save holding an add-on whose pack is then turned off
- Shared-table rows merged by vise-vfs from `tables/tables.json` next to another package's
- s21 tints (`common.rpf` rebuilt); an OASIS and an AmericasM replacement; models from `autoport convert`
- PengVIn: the port loads the plugin, lists the add-ons, `vise:rescan` applies a new package
