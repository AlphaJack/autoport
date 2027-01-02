![Autoport](assets/banner.webp)

# Autoport

[![libertycity.net](https://img.shields.io/badge/libertycity.net-Autoport-00e5ff?style=for-the-badge&labelColor=0d0d0d)](https://libertycity.net/files/file252025.html)
[![gta6-mods.fr](https://img.shields.io/badge/gta6--mods.fr-Autoport-ff00ff?style=for-the-badge&labelColor=0d0d0d)](https://gta6-mods.fr/en/autoport/)
[![minimum VISE](https://img.shields.io/badge/minimum%20VISE-1.3.0-ffd400?style=for-the-badge&labelColor=0d0d0d)](https://github.com/letilav0/VISE/releases)
[![supported formats](https://img.shields.io/badge/supported%20formats-32-39ff14?style=for-the-badge&labelColor=0d0d0d)](FORMATS.md)

Autoport is the ultimate vehicles mod loader for [VISE](https://github.com/letilav0/VISE) and [PengVIn](https://radicle.network/nodes/iris.radicle.network/rad%3Az2K8fticzSEZb5PF9YDFk2GHY3V3b): just drop a car mod zip archive into a `cars/` folder and start your game.

**No need to unpack mods or run fragile install scripts that alter your game files!**

Autoport reads the format of your car packs, checks them against your game's own files, and loads them without changing those game files.
It supports both replacement and add-on vehicles, and manages conflicting mods through priority order.

## Install

Example: [BMW M4 Competition (replaces Cypher)](https://gta6-mods.fr/bmw-m4-competition-%e0%b9%81%e0%b8%97%e0%b8%99-cypher-v1-0/).
Its page tells you to extract the zip and run `1-Install.cmd`, which writes into the game's files.

With Autoport you skip all of that!

Packs load in alphabetical order of their names and the first wins; remove a pack from `cars/` to turn it off.

### Windows (VISE script)

1. Install the latest [VISE](https://github.com/letilav0/VISE) according to your launcher guide.
2. Extract the Autoport zip into the same folder: `plugins\autoport.asi` goes next to other VISE's `.asi` plugins, e.g. `tequila-win64\native\plugins\` with Tequila.
3. Put car archives or folders in `<runner>\autoport\cars\`, e.g. `tequila-win64\native\autoport\cars\` with Tequila.
4. Start the game.

Logs: `<runner>\autoport\autoport.log`

### Linux (PengVIn mod)

1. Enable the Autoport mod from the PengVIn launcher.
2. Put car archives or folders in `.pengvin/data/autoport/cars/`.
3. Start the game.

Logs: `.pengvin/data/autoport/autoport.log`

## Uninstall

1. Remove the `autoport.asi` plugin or Autoport mod from PengVIn.
2. Remove the generated `packages/autoport/` folder, and `packages/autoport-2/` and on if present. It's safe because Autoport can regenerate them.
3. Remove `autoport/cars/` if you also want your car mods gone.
4. Start the game: the cars are stock again.

Removing only Autoport's `.asi` plugin or PengVIn mod is not enough: VISE still loads the folders that Autoport generated.

If you re-install Autoport, it will regenerate the `packages/autoport/` folder and the others.

## Contributing

Problem with a car mod or want to improve the project? See [CONTRIBUTING.md](CONTRIBUTING.md).

## Modding

Making a vehicle mod? See [MODDING.md](MODDING.md).

## Supported formats

Interested in which mod formats are currently supported? See [FORMATS.md](FORMATS.md).

## License

Autoport is licensed under [GPL-3.0-only](LICENSE).  
Third-party code and its licences: [THIRD-PARTY.txt](THIRD-PARTY.txt).
