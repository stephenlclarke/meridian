# Meridian

<!-- markdownlint-disable MD033 -->

<p>
  <img align="left" hspace="20" src="crates/meridian-desktop/assets/branding/meridian.png" width="200" alt="Meridian icon showing the SH171 Medusa spacecraft" />
  <a href="https://github.com/stephenlclarke/meridian/actions/workflows/ci.yml?query=branch%3Amain"><img alt="CI" src="https://github.com/stephenlclarke/meridian/actions/workflows/ci.yml/badge.svg?branch=main" /></a>
  <a href="https://github.com/stephenlclarke/meridian/releases"><img alt="Download Meridian" src="https://img.shields.io/badge/download-Meridian-blue" /></a>
  <a href="docs/PREVIEW-RELEASES.md"><img alt="macOS ARM64" src="https://img.shields.io/badge/apple-macOS%20ARM64-lightgrey?logo=apple&amp;logoColor=white" /></a>
  <a href="docs/PREVIEW-RELEASES.md"><img alt="Windows x86-64" src="https://img.shields.io/badge/windows-x86--64-lightgrey?logo=data%3Aimage%2Fsvg%2Bxml%3Bbase64%2CPHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAxOSAxOSI%2BPHBhdGggZmlsbD0id2hpdGUiIGQ9Ik0wIDBoOXY5SDB6bTEwIDBoOXY5aC05ek0wIDEwaDl2OUgwem0xMCAwaDl2OWgtOXoiLz48L3N2Zz4%3D" /></a>
  <a href="docs/DEVELOPMENT.md"><img alt="Linux source build" src="https://img.shields.io/badge/linux-source%20build-lightgrey?logo=linux" /></a>
  <a href="LICENSE"><img alt="Source-visible licence" src="https://img.shields.io/badge/licence-source--visible-blue" /></a>
</p>

<p>
  <a href="https://sonarcloud.io/summary/new_code?id=stephenlclarke_Meridian"><img alt="Quality Gate" src="https://sonarcloud.io/api/project_badges/measure?project=stephenlclarke_Meridian&amp;metric=alert_status" /></a>
  <a href="https://sonarcloud.io/summary/new_code?id=stephenlclarke_Meridian"><img alt="Coverage" src="https://sonarcloud.io/api/project_badges/measure?project=stephenlclarke_Meridian&amp;metric=coverage" /></a>
  <a href="https://sonarcloud.io/summary/new_code?id=stephenlclarke_Meridian"><img alt="Bugs" src="https://sonarcloud.io/api/project_badges/measure?project=stephenlclarke_Meridian&amp;metric=bugs" /></a>
  <a href="https://sonarcloud.io/summary/new_code?id=stephenlclarke_Meridian"><img alt="Code Smells" src="https://sonarcloud.io/api/project_badges/measure?project=stephenlclarke_Meridian&amp;metric=code_smells" /></a>
  <a href="https://sonarcloud.io/summary/new_code?id=stephenlclarke_Meridian"><img alt="Security Rating" src="https://sonarcloud.io/api/project_badges/measure?project=stephenlclarke_Meridian&amp;metric=security_rating" /></a>
  <a href="https://sonarcloud.io/summary/new_code?id=stephenlclarke_Meridian"><img alt="Maintainability Rating" src="https://sonarcloud.io/api/project_badges/measure?project=stephenlclarke_Meridian&amp;metric=sqale_rating" /></a>
  <a href="https://sonarcloud.io/summary/new_code?id=stephenlclarke_Meridian"><img alt="Duplicated Lines" src="https://sonarcloud.io/api/project_badges/measure?project=stephenlclarke_Meridian&amp;metric=duplicated_lines_density" /></a>
  <a href="https://sonarcloud.io/summary/new_code?id=stephenlclarke_Meridian"><img alt="Lines of Code" src="https://sonarcloud.io/api/project_badges/measure?project=stephenlclarke_Meridian&amp;metric=ncloc" /></a>
  <a href="https://sonarcloud.io/summary/new_code?id=stephenlclarke_Meridian"><img alt="Reliability Rating" src="https://sonarcloud.io/api/project_badges/measure?project=stephenlclarke_Meridian&amp;metric=reliability_rating" /></a>
  <a href="https://sonarcloud.io/summary/new_code?id=stephenlclarke_Meridian"><img alt="Vulnerabilities" src="https://sonarcloud.io/api/project_badges/measure?project=stephenlclarke_Meridian&amp;metric=vulnerabilities" /></a>
  <a href="https://sonarcloud.io/summary/new_code?id=stephenlclarke_Meridian"><img alt="Technical Debt" src="https://sonarcloud.io/api/project_badges/measure?project=stephenlclarke_Meridian&amp;metric=sqale_index" /></a>
</p>

<p>
  <img alt="Repo Visitors" src="https://visitor-badge.laobi.icu/badge?page_id=stephenlclarke.meridian" />
