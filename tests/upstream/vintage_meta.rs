use super::evaluation_card as card;
use forge_native::deck_ai::Hints;

const OATH: &str = r"4 Oath of Druids
4 Show and Tell
4 Atraxa, Grand Unifier
4 Force of Will
4 Brainstorm
4 Ponder
4 Misty Rainforest
4 Polluted Delta
4 Island
4 Forest
4 Swamp
4 Counterspell
4 Mana Drain
4 Gitaxian Probe
";
#[test]
fn theRandomRemoveDeckCardsAreOnlyDroppedFromBuiltDecks() {
    let mut p = super::tournament_player(OATH);
    for name in [
        "Time Vault",
        "Tinker",
        "Mana Crypt",
        "Mana Vault",
        "Demonic Tutor",
        "Tolarian Academy",
        "Mishra's Workshop",
        "Karn, the Great Creator",
    ] {
        p.hand.push(card(name));
        let hints = Hints::read(p.hand.last().unwrap().script);
        assert!(hints.random, "{name}");
        assert!(!hints.ai, "{name}");
    }
}
#[test]
fn aiDecksKeepTheRemoveDeckCardsFlatMcPlays() {
    let mut p = super::tournament_player(OATH);
    let mut hints = |name: &str| {
        p.hand.push(card(name));
        Hints::read(p.hand.last().unwrap().script)
    };
    for name in [
        "Gitaxian Probe",
        "Mishra's Bauble",
        "Urza's Bauble",
        "Vampiric Tutor",
        "Demonic Consultation",
        "Merchant Scroll",
        "Manifold Key",
        "Goblin Welder",
        "Doomsday",
    ] {
        assert!(!hints(name).removed_from_ai(name, true), "{name}");
    }
    for name in [
        "Prismatic Ending",
        "Mindbreak Trap",
        "Commandeer",
        "Flash",
        "Nethergoyf",
    ] {
        assert!(hints(name).removed_from_ai(name, true), "{name}");
    }
    for name in [
        "Mana Crypt",
        "Mox Opal",
        "Time Vault",
        "Demonic Tutor",
        "Tinker",
    ] {
        assert!(!hints(name).removed_from_random(name, true), "{name}");
    }
    for name in ["Chalice of the Void", "Null Rod", "Sphere of Resistance"] {
        assert!(hints(name).removed_from_random(name, true), "{name}");
    }
    assert!(hints("Gitaxian Probe").removed_from_ai("Gitaxian Probe", false));
}

const JEWEL_SHOPS: &str = r"1 Ancestral Recall
4 Transmute Artifact
1 Black Lotus
1 Chaos Defiler
1 Tinker
1 Sol Ring
3 Grim Monolith
4 The One Ring
1 Paradox Engine
4 Ancient Tomb
3 Relic of Sauron
4 Mishra's Workshop
1 Mox Emerald
1 Mox Jet
1 Mox Pearl
1 Mox Ruby
1 Mox Sapphire
4 Coveted Jewel
4 Phyrexian Metamorph
1 Mana Vault
2 Sink into Stupor
1 Mana Crypt
2 Talon Gates of Madara
1 Karn, the Great Creator
4 Force of Will
1 Time Walk
1 Trinisphere
1 Tolarian Academy
1 Urza's Saga
1 Vexing Bauble
2 Stock Up
1 Otawara, Soaring City
";

const RAKER_SHOPS: &str = r"4 The One Ring
1 Black Lotus
4 Sensei's Divining Top
1 Sol Ring
4 Glaring Fleshraker
4 Scrawling Crawler
1 Inventors' Fair
1 Karn, the Great Creator
1 Mana Vault
1 Mana Crypt
3 Manifold Key
4 Mishra's Workshop
1 Mox Emerald
1 Mox Jet
2 Mox Opal
1 Mox Pearl
1 Mox Ruby
1 Mox Sapphire
1 Mystic Forge
1 Pithing Needle
4 Grim Monolith
1 Chalice of the Void
1 City of Traitors
3 Talon Gates of Madara
4 Tezzeret, Cruel Captain
1 The Fantasticar
4 Ancient Tomb
1 Time Vault
1 Tolarian Academy
1 Urza's Saga
1 Vexing Bauble
";

