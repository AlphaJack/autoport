# Modding guide

Making a car for VI? Ship it in a format players can just drop in, with nothing to install or run:

- to replace a stock car, a [VISE package](https://github.com/letilav0/VISE/blob/main/docs/launcher-integration.md);
- to add a new car, an [s21carloader](https://github.com/Parricidium/s21carloader) car.

Both load in Autoport on Windows and Linux, and with VISE or s21carloader alone. Put one car in each zip,
with a `README.txt` saying what it replaces or adds, its spawn name, credits and licence.

## Convert a V car

Autoport can turn a V car into either format. You need:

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

## Test it

Add your `README.txt` to `audi-rs6`, then put the folder in Autoport's `cars` folder as the
[README](README.md#install) shows, and start the game.

## Share it

Zip `audi-rs6` and upload it to [gta6-mods.fr](https://gta6-mods.fr/en/put-a-mod-online/) or to
[libertycity.net](https://libertycity.net/files/gta-6/vehicles/cars/). Ask the original author first: many V car
mods don't allow re-uploads.
