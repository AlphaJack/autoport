# Changelog

## [0.0.3](https://github.com/AlphaJack/autoport/compare/v0.0.2...v0.0.3) - 2026-12-31

### Added

#### Core

- Load LNcarLoader lncar.json add-ons ([#100](https://github.com/AlphaJack/autoport/pull/100))
- Give s21 cars live dials from their donor's line ([#104](https://github.com/AlphaJack/autoport/pull/104))
- Apply the real vehicles pack car fix's DFX2 edits ([#103](https://github.com/AlphaJack/autoport/pull/103))
- Read Valet's valet.ini for s21 cars ([#102](https://github.com/AlphaJack/autoport/pull/102))
- Load OpenSix .o6mod vehicle packages ([#99](https://github.com/AlphaJack/autoport/pull/99))
- Read zVipeer's and hazey's s21 car keys ([#97](https://github.com/AlphaJack/autoport/pull/97))
- Load loose add-on sets with no catalogue of their own ([#98](https://github.com/AlphaJack/autoport/pull/98))

#### Vise

- Give add-on cars their donor's engine sound ([#109](https://github.com/AlphaJack/autoport/pull/109))
- Require VISE 1.2.5 and its table merge helper ([#92](https://github.com/AlphaJack/autoport/pull/92))

### Fixed

#### Cli

- Refuse a V bike over a car donor ([#91](https://github.com/AlphaJack/autoport/pull/91))

#### Core

- Name each add-on model's donor so its textures load ([#93](https://github.com/AlphaJack/autoport/pull/93))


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