const SPHERE_SHOPS: &str = r"2 Sculpting Steel
1 Thorn of Amethyst
4 Interdimensional Web Watch
1 Mox Emerald
1 Mox Jet
1 Mox Pearl
1 Mox Ruby
1 Mox Sapphire
1 Mox Opal
1 Urza's Saga
1 Tolarian Academy
1 Black Lotus
1 Mana Crypt
4 Ancient Tomb
1 Sol Ring
1 Mana Vault
1 Vexing Bauble
1 Plains
4 The One Ring
2 Paradox Engine
1 Mystic Forge
1 Karn, the Great Creator
4 Smelting Vat
1 Lodestone Golem
1 Trinisphere
3 Dusk Rose Reliquary
4 Sphere of Resistance
4 Mishra's Workshop
1 Strip Mine
1 Crucible of Worlds
4 Wasteland
4 Castle Doom
";

const DREDGE: &str = r"4 Prized Amalgam
4 Creeping Chill
4 Narcomoeba
4 Stinkweed Imp
1 Golgari Grave-Troll
4 Shambling Shell
4 Ichorid
1 Mental Misstep
4 Golgari Thug
1 Chalice of the Void
4 Hollow One
4 Serum Powder
4 Silversmote Ghoul
4 Bazaar of Baghdad
4 Grief
4 Force of Will
1 Force of Negation
4 Noxious Revival
";

const VAULT_KEY: &str = r"4 Goblin Engineer
4 Goblin Welder
1 Time Vault
1 Manifold Key
4 Stock Up
4 Void Mirror
4 Sewer-veillance Cam
1 Sol Ring
1 Mana Crypt
1 Black Lotus
4 Scalding Tarn
2 Tundra
1 Volcanic Island
1 Tolarian Academy
1 Time Walk
1 Ancestral Recall
";

const BESEECH_STORM: &str = r"3 Beseech the Mirror
1 Tendrils of Agony
1 Yawgmoth's Will
1 Bolas's Citadel
4 Dark Ritual
4 Lotus Petal
4 Mox Opal
4 Vampiric Tutor
4 Demonic Tutor
4 Gitaxian Probe
4 Brainstorm
4 Ponder
4 Swamp
4 Island
4 Underground Sea
4 Mana Crypt
";

#[test]
fn oathDeckIsReadAsTheCheatDeck() {
    assert!(super::tournament_player(OATH).deck_plan.cheat_fatty);
}
#[test]
fn oathOfDruidsIsAnEngineAndTimeVaultAPayoff() {
    let roles = forge_native::ai_lists::AiLists::bundled();
    assert!(roles.has("COMBO_ENGINE", Some("Oath of Druids")));
    assert!(roles.has("ARTIFACT_PAYOFF", Some("Time Vault")));
}
#[test]
fn dredgeIsADredgeDeck() {
    assert!(super::tournament_player(DREDGE).deck_plan.dredge);
}
#[test]
fn lurrusVaultKeyIsReadAsAPair() {
    assert!(
        super::tournament_player(VAULT_KEY)
            .deck_plan
            .engines
            .pair
            .strength
            > 0
    );
}
#[test]
fn vaultDecksWithoutTheGoblinsAreNotAPair() {
    assert_eq!(
        super::tournament_player(&format!("{BESEECH_STORM}1 Time Vault\n1 Manifold Key\n"))
            .deck_plan
            .engines
            .pair
            .strength,
        0
    );
}
#[test]
fn rakerShopsKeepsTheVaultAndItsKeys() {
    let mut p = super::tournament_player(RAKER_SHOPS);
    for n in ["Time Vault", "Manifold Key", "Mystic Forge"] {
        p.hand.push(card(n));
        assert!(p.deck_plan.registered_piece(n), "{n}");
    }
}

#[test]
fn jewelShopsIsAnArtifactEngineDeck() {
    assert!(
        super::tournament_player(JEWEL_SHOPS)
            .deck_plan
            .engines
            .artifacts
            .strength
            > 0
    );
}

