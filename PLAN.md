# Plan

## Left to do

- [ ] s21 add-ons render untextured (zVipeer F&F): their models embed their textures (`lancer_hi.zft`: 32, keys in no vehicle pool); find in the game whether they draw with a VISE that has `.like` (#690), else stage them as `.dgtex` adds
- [ ] Converter: the stock bikes' rows in `bikes.txt` (read on the PC), then the CBR1000RR over one; or-io back to ragetools/openrage once [openrage #202](https://github.com/ragetools/openrage/pull/202) (Enhanced params blocks, #201) merges
- [ ] Needs VISE upstream: [#673](https://github.com/letilav0/VISE/pull/673) (new `0x<key>.zmt`, `own_body`), [#675](https://github.com/letilav0/VISE/pull/675) (tints without `common.rpf`), [#686](https://github.com/letilav0/VISE/pull/686) (merged register served)

## To check in the game

- Golf R Mk7.5 with an s21 car or add-on: its register built over (log line), its akane changes and the add-on both load; the M2 1.3.0 alone: `common_vehicle.zmt` and `lights_and_vehicleinfo.zmt` by name load (no `no stock asset` line); Autoport's `_shared` compact sheet loads by name
- With VISE 1.2.5, after #79 and #81: R8, Bugatti, Golf GTI, Mustang, Constellation, 205evo2, VCPD Cruiser, V Cars
- Valoria and the 157-car pack together after #75 (only the shared cars left out); with the other packs
- Add-ons on VISE 1.2.5 draw their donor's textures through `.like` (#93); zVipeer F&F cars textured or not
- Engine sound (#109): an add-on plays its donor's sound on Windows and Linux, with an engine-swap mod, next to Hazey's loader or LNcarLoader
- `lncar.json` (#100): the car spawns, its models load with and without an `RSC8` head, its sound follows `audio`
- Ninja H2 `.o6mod` (#99), the real vehicles pack's DFX2 car fix (#103), the A45 and Mustang loose sets (#98), CarBox's M4
- Hazey M3 CS, M5 G99 and S65; `valet.ini` gauges, roof and names (#102); s21 live dials (#104)
- 157-car pack: tables named by key served as byte ranges (log line, no `.zmt` warnings in `vise.log`), `.o6tail` parts loose in `cars\` (#114, #115)
- `.s21patch` liveries of the Golf GTI, Delta S4 and 205 show (#116)
- Fusion's lights on its own body (#117); a converted add-on's class shows in menus, also when it differs from its donor's
