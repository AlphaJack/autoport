# Modding guide

Making a car for VI? Ship it as a [VISE package](https://github.com/letilav0/VISE/blob/main/docs/modding-guide.md)
(`packages/<id>/` with its `vise.mod.json`), which players just drop in, with nothing to install or run:

- to replace a stock car, its models in `stream/` under the stock car's names;
- to add a new car, its models in `stream/` and its rows as VISE 1.3.0 builds them from a stock car
  ([`tables/tables.json`](https://github.com/letilav0/VISE/blob/main/plugins/vise-vfs/README.md#shared-tables-packagesidtables)
  with `clone`, [`entries/entries.json`](https://github.com/letilav0/VISE/blob/main/plugins/vise-vfs/README.md#stock-entries-under-new-keys-packagesidentries)).

It loads with VISE 1.3.0 or later alone, and in Autoport on Windows and Linux. Put one car in each zip,
with a `README.txt` saying what it replaces or adds, its spawn name, credits and licence.

## Convert a V car

Autoport can turn a V car into such a package. You need:

- a V car mod, e.g. [Audi RS6 Avant GT 2024](https://www.gta5-mods.com/vehicles/audi-rs6-avant-gt-2024) from
  gta5-mods.com: you'll use its `dlc.rpf`;
- your VI game folder, the one with `game_scarlett_master.exe`;
- `autoport` (`autoport.exe` on Windows) from the `autoport-cli` release zip.

Pick a stock car of similar size to build on: `autoport convert --help` lists them. `--model` is the car's
spawn name, given on its page.

A V bike goes only over a stock bike, and a car only over a car: Autoport tells a bike by its
`vehicles.meta` (`VEHICLE_TYPE_BIKE`), else by its skeleton (handlebars, no right-hand wheels), and
refuses the other kind of donor. No stock bike is in the donors list yet: their wheel places, size and
wheel radius are not published anywhere, and are to be read from the game. Until then a bike is refused.

To replace a stock VI car (here the `schafter3` sedan):

```
autoport convert --source-file GTAVLegacy\dlcpacks\rs6avantgt\dlc.rpf --model rs6avantgt --donor schafter3 --game-folder "D:\Games\VI" --output-folder audi-rs6
```

To add it as a new car (here `rs6avant`, built on `schafter3`):

```
autoport convert --source-file GTAVLegacy\dlcpacks\rs6avantgt\dlc.rpf --model rs6avantgt --donor schafter3 --game-folder "D:\Games\VI" --output-folder audi-rs6 --type addon --name rs6avant
```

The add-on's name is `--model` unless you pass `--name`: it takes small letters, digits and `_`, and can't be
longer than the donor's (`rs6avantgt` is one letter too long for `schafter3`). Either way, Autoport prints
what it converted and what it left out.

`--output-folder` is the package: its folder name is the package id (letters, digits, `.`, `_`, `-`).
An add-on's package holds:

```
audi-rs6/vise.mod.json
audi-rs6/stream/rs6avant.zft, rs6avant_hi.zft, ...   the models, each with a .like naming the donor's
audi-rs6/tables/tables.json                          the car's name and its rows cloned from the donor's
audi-rs6/entries/entries.json                        the donor's sheets under the car's names, with diffs
```

The paint colours it takes from the donor need `allow_unsigned_archives = 1` in VISE's `vise-vfs.ini`
(VISE rebuilds `common.rpf` for them). `--type s21-addon` writes the add-on as an
[s21carloader](https://github.com/Parricidium/s21carloader) car instead (`mods/<name>/` and its
`mods/<name>.dll`).

## Test it

Add your `README.txt` to `audi-rs6`, then either:

- put the folder in VISE's `packages` folder (`packages/audi-rs6/`) and start the game: this is how
  players with VISE alone get it;
- or put it in Autoport's `cars` folder as the [README](README.md#install) shows, and start the game.

## Share it

Zip the folder `audi-rs6` (the zip holds `audi-rs6/vise.mod.json`) and upload it to [gta6-mods.fr](https://gta6-mods.fr/en/put-a-mod-online/) or to
[libertycity.net](https://libertycity.net/files/gta-6/vehicles/cars/). Ask the original author first: many V car
mods don't allow re-uploads.
