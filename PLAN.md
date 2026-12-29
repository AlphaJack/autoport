# Plan

## Left to do

- [ ] Catalogue: room for more add-on rows (the Principe Multivia's do not fit, so it is left out)
- [ ] M3 CS Touring: vise-vfs refuses its two new `0x<key>.zmt` tables (`stream:sync_error`)
- [ ] Czft class sheet reader; V mods' `.meta` rows into game tables
- [ ] vicerpf `.like` entries with no `RSC8` head (sizes unknown, left out)
- [ ] s21 `.s21patch` livery patches to vise-textures `.dgtex`
- [ ] Converter: gen9 RS6 variants wait on [openrage #201](https://github.com/ragetools/openrage/issues/201)
- [ ] Scaling bench: stages that need a game are `UNMEASURED`
- [ ] Once local builds are allowed: `--timings` on real packs; dry runs of the R8 and a converted add-on
- [ ] Waiting on VISE: [#624](https://github.com/letilav0/VISE/pull/624) shared-table merge,
      [#625](https://github.com/letilav0/VISE/issues/625) generic package folders (then Vehicle Forge
      `own_body`), [#627](https://github.com/letilav0/VISE/issues/627) tints
- [ ] Release: merge the release-plz fix, then tag and assets; `LIBERTYCITY_FILE_ID` after the first upload

## To check in the game

- Add-ons: they spawn from the package's VISE Menu page (Leon, VCPD Cruiser, 205, R8, Bugatti, Golf GTI,
  Mustang, Constellation); their wheels, `zbft` and audio metadata load
- Replacements not yet seen: Golf R (`0x<key>.zft`), M5 E39 + S65 merged table, Revuelto next to the Bugatti
- Autoport's VISE Menu page: pack switches, Rescan
- A save holding an add-on whose pack is then turned off
- s21 tints (`common.rpf` rebuilt); an OASIS and an AmericasM replacement; models from `autoport convert`
- PengVIn: the port loads the plugin, lists the add-ons, `vise:rescan` applies a new package