</p>
<br clear="left" />

<!-- markdownlint-enable MD033 -->

Meridian is a Rust reimplementation of the original L337 project, with direct wgpu graphics, one authoritative World and traceable original content. New code is [proprietary/source-visible](https://github.com/stephenlclarke/meridian/blob/HEAD/LICENSE); imported original content retains its own notices. Original Elite/Oolite assets are excluded.

## Download

[Download Meridian for Apple silicon or Windows x64](https://github.com/stephenlclarke/meridian/releases). Extract the full archive and open **Meridian Fleet** on macOS or **Launch Meridian.cmd** on Windows.

Fleet and the standalone Medusa require macOS 14 or later on Apple silicon. The standalone Medusa uses its own save. Hull Studio requires macOS 27 or later. On Windows, the unsigned package requires the Microsoft Visual C++ x64 Redistributable.

Fleet and Medusa reached graphics initialisation during Windows qualification. Interactive gameplay and Showroom rendering remain unverified. [Download qualification](docs/PREVIEW-RELEASES.md#fleet-medusa-and-hull-studio)

## Play

Open the [Unwritten Route clue journal](integration/unwritten-route/README.md) with **Shift+J** to see the source clues your commander has earned.

After the eighth original freight tonne reaches the Renas crew, press **I** at Renas main orbital. If the training berth can offer your first Flight and Reception clue, **R** shows the terms. **Enter** accepts and **B** closes the review. Complete the local flight and confirm the debrief with **Shift+1**, then **Enter**, to earn the training clue. [Flight and Reception](docs/FLIGHT-RECEPTION.md)

After an ordinary commodity sale, Commander Details shows the [Hollow Manifest trade lead](docs/meridian/missions/HOLLOW-MANIFEST.md). The Narargan commission requires cross-galaxy travel.

The current desktop source opens **Commander details** on startup. An empty slot starts a new commander at Avenor. A saved slot shows the commander at the last saved location. Press **L** to launch from a station or **Enter** to resume a saved flight. Station services use **1–5** at a valid berth, and **0** returns to Commander details when docked. Use **H** or **?** for the current controls.

H or ? opens a dismissible help popup for the current screen, including station details and transaction reviews. Every station popup lists 1 Galaxy, 2 System, 3 Showroom, 4 Market, 5 Equipment, Tab/Shift+Tab and Escape/back. Escape, H or ? closes help and retains the screen, selection, search and review. Help pauses the game. During galaxy text search, H remains a typed letter and ? opens help.

Press **3** at a berth to inspect the nine starting designs. Saved mission acceptances expand the [Showroom fleet](docs/FLEET-PROGRESSION.md). If you attack a station or a trader, [station police](docs/NPC-TRAFFIC.md#station-defence) launch in pairs and fire on each clear pass.

### Controls

These controls describe the current source build. In a downloaded preview, press **H** or **?** to see the controls available in that build.

#### Help and saves

One [commander save](docs/WORLD-SAVE-CONTINUE.md) keeps your ship, credits, cargo and mission progress together. Each mission and the combat history have separate storage allowances. Before v1.0.0, a new build may require a fresh commander.

| Key | Action |
| --- | --- |
| `H` or `?` | Open or close help for the current screen. |
| `P` in flight | Pause or resume. |
| `Ctrl+S` / `Ctrl+R` | Save / reload the current save. |
| `Ctrl+Enter` | Toggle fullscreen. |
| `Ctrl+Shift+M` | Toggle sound for this session. |
| `Esc` with a commander | Go back in screens and overlays. From the cockpit or Commander Details, open **Save and quit?**. |
| `Return` / `Esc` at the quit prompt | Save and quit / return to the previous screen. A save failure keeps the app open. |
| `Q` at the quit prompt after destruction | Quit and keep the previous save. |
| Close window | Save and exit. A save failure keeps the app open. |

#### At a station

| Key | Action |
| --- | --- |
| `0` | Open Commander Details. |
| `1`, `2`, `3`, `4`, `5` | Open Galaxy, System, Showroom, Market or Equipment, in that order. |
| `P` on Galaxy | Show or hide the trade profit scan. |
| `Tab` / `Shift+Tab` | Move to the next / previous station screen. |
| `R` on Galaxy or System | Review a route. |
| `Enter` / `B` | Confirm / go back. |
| `D` during a route review | Show the trade estimate for each leg. |
| `F` in Market | Buy fuel. |
| `↑` and `↓` in Market | Select a commodity. |
| `←` and `→` in Market | Change the quantity by one. Hold `Shift` to change it by ten. |
| `G` / `Shift+G` in Market | Review a purchase / review a sale. |
| `←` / `→` in Equipment | Choose a ship system or mount. Use `↑` / `↓` to choose an item. |
| `Enter` in Equipment | Review the selected buy, fit, or store action. Press `Enter` again to confirm. |
| `G` / `Y` / `U` in Equipment | Review buy and fit / fit from storage / remove and store. |
| `O` in Equipment | Open options for the selected item. |
| `Ctrl+Shift+X` | Open the [XYZZY testing menu](docs/XYZZY.md). The default issues or refits a maximum-equipped Medusa. |

#### In flight

| Key | Action |
| --- | --- |
| `L` at a berth | Launch. |
| `,` / `.` | Increase / decrease thrust. |
| `↑` / `↓` | Pitch up / down. |
| `←` / `→` | Roll left / right. |
| `A` / `D` | Yaw. |
| `/` | Brake. |
| `0`, `1`, `2`, `3` | Look front, rear, left or right, in that order. |
| `N` | Start or cancel docking with a fitted navigation computer. |
| `R` | Open routes on the fitted navigation computer. Use the arrow keys to select and `Enter` to save. |
| `J` | Jump to the selected system. Without a destination, jump 3 km straight ahead when clear of mass lock and obstacles. |
| `Tab` | Cycle contacts by distance, then clear the target. |
| `F` | Cycle full assistance, face the target only, and manual targeting. |
| `Shift+I` / `Y` | Read target details / read the fitted energy system. |
| `Shift+M` / `Shift+V` | Cycle rocks and ore / cycle salvage wrecks. Fit the matching targeting module and a targeting core. |
| Hold `Space` | Fire the fitted laser or use the selected work tool. |
| `W` | Switch between tool and weapon use. |
| `T` | Lock the marked ship or first available contact, then arm, then safe and move to the next contact. |
| `=` / `-` | Launch one missile / safe and unlock. |
| Hold `E` | Charge the fitted EMP. Release early to cancel. |

#### Missions and training

| Key | Action |
| --- | --- |
| `F5` | Open the [mission manager](docs/MISSION-MANAGER.md) from Commander Details or in flight. Left and Right filter the list. Up and Down select a mission. Press `T` to track it, `Enter` to open its desk or `Esc` to return. |
| `F6` | Open [Expeditions](docs/EXPEDITIONS.md) for galactic travel and C02 to C07. Select with the arrows and confirm with `Enter`. |
| `Shift+J` | Open the Unwritten Route clue journal. |
| `W` in Commander Details | Review the [Wayfarer Exchange](docs/WAYFARER-INDUCTION-PORTS.md) at the current berth. Use Left or Right to choose a charter and `Enter` to confirm. |
| `V` in Commander Details | Review [The Glass Meridian](docs/GLASS-MERIDIAN.md) with Venn at Avenor or Sorel at Enmadan. Use `Enter` to confirm. |
| `I` / `V` / `X` | Open mission details / review all remaining freight / review abandonment. At Renas, use `T` then `R` for one tonne. `Enter` confirms and saves the transfer. |
| `Shift+1` / `Shift+2` / `C` | Review Flight and Reception consent or debrief / review cancellation / open lesson details. |
| `Shift+3` / `Shift+4` / `Shift+5` | Review fresh consent / reception / attempt closure. |
| `Shift+6` / `Shift+7` / `Shift+8` | Review [Defensive Flight](docs/DEFENSIVE-FLIGHT.md) consent or debrief / review closure / show course instruments. |
| `R` in Commander Details at Cedamar | Review the 500 CR relief contribution. `Enter` donates, `X` declines for this hour and `B` goes back. |

The [station trade estimate details](integration/followup-trade-detail/README.md) show the current finite commodity allocation behind the chart scan and route estimates. They do not purchase, sell or install a route.

At Avenor, Renas or Lareria, open the galaxy chart with **1**, highlight a reachable market and press **7** to choose the [Navigation and Trade lesson](docs/NAVIGATION-TRADE.md) destination. In the market, **7** selects the goods. **R** from the lesson reviews consent, then the one-tonne plan. Sell the original tonne at the chosen berth and return to the issuer for the debrief. A trading loss still qualifies for the first clue.

The [atomic market quantity controls](integration/followup-bulk-market/README.md) review and settle all requested native units together or refuse the entire purchase or sale. They retain the existing per-unit receipts and save format.

The freight journey requires eight identified one-tonne deliveries and awards 730 CR plus the trusted clue once. Markets use finite stock and the same account as mission and equipment transactions. Invalid saves refuse without migration, repair or fallback.

At a main orbital, press **5** and select **G01 sealed dispatch board** to collect a one-tonne record. Fly the quoted route and hand it to the destination receiving officer for the displayed fee and the first dispatch clue. [Sealed Dispatch controls](docs/SEALED-DISPATCH.md)

Press **5** for the **G03 TOREN bonded freight** board. Carry three original Machinery tonnes to the quoted workshop. The third receipt pays the fee and returns the 75 CR bond. [Bonded Freight controls](docs/BONDED-FREIGHT.md)
