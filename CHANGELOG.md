# Changelog

## [0.0.3](https://github.com/AlphaJack/autoport/compare/v0.0.2...v0.0.3) - 2027-01-02

### Added

#### Cli

- Write a vise package from autoport convert ([#228](https://github.com/AlphaJack/autoport/pull/228))
- Take every field of a czft car's class items ([#200](https://github.com/AlphaJack/autoport/pull/200))

#### Core

- Name the mod whose patch is over a code pattern ([#126](https://github.com/AlphaJack/autoport/pull/126))
- Add valet's catalogue item and mod shop parts through vise ([#229](https://github.com/AlphaJack/autoport/pull/229))
- Clone add-ons with row-named fields and other models' values ([#231](https://github.com/AlphaJack/autoport/pull/231))
- Group the menu rows under add-on and replacement headings ([#224](https://github.com/AlphaJack/autoport/pull/224))
- Load lncarloader texture patches ([#225](https://github.com/AlphaJack/autoport/pull/225))
- Merge the rows and stock entries of VISE packages in a pack ([#214](https://github.com/AlphaJack/autoport/pull/214))
- Read PROJECT OASIS independent installs as new cars with no donor ([#194](https://github.com/AlphaJack/autoport/pull/194))
- Clone add-ons' catalogue rows in vise-vfs ([#210](https://github.com/AlphaJack/autoport/pull/210))
- Hold the textures of the game lncarloader models name ([#205](https://github.com/AlphaJack/autoport/pull/205))
- Build vehicle forge packages on their own body ([#204](https://github.com/AlphaJack/autoport/pull/204))
- Set OpenSix lamp moves, size, shift and wheel sizes in the copy's class file ([#207](https://github.com/AlphaJack/autoport/pull/207))
- Read the ranges, whole game files and patches of VISE packages in a pack ([#206](https://github.com/AlphaJack/autoport/pull/206))
- Serve ViceHook packages' loose game files from the package's overrides ([#202](https://github.com/AlphaJack/autoport/pull/202))
- Say what VISE lacks for Valet's item and mod shop parts ([#203](https://github.com/AlphaJack/autoport/pull/203))
- Read the Revuelto C69 update over its C41 package ([#191](https://github.com/AlphaJack/autoport/pull/191))
- Read OpenSix Lite lists of the second form (pack.txt, lines.txt) ([#187](https://github.com/AlphaJack/autoport/pull/187))
- Hand Czft folders' other game files to VISE by name ([#185](https://github.com/AlphaJack/autoport/pull/185))
- Play hazey's own engine sound packs through VISE ([#177](https://github.com/AlphaJack/autoport/pull/177))
- Run packs' own VISE scripts from the package with their sounds and props ([#167](https://github.com/AlphaJack/autoport/pull/167))
- Give Valet cars their own lamp presets ([#144](https://github.com/AlphaJack/autoport/pull/144))
- Put the engine sound hook only on add-ons the merged game_common.dat581.rel misses ([#149](https://github.com/AlphaJack/autoport/pull/149))
- Merge the packs' sound objects and the add-ons' donor engines into one game_common.dat581.rel ([#147](https://github.com/AlphaJack/autoport/pull/147))
- Add Valet's glow points to the car's class item ([#138](https://github.com/AlphaJack/autoport/pull/138))
- Read the Revuelto's prepared audio and raise the fragment store ([#143](https://github.com/AlphaJack/autoport/pull/143))
- Leave out s21 cars' copies of their donor's ray-tracing tree ([#140](https://github.com/AlphaJack/autoport/pull/140))
- Read the V Cars packs' staged gta5cars files ([#131](https://github.com/AlphaJack/autoport/pull/131))
- Apply Valet's dents and kept parts with a package script ([#135](https://github.com/AlphaJack/autoport/pull/135))
- Keep the stock physical block for a raw vicerpf resource of another length ([#134](https://github.com/AlphaJack/autoport/pull/134))
- Log why the language text tables stay whole ([#133](https://github.com/AlphaJack/autoport/pull/133))
- Serve shared tables as vise-vfs byte ranges and merges, not whole game files ([#132](https://github.com/AlphaJack/autoport/pull/132))
- Read ViceHook's mod packages (vicemod.json) ([#125](https://github.com/AlphaJack/autoport/pull/125))
- Take a czft car's class items and a v mod's class ([#117](https://github.com/AlphaJack/autoport/pull/117))
- Load LNcarLoader lncar.json add-ons ([#100](https://github.com/AlphaJack/autoport/pull/100))
- Give s21 cars live dials from their donor's line ([#104](https://github.com/AlphaJack/autoport/pull/104))
- Apply the real vehicles pack car fix's DFX2 edits ([#103](https://github.com/AlphaJack/autoport/pull/103))
- Read Valet's valet.ini for s21 cars ([#102](https://github.com/AlphaJack/autoport/pull/102))
- Load OpenSix .o6mod vehicle packages ([#99](https://github.com/AlphaJack/autoport/pull/99))
- Read zVipeer's and hazey's s21 car keys ([#97](https://github.com/AlphaJack/autoport/pull/97))
- Load loose add-on sets with no catalogue of their own ([#98](https://github.com/AlphaJack/autoport/pull/98))

#### Vise

- Hook the engine sound through vise ([#223](https://github.com/AlphaJack/autoport/pull/223))
- Require VISE 1.3.0 and serve tints through it ([#216](https://github.com/AlphaJack/autoport/pull/216))
- Log through tracing in one row layout and keep the last log as autoport.old.log ([#184](https://github.com/AlphaJack/autoport/pull/184))
- Stamp autoport.log lines with level and time and group repeated ones ([#130](https://github.com/AlphaJack/autoport/pull/130))
- Give add-on cars their donor's engine sound ([#109](https://github.com/AlphaJack/autoport/pull/109))
- Require VISE 1.2.6 ([#208](https://github.com/AlphaJack/autoport/pull/208))
- Tell ViceHook apart and leave its signature patch alone ([#124](https://github.com/AlphaJack/autoport/pull/124))
- Require VISE 1.2.5 and its table merge helper ([#92](https://github.com/AlphaJack/autoport/pull/92))

### Fixed

#### Cli

- Pick the V Cars staged copy as the packs' plugin does ([#198](https://github.com/AlphaJack/autoport/pull/198))
- Drop roadmap labels from the log ([#197](https://github.com/AlphaJack/autoport/pull/197))
- Refuse a V bike over a car donor ([#91](https://github.com/AlphaJack/autoport/pull/91))

#### Core

- Serve a changed entry once, through vise's merge ([#232](https://github.com/AlphaJack/autoport/pull/232))
- Refuse damaged RPF9 tables the fuzz campaign found ([#238](https://github.com/AlphaJack/autoport/pull/238))
- Fix the reader crashes a fuzz campaign found ([#237](https://github.com/AlphaJack/autoport/pull/237))
- Keep sound packs' edits inside the merged audio game file ([#152](https://github.com/AlphaJack/autoport/pull/152))
- Compress with one flate2 backend whatever crate builds the core ([#145](https://github.com/AlphaJack/autoport/pull/145))
- Stage one file per vise-vfs entry and build the register over a pack's ([#118](https://github.com/AlphaJack/autoport/pull/118))
- Turn s21 livery patches with a record part into .dgtex ([#116](https://github.com/AlphaJack/autoport/pull/116))
- Serve OpenSix Lite tables named by key as byte ranges ([#114](https://github.com/AlphaJack/autoport/pull/114))
- Find OpenSix Lite data loose in the cars folder ([#115](https://github.com/AlphaJack/autoport/pull/115))
- Give vicerpf .like resources without an RSC8 head their sizes ([#113](https://github.com/AlphaJack/autoport/pull/113))
- Name each add-on model's donor so its textures load ([#93](https://github.com/AlphaJack/autoport/pull/93))

#### Pengvin

- Describe the menu page as spawning replaced cars too ([#221](https://github.com/AlphaJack/autoport/pull/221))
- Read VISE's mod.toml version with toml_edit ([#181](https://github.com/AlphaJack/autoport/pull/181))

### Optimized

#### Core

- Search bytes with memchr::memmem ([#195](https://github.com/AlphaJack/autoport/pull/195))


## [0.0.2](https://github.com/AlphaJack/autoport/compare/v0.0.1...v0.0.2) - 2026-12-30

### Added

#### Core

- Order packs by name only ([#88](https://github.com/AlphaJack/autoport/pull/88))
- Spawn the replaced stock cars too from Autoport's page ([#87](https://github.com/AlphaJack/autoport/pull/87))
- Put the packs that pass VISE's caps in more packages ([#50](https://github.com/AlphaJack/autoport/pull/50))
- Carry more of a V car's handling values over ([#47](https://github.com/AlphaJack/autoport/pull/47))
- Build the tables and parts a car recipe describes from the game ([#41](https://github.com/AlphaJack/autoport/pull/41))
- Load new cars from the vehicle catalogue their pack ships ([#45](https://github.com/AlphaJack/autoport/pull/45))
- Recognise a VISE that a pack bundles ([#42](https://github.com/AlphaJack/autoport/pull/42))
- Hand the shared tables to vise-vfs as rows and require VISE 1.2.2 ([#36](https://github.com/AlphaJack/autoport/pull/36))

### Fixed

#### Core

- Put the tables in the first package and keep a margin in every package ([#79](https://github.com/AlphaJack/autoport/pull/79))
- Keep records the game's register has no layout for out of the fragment ([#81](https://github.com/AlphaJack/autoport/pull/81))
- Name the private drops in the plan's docs without a link ([#80](https://github.com/AlphaJack/autoport/pull/80))
- Leave out only the car two packs both replace ([#75](https://github.com/AlphaJack/autoport/pull/75))
- Clone a donor with several groups from its whole family ([#73](https://github.com/AlphaJack/autoport/pull/73))
- Split a pack's replacement models over packages model by model ([#74](https://github.com/AlphaJack/autoport/pull/74))
- Stage s21 add-ons whose rows the shared tables hold ([#59](https://github.com/AlphaJack/autoport/pull/59))
- Take add-on names that start with a digit ([#61](https://github.com/AlphaJack/autoport/pull/61))
- Hand the multivia recipe the game's part models without a loose header ([#62](https://github.com/AlphaJack/autoport/pull/62))
- Split a pack of add-on cars over packages car by car ([#60](https://github.com/AlphaJack/autoport/pull/60))
- Build Multivia 2.0.0 with the game's part models its recipe names ([#49](https://github.com/AlphaJack/autoport/pull/49))
- Count a new car's tuning parts as its parts, not as cars ([#48](https://github.com/AlphaJack/autoport/pull/48))
- Clear the add-on page an earlier start left in VISE Menu ([#30](https://github.com/AlphaJack/autoport/pull/30))

#### Pengvin

- Leave the signature check to the mod that staged it first ([#55](https://github.com/AlphaJack/autoport/pull/55))

