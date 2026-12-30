# Plan

## Left to do

- [ ] Czft class sheet reader; V mods' `.meta` rows into game tables
- [ ] vicerpf `.like` entries with no `RSC8` head (sizes unknown, left out)
- [ ] s21 `.s21patch` livery patches to vise-textures `.dgtex`
- [ ] Vehicle Forge `own_body` in Autoport until [VISE #625](https://github.com/letilav0/VISE/issues/625) ships
- [ ] M3 CS Touring: its two new `0x<key>.zmt` tables need [VISE #625](https://github.com/letilav0/VISE/issues/625) (PR in progress)
- [ ] Tints without rebuilding `common.rpf`: [VISE #627](https://github.com/letilav0/VISE/issues/627) (PR in progress)
- [ ] Converter: gen9 RS6 variants wait on [openrage #201](https://github.com/ragetools/openrage/issues/201)
- [ ] Tequila Native: add-ons crash at start (`tequila_native.dll` via RegisterStreamingFile); retest with VISE 1.2.2

## To check in the game

- Add-ons still not spawning: VCPD Cruiser, R8, Bugatti, Golf GTI, Mustang, Constellation (#59), 205evo2 (#61),
  V Cars (#60), Multivia 2.0.0 (#62); then their wheels, `zbft`, audio metadata, the Revuelto next to the Bugatti
- Golf R `lights_and_vehicleinfo.zmt` and M2 `0xd5ad9b21ad36303a.zmt` lose vise-vfs stem collisions (merged register, Golf R)
- Autoport's VISE Menu page: pack switches, Rescan
- A save holding an add-on whose pack is then turned off
- Shared-table rows merged by vise-vfs from `tables/tables.json` next to another package's
- Add-ons' catalogue rows (Principe Multivia's included) from the register fragment in `tables/`
- s21 tints (`common.rpf` rebuilt); an OASIS and an AmericasM replacement; models from `autoport convert`
- PengVIn: the port loads the plugin, lists the add-ons, `vise:rescan` applies a new package
