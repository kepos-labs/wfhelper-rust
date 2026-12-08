# Object names and image references

`projection.tsv` contains four columns keyed by the exact game identifier. It is generated from [Public Export Plus 0.6.8](https://www.npmjs.com/package/warframe-public-export-plus/v/0.6.8) and [WFCD Items 1.1276.6](https://www.npmjs.com/package/@wfcd/items/v/1.1276.6), the versions pinned by WFHelper 2.1.1. The source packages derive their item data from Warframe. Image references point to public Browse.wf and WFCD assets. The game art belongs to Digital Extremes.

Run `node generate.mjs <unpacked PEP package directory> <unpacked WFCD package directory>` from this folder to regenerate the projection. Each argument must be a package root that contains `package.json`.

The app loads no image data with the index. It uses image references for visible inventory and foundry entries, with the WFCD image as a fallback.

`descriptions.tsv` supplies item descriptions for detail dialogs. It uses the same pinned packages and is indexed when a detail first requests a description.

`mastery-incarnons.tsv` comes from the same generator and package versions. Its exact weapon, adapter and recipe identifiers let Mastery resolve Incarnon ownership, evolutions and native blueprints even when public feeds are unavailable. The Circuit rotation still requires a current world-state response.

`prime-sets.json` lists Prime equipment sets whose parts can be matched to the published WFCD component table. The Public Export Plus recipe link resolves crafted Warframe components back to their tradable blueprints. Ordinary resources used for fabrication do not form part of a trade set. Regenerate with `node generate-sets.mjs <unpacked WFCD package directory> <unpacked PEP package directory>`.

`mastery-sets.json` adds non-Prime sets with verified tradeable parts from the same package pair and the explicit exceptions from WFHelper 2.1.1’s `src/lib/inventory/fullSetOverrides.ts`. The generator emits both files from those inputs. The Mastery collection also uses a separate count for unranked, unlevelled equipment components.

`mastery-direct-trades.tsv` comes from the same generator. It lists exact WFCD equipment identifiers marked as tradeable with no component list or known set definition. Warframe Market quotes still require an exact item identifier in the public market catalogue.

`mastery-market-blueprints.tsv` uses the pinned Public Export Plus sale metadata and exact blueprint-product IDs. Mastery suggests the in-game credit purchase when the remaining recipe ingredients are available. The listed credits cover the blueprint.

`mastery-dojo-research.tsv` joins research blueprints from the pinned Public Export Plus Dojo export to exact equipment products. The replication prices describe the catalogued recipe. Actual research availability depends on the player's clan.

`mastery-equipment-status.tsv` records Prime status, vault status and mastery rank requirements by exact item ID from pinned WFCD Items. It also records rank caps from Public Export Plus and affinity rates for recognized equipment categories. Missing fields remain unknown. Vault status reflects that catalogue version rather than the live Prime Resurgence rotation.

`mastery-categories.tsv` maps exact equipment IDs to display categories using the pinned WFCD collection. It classifies weapons with no category in their path or no current inventory instance.

The mastery ID list includes the explicitly masterable entries from WFCD’s separate `SentinelWeapons.json` catalogue. These weapons use the weapon affinity rate even when their paths contain a companion family name.

`mastery-component-counts.json` supplies built-component identifiers and quantities for mastery equipment outside the set catalogues. The generator uses WFCD component rows and resolves any recipe aliases to exact Public Export Plus products. Raw resources and parent blueprints are excluded from the built count.

`mastery-card-components.json` records the first eight component references for each Mastery card, in WFCD order, with duplicate ingredients merged. It includes resources and parent blueprints for the component dialog. The pinned Public Export Plus recipe links distinguish a built part from its held blueprint and from a pending build. These card references leave the built-count calculation separate.

`foundry-categories.tsv` maps exact recipe and product identifiers to Foundry categories. It uses pinned WFCD item categories, Public Export Plus product types and WFCD component links. A component inherits from its equipment when the source identifies a single category, and modular and companion parts use the identifier families in WFHelper 2.1.1. Unresolved recipes appear under **Divers ou non classés**. Regenerate with `node generate-foundry-categories.mjs <unpacked WFCD package directory> <unpacked PEP package directory>`.
