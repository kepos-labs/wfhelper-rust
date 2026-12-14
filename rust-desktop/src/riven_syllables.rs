// warframe-public-export-plus 0.6.8, ExportUpgrades + dict.en, Randomized mods.
// Prefix, suffix and base values for breaking ties offline only. A zero marks
// an absent entry. Kitgun and Zaw share the pistol and melee tables.
#[rustfmt::skip]
pub(super) fn lookup(tag: &str) -> Option<(&'static str, &'static str, [f64; 5])> {
    Some(match tag {
        //                                      rifle, shotgun, pistol, melee, archgun
        "ComboDurationMod" => ("tempi", "nem", [0.0, 0.0, 0.0, 0.09, 0.0]),
        "SlideAttackCritChanceMod" => ("pleci", "nent", [0.0, 0.0, 0.0, 0.013334, 0.0]),
        "WeaponAmmoMaxMod" => ("ampi", "bin", [0.00555, 0.01, 0.01, 0.0, 0.0111]),
        "WeaponArmorPiercingDamageMod" => ("insi", "cak", [0.01333, 0.01333, 0.01333, 0.0133, 0.01]),
        "WeaponClipMaxMod" => ("arma", "tin", [0.005555, 0.005555, 0.005555, 0.0, 0.0067]),
        "WeaponCritChanceMod" => ("crita", "cron", [0.016666, 0.01, 0.016666, 0.02, 0.0111]),
        "WeaponCritDamageMod" => ("acri", "tis", [0.013333, 0.01, 0.01, 0.01, 0.0089]),
        "WeaponDamageAmountMod" => ("visi", "ata", [0.018333, 0.0183, 0.0244, 0.0, 0.0111]),
        "WeaponElectricityDamageMod" => ("vexi", "tio", [0.01, 0.01, 0.01, 0.01, 0.0133]),
        "WeaponFactionDamageCorpus" => ("manti", "tron", [0.005, 0.005, 0.005, 0.0, 0.005]),
        "WeaponFactionDamageGrineer" => ("argi", "con", [0.005, 0.005, 0.005, 0.0, 0.005]),
        "WeaponFactionDamageInfested" => ("pura", "ada", [0.005, 0.005, 0.005, 0.0, 0.0]),
        "WeaponFireDamageMod" => ("igni", "pha", [0.01, 0.01, 0.01, 0.01, 0.0133]),
        "WeaponFireIterationsMod" => ("sati", "can", [0.01, 0.0133, 0.0133, 0.0, 0.0067]),
        "WeaponFireRateMod" => ("croni", "dra", [0.00667, 0.01, 0.0083, 0.0061, 0.00667]),
        "WeaponFreezeDamageMod" => ("geli", "do", [0.01, 0.01, 0.01, 0.01, 0.0133]),
        "WeaponImpactDamageMod" => ("magna", "ton", [0.013333, 0.013333, 0.013333, 0.0133, 0.01]),
        "WeaponMeleeComboBonusOnHitMod" => ("laci", "nus", [0.0, 0.0, 0.0, 0.00653, 0.0]),
        "WeaponMeleeComboEfficiencyMod" => ("forti", "us", [0.0, 0.0, 0.0, 0.00816, 0.0]),
        "WeaponMeleeComboInitialBonusMod" => ("para", "um", [0.0, 0.0, 0.0, 0.27224, 0.0]),
        "WeaponMeleeComboPointsOnHitMod" => ("", "", [0.0, 0.0, 0.0, -0.01165, 0.0]),
        "WeaponMeleeDamageMod" => ("visi", "ata", [0.0, 0.0, 0.0, 0.0183, 0.0]),
        "WeaponMeleeFactionDamageCorpus" => ("manti", "tron", [0.0, 0.0, 0.0, 0.005, 0.0]),
        "WeaponMeleeFactionDamageGrineer" => ("argi", "con", [0.0, 0.0, 0.0, 0.005, 0.0]),
        "WeaponMeleeFactionDamageInfested" => ("pura", "ada", [0.0, 0.0, 0.0, 0.005, 0.0]),
        "WeaponMeleeFinisherDamageMod" => ("exi", "cta", [0.0, 0.0, 0.0, 0.0133, 0.0]),
        "WeaponMeleeRangeIncMod" => ("locti", "tor", [0.0, 0.0, 0.0, 0.02158, 0.0]),
        "WeaponProcTimeMod" => ("deci", "des", [0.01111, 0.01111, 0.01111, 0.01111, 0.01111]),
        "WeaponProjectileSpeedMod" => ("conci", "nak", [0.01, 0.01, 0.01, 0.0, 0.0]),
        "WeaponPunctureDepthMod" => ("lexi", "nok", [0.03, 0.03, 0.03, 0.0, 0.03]),
        "WeaponRecoilReductionMod" => ("zeti", "mag", [-0.01, -0.01, -0.01, 0.0, -0.01]),
        "WeaponReloadSpeedMod" => ("feva", "tak", [0.005555, 0.005555, 0.005555, 0.0, 0.0111]),
        "WeaponSlashDamageMod" => ("sci", "sus", [0.013333, 0.013333, 0.013333, 0.0133, 0.01]),
        "WeaponStunChanceMod" => ("hexa", "dex", [0.01, 0.01, 0.01, 0.01, 0.0067]),
        "WeaponToxinDamageMod" => ("toxi", "tox", [0.01, 0.01, 0.01, 0.01, 0.0133]),
        "WeaponZoomFovMod" => ("hera", "lis", [0.006666, 0.0, 0.0089, 0.0, 0.006666]),
        _ => return None,
    })
}
