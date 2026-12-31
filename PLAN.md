# Plan

## Left to do

- [ ] s21 add-ons render untextured (zVipeer F&F): their models embed their textures (`lancer_hi.zft`: 32, keys in no vehicle pool); find in the game whether they draw with a VISE that has `.like` (#690), else stage them as `.dgtex` adds
- [ ] Golf R `lights_and_vehicleinfo.zmt` and M2 `0xd5ad9b21ad36303a.zmt` lose vise-vfs stem collisions
- [ ] Converter: the stock bikes' rows in `bikes.txt` (read on the PC), then the CBR1000RR over one; or-io back to ragetools/openrage once [openrage #202](https://github.com/ragetools/openrage/pull/202) (Enhanced params blocks, #201) merges
- [ ] Czft class sheet reader; V mods' `.meta` rows into game tables
- [ ] Needs VISE upstream: [#673](https://github.com/letilav0/VISE/pull/673) (new `0x<key>.zmt`, `own_body`), [#675](https://github.com/letilav0/VISE/pull/675) (tints without `common.rpf`), [#686](https://github.com/letilav0/VISE/pull/686) (merged register served)

## To check in the game

- With VISE #686, after #79 and #81: R8, Bugatti, Golf GTI, Mustang, Constellation, 205evo2, VCPD Cruiser, V Cars
- Valoria and the 157-car pack together after #75 (only the shared cars left out); with the other packs
