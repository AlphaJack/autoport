# Plan

## Left to do

- [ ] s21 add-ons render untextured (zVipeer F&F): their own textures reach no pool; `.s21patch` livery patches to `.dgtex`
- [ ] OpenSix 157-car pack: 76 redirected `0x<key>.zmt` entries vise-vfs can't take by number; serve as `levels.rpf` ranges
- [ ] OpenSix `.o6tail` parts dropped loose in `cars\` are not found (work only in their own folder)
- [ ] Golf R `lights_and_vehicleinfo.zmt` and M2 `0xd5ad9b21ad36303a.zmt` lose vise-vfs stem collisions
- [ ] Converter: gen9 (Enhanced) V models wait on or-io fixes ([openrage #201](https://github.com/ragetools/openrage/issues/201) and `Material::params`); bike donors
- [ ] Czft class sheet reader; V mods' `.meta` rows into game tables
- [ ] vicerpf `.like` entries with no `RSC8` head (sizes unknown, left out)
- [ ] Needs VISE upstream: [#673](https://github.com/letilav0/VISE/pull/673) (new `0x<key>.zmt`, `own_body`), [#675](https://github.com/letilav0/VISE/pull/675) (tints without `common.rpf`), [#686](https://github.com/letilav0/VISE/pull/686) (merged register served)

## To check in the game

- With VISE #686, after #79 and #81: R8, Bugatti, Golf GTI, Mustang, Constellation, 205evo2, VCPD Cruiser, V Cars
- Valoria and the 157-car pack together after #75 (only the shared cars left out); with the other packs
- Autoport's VISE Menu page: pack switches, Rescan; a save holding an add-on whose pack is turned off
- PengVIn: the port loads the plugin, lists the add-ons, `vise:rescan` applies a new package
