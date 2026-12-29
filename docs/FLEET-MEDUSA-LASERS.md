# Fleet Medusa laser fitting and controls

The Fleet Medusa has four laser mounts. The default XYZZY maximum outfit fits an Alien Laser to each one. The earlier Fleet issue uses Naval Lasers. The Peregrine has one front laser mount.

## Fit a laser

At a station, open **5 Equipment** and choose **Front laser**, **Port laser**, **Starboard laser** or **Aft laser**. The selected mount shows its installed laser. Use the ship-system list or **Left/Right** to change mounts. Choose a compatible offer or an owned laser with **Up/Down**. The screen separates **Buy & fit**, **Fit**, and **Store**. **Enter** opens the selected item's review with its mount and cost. Confirm to make the change. The displaced gun goes into storage with its original identity and purchase record. Other mounts keep their fits.

After confirming **U Store**, **Y Fit** can open a new review for the same gun and mount even if the Equipment screen has not yet redrawn. Confirm again once the new review is visible. To move an installed gun to another mount, store it first, then fit it from the destination mount. An empty mount cannot fire. Ordinary purchases use the station’s technology level, the listed price, available credits and ownership limits. Issued Alien and Naval Lasers can be stored and fitted again. [Laser classes, prices and firing intervals](FAST-LASERS.md#original-profiles-and-paid-custody)

## Fire the selected mount

Select **0** for front, **1** for aft, **2** for port or **3** for starboard. Hold **Space** to fire along the selected view or use the selected work tool. Press **W** to select weapon use before firing a fitted front Mining Laser in combat. Release **Space** before firing again after switching modes. The installed class determines damage and the interval between shots. All four mounts draw from the same energy supply and share heat and cooldown. Switching views during cooldown keeps the remaining delay.

The Mining Laser can fire from a combat mount. Asteroid extraction uses the front tool. **Continue** restores the fitted and stored items. The maximum outfit refits Alien Lasers and stores the guns they replace.

The frozen hull design names the mounts, and the original maximum outfit grants a Naval Laser at each supported mount. The original mount enumeration supplies their names. [SH171 design](https://github.com/stephenlclarke/l337/blob/a11fe16924d87d06021816f9037952afcbac08db/docs/fleet-design-v2/ships/SH171.toml) · [Original outfit grant](https://github.com/stephenlclarke/l337/blob/a11fe16924d87d06021816f9037952afcbac08db/Sources/L337Core/EquipmentMutations.swift#L76) · [Original mounts](https://github.com/stephenlclarke/l337/blob/a11fe16924d87d06021816f9037952afcbac08db/Sources/L337Core/LaserSpecification.swift#L38)
