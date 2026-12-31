![Autoport](assets/banner.webp)

# Autoport

[![libertycity.net](https://img.shields.io/badge/libertycity.net-Autoport-00e5ff?style=for-the-badge&labelColor=0d0d0d)](https://libertycity.net/files/file252025.html)
[![gta6-mods.fr](https://img.shields.io/badge/gta6--mods.fr-Autoport-ff00ff?style=for-the-badge&labelColor=0d0d0d)](https://gta6-mods.fr/en/autoport/)
[![supported formats](https://img.shields.io/badge/supported%20formats-25-39ff14?style=for-the-badge&labelColor=0d0d0d)](FORMATS.md)

Autoport is the ultimate vehicles mod loader for [VISE](https://github.com/letilav0/VISE) and [PengVIn](https://radicle.network/nodes/iris.radicle.network/rad%3Az2K8fticzSEZb5PF9YDFk2GHY3V3b): just drop a car mod zip archive into a `cars/` folder and start your game.

**No need to unpack mods or run fragile install scripts that alter your game files!**

Autoport reads the format of your car packs, checks them against your game's own files, and loads them without changing those game files.
It supports both replacement and add-on vehicles, and manages conflicting mods through priority order.

## Install

Example: [BMW M4 Competition (replaces Cypher)](https://gta6-mods.fr/bmw-m4-competition-%e0%b9%81%e0%b8%97%e0%b8%99-cypher-v1-0/).
Its page tells you to extract the zip and run `1-Install.cmd`, which writes into the game's files.

With Autoport you skip all of that!

Packs load in alphabetical order of their names and the first wins; remove a pack from `cars/` to turn it off.

### Windows (VISE)

1. Install the latest [VISE](https://github.com/letilav0/VISE) according to your launcher guide.
2. Extract the Autoport zip into VISE's folder, the one with `vise_core.dll`: `plugins\autoport.asi` goes next to VISE's `.asi` plugins.
3. Put car archives or folders, still zipped, in `autoport\cars\` in that folder.
4. Start the game.

| Launcher | VISE's folder |
|---|---|
| Tequila | `tequila-win64\native\` |
| Vodka Continued | the folder with `vodka-continued.exe` |
| VODKA | the folder with `vodka.exe` |
| Other runners | the folder with the runner's `.exe` and VISE's `vise_core.dll` |

If no car loads, Autoport's page in VISE Menu says so, and `autoport\autoport.log` says why each pack loaded or not.


### Linux (PengVIn)

1. Enable the Autoport mod from the PengVIn launcher.
2. Put car archives or folders in `.pengvin/data/autoport/cars/`.
3. Start the game.

Logs: `.pengvin/data/autoport/autoport.log`

## Disable

1. Turn off the `autoport.asi` plugin or Autoport mod from PengVIn.
2. Remove the generated `packages/autoport/` folder, and `packages/autoport-2/` and on if present. It's safe because Autoport can regenerate them.
3. Start the game: the cars are stock again.

Turning off only Autoport's `.asi` plugin or PengVIn mod is not enough: VISE still loads the folders that Autoport generated.

If you re-enable Autoport, it will regenerate the `packages/autoport/` folder and the others.

## Uninstall

1. Remove the `autoport.asi` plugin or Autoport mod from PengVIn.
2. Remove the generated `packages/autoport/` folder, and `packages/autoport-2/` and on if present.
3. Remove `autoport/cars/` if you also want your car mods gone.
4. Start the game: the cars are stock again.

## Contributing

Problem with the loader or want to improve it? See [CONTRIBUTING.md](CONTRIBUTING.md).

## Modding guide

Making a vehicle mod? See [MODDING.md](MODDING.md).

## Supported formats

Interested in which mod formats are currently supported? See [FORMATS.md](FORMATS.md).

## License

Autoport is licensed under [GPL-3.0-only](LICENSE).  
Third-party code and its licences: [THIRD-PARTY.txt](THIRD-PARTY.txt).