#[test]
fn rakerShopsIsAnArtifactEngineDeck() {
    assert!(
        super::tournament_player(RAKER_SHOPS)
            .deck_plan
            .engines
            .artifacts
            .strength
            > 0
    );
}

#[test]
fn sphereShopsIsAnArtifactEngineDeck() {
    assert!(
        super::tournament_player(SPHERE_SHOPS)
            .deck_plan
            .engines
            .artifacts
            .strength
            > 0
    );
}
#[test]
fn theRemoveDeckCardsAreMarkedAndTheCantripsAreOffered() {
    let mut p = super::tournament_player(BESEECH_STORM);
    for n in [
        "Gitaxian Probe",
        "Vampiric Tutor",
        "Mishra's Bauble",
        "Urza's Bauble",
        "Demonic Consultation",
        "Merchant Scroll",
        "Prismatic Ending",
        "Mindbreak Trap",
        "Manifold Key",
        "Lion's Eye Diamond",
        "Doomsday",
        "Goblin Welder",
        "Commandeer",
        "Flash",
        "Nethergoyf",
    ] {
        p.hand.push(card(n));
        assert!(Hints::read(p.hand.last().unwrap().script).ai, "{n}");
    }
    for n in [
        "Gitaxian Probe",
        "Vampiric Tutor",
        "Mishra's Bauble",
        "Urza's Bauble",
        "Demonic Consultation",
    ] {
        p.hand.push(card(n));
        assert!(p.hand.last().unwrap().rollout_cantrip(), "{n}");
    }
}

pub(super) const BESEECH_STORM_DECK: &str = r"1 Ancestral Recall
3 Beseech the Mirror
1 Black Lotus
1 Bolas's Citadel
1 Brainstorm
4 Dark Ritual
1 Demonic Tutor
3 Extrapolate the Impossible
1 Flooded Strand
1 Flusterstorm
4 Force of Will
1 Gitaxian Probe
1 Island
1 Lion's Eye Diamond
1 Lorien Revealed
1 Lotus Petal
1 Mana Crypt
1 Mana Vault
1 Mental Misstep
1 Misty Rainforest
1 Mox Emerald
1 Mox Jet
1 Mox Pearl
1 Mox Ruby
1 Mox Sapphire
2 Polluted Delta
4 Stock Up
1 Sensei's Divining Top
1 Sol Ring
1 Swamp
1 Tendrils of Agony
1 The Fantasticar
1 The One Ring
1 Time Walk
1 Tinker
1 Tolarian Academy
4 Underground Sea
1 Urza's Saga
1 Yawgmoth's Will
4 Ponder
";
#[test]
fn beseechStormIsATutorStormDeck() {
    assert!(
        super::tournament_player(BESEECH_STORM_DECK)
            .deck_plan
            .engines
            .tutor_storm
            .strength
            > 0
    );
}
#[test]
fn beseechStormKeepsItsFinishers() {
    let mut p = super::tournament_player(BESEECH_STORM_DECK);
    for name in ["Tendrils of Agony", "Yawgmoth's Will"] {
        p.hand.push(card(name));
        assert!(p.deck_plan.registered_piece(name));
    }
}

#[test]
fn theNonComboDecksAreNotReadAsACombo() {
    use forge_native::deck_plan::Combo::*;
    let excluded = [
        Doomsday,
        LibraryOut,
        LibraryCut,
        MassReanimation,
        Pair,
        TutorStorm,
        Storm,
        CheatFatty,
        Dredge,
    ];
    let mut wrong = Vec::new();
    for row in include_str!("../../fixtures/vintage-noncombo-decks.tsv").lines() {
        let (label, list) = row.split_once('\t').unwrap();
        let p = super::tournament_player(&list.replace('|', "\n"));
        for (kind, _) in p.deck_plan.combos.iter() {
            if excluded.contains(kind) && !(label == "Scam" && *kind == Dredge) {
                wrong.push(format!("{label}: {kind:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
