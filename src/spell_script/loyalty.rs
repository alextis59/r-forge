use super::{done, expect, fields, take, token_effect};
use crate::game::loyalty::{Ability, Amount, Cost, DamageTarget, Effect, LoyaltyRoll};
use std::collections::HashMap;

pub(crate) fn compile<'a>(
    line: &'a str,
    vars: &HashMap<&str, &'a str>,
) -> Result<Ability<'a>, String> {
    let mut f = fields(line)?;
    expect(&mut f, "Planeswalker", "True")?;
    let raw = take(&mut f, "Cost")?;
    let cost = if raw == "0" {
        Cost::Add(0)
    } else {
        let (op, n) = raw
            .strip_suffix("/LOYALTY>")
            .and_then(|s| s.split_once('<'))
            .ok_or("unsupported loyalty cost")?;
        match (op, n) {
            ("SubCounter", "X") if vars.get("X") == Some(&"Count$xPaid") => Cost::RemoveX,
            ("AddCounter", n) => Cost::Add(n.parse().map_err(|_| "invalid loyalty cost")?),
            ("SubCounter", n) => Cost::Remove(n.parse().map_err(|_| "invalid loyalty cost")?),
            _ => return Err("unsupported loyalty payment".into()),
        }
    };
    if f.contains_key("Ultimate") {
        expect(&mut f, "Ultimate", "True")?;
    }
    f.remove("TgtPrompt");
    let effect = match take(&mut f, "AB")? {
        "RollDice" => Effect::Roll(loyalty_roll(&mut f, vars)?),
        "Mana" => {
            expect(&mut f, "AILogic", "ManaRitual")?;
            expect(&mut f, "AINoRecursiveCheck", "True")?;
            let symbol = take(&mut f, "Produced")?;
            let color = ["W", "U", "B", "R", "G", "C"]
                .iter()
                .position(|&s| s == symbol)
                .ok_or("unsupported loyalty mana color")?;
            let amount = take(&mut f, "Amount")?
                .parse()
                .map_err(|_| "invalid loyalty mana amount")?;
            Effect::AddMana {
                mask: 1 << color,
                amount,
            }
        }
        "Dig" if f.get("AILogic") == Some(&"ExileAndPlayOrDealDamage") => {
            for (key, value) in [
                ("Defined", "You"),
                ("DigNum", "1"),
                ("ChangeNum", "All"),
                ("DestinationZone", "Exile"),
                ("Imprint", "True"),
                ("AILogic", "ExileAndPlayOrDealDamage"),
            ] {
                expect(&mut f, key, value)?;
            }
            let mut play = sub(&mut f, "SubAbility", vars)?;
            for (key, value) in [
                ("DB", "Play"),
                ("Valid", "Card.IsImprinted"),
                ("ValidSA", "Spell"),
                ("ValidZone", "Exile"),
                ("Controller", "You"),
                ("Optional", "True"),
                ("Amount", "All"),
                ("RememberPlayed", "True"),
                ("ShowCardToActivator", "True"),
            ] {
                expect(&mut play, key, value)?;
            }
            let mut burn = sub(&mut play, "SubAbility", vars)?;
            for (key, value) in [
                ("DB", "DealDamage"),
                ("Defined", "Player.Opponent"),
                ("ConditionDefined", "Remembered"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "EQ0"),
            ] {
                expect(&mut burn, key, value)?;
            }
            let amount = take(&mut burn, "NumDmg")?
                .parse()
                .map_err(|_| "invalid loyalty damage")?;
            let mut cleanup = sub(&mut burn, "SubAbility", vars)?;
            expect(&mut cleanup, "DB", "Cleanup")?;
            expect(&mut cleanup, "ClearRemembered", "True")?;
            expect(&mut cleanup, "ClearImprinted", "True")?;
            for part in [&play, &burn, &cleanup] {
                done(part)?;
            }
            Effect::ExileCastOrDamage(amount)
        }
        "Scry" => {
            let count = take(&mut f, "ScryNum")?
                .parse()
                .map_err(|_| "invalid loyalty scry count")?;
            let mut damage = fields(
                vars.get(take(&mut f, "SubAbility")?)
                    .ok_or("missing loyalty damage")?,
            )?;
            expect(&mut damage, "DB", "DealDamage")?;
            expect(&mut damage, "Defined", "Opponent")?;
            let damage_amount = take(&mut damage, "NumDmg")?
                .parse()
                .map_err(|_| "invalid loyalty damage")?;
            done(&damage)?;
            Effect::ScryAndDamage {
                count,
                damage: damage_amount,
            }
        }
        "CopyPermanent" => {
            for (key, value) in [
                ("ValidTgts", "Creature.YouCtrl,Artifact.YouCtrl"),
                ("AddTypes", "Artifact"),
                ("PumpKeywords", "Haste"),
                ("AtEOT", "Exile"),
            ] {
                expect(&mut f, key, value)?;
            }
            Effect::CopyAsArtifact
        }
        "RestartGame" => {
            expect(&mut f, "RestrictFromZone", "Exile")?;
            expect(
                &mut f,
                "RestrictFromValid",
                "Card.!ExiledWithSource,Spell,Card.Aura",
            )?;
            let mut return_cards = sub(&mut f, "SubAbility", vars)?;
            for (key, value) in [
                ("DB", "ChangeZoneAll"),
                ("ChangeType", "Permanent.nonAura+ExiledWithSource"),
                ("Origin", "Exile"),
                ("Destination", "Battlefield"),
                ("GainControl", "True"),
            ] {
                expect(&mut return_cards, key, value)?;
            }
            done(&return_cards)?;
            Effect::RestartGame
        }
        "ChangeZone" if f.get("ValidTgts") == Some(&"Creature.YouOwn+nonLegendary+cmcEQX") => {
            expect(&mut f, "Origin", "Graveyard")?;
            expect(&mut f, "Destination", "Battlefield")?;
            expect(&mut f, "ValidTgts", "Creature.YouOwn+nonLegendary+cmcEQX")?;
            if cost != Cost::RemoveX {
                return Err("expected an X loyalty cost for the graveyard target".into());
            }
            Effect::ReturnNonlegendaryCreatureForX
        }
        "ChangeZone"
            if f.get("Origin") == Some(&"Hand") && f.get("Destination") == Some(&"Exile") =>
        {
            for (key, value) in [
                ("ValidTgts", "Player"),
                ("Origin", "Hand"),
                ("Destination", "Exile"),
                ("ChangeType", "Card"),
                ("ChangeNum", "1"),
                ("Chooser", "Targeted"),
                ("Hidden", "True"),
                ("IsCurse", "True"),
                ("Mandatory", "True"),
            ] {
                expect(&mut f, key, value)?;
            }
            Effect::ExileFromHand
        }
        "ChangeZone"
            if f.get("ValidTgts") == Some(&"Permanent")
                && f.get("Destination") == Some(&"Exile") =>
        {
            expect(&mut f, "Origin", "Battlefield")?;
            expect(&mut f, "Destination", "Exile")?;
            expect(&mut f, "ValidTgts", "Permanent")?;
            Effect::ExilePermanent
        }
        "ChangeZone"
            if f.get("Origin") == Some(&"Library") && f.get("DifferentNames") == Some(&"True") =>
        {
            for (key, value) in [
                ("Origin", "Library"),
                ("Destination", "Battlefield"),
                ("ChangeType", "Artifact"),
                ("DifferentNames", "True"),
            ] {
                expect(&mut f, key, value)?;
            }
            Effect::FindDifferentArtifacts(
                take(&mut f, "ChangeNum")?
                    .parse()
                    .map_err(|_| "invalid artifact count")?,
            )
        }
        "Dig" if f.get("ExileWithCounters") == Some(&"SILVER") => {
            for (key, value) in [
                ("DigNum", "2"),
                ("Reveal", "True"),
                ("ChangeNum", "1"),
                ("ChangeValid", "Card"),
                ("DestinationZone", "Hand"),
                ("DestinationZone2", "Exile"),
                ("ExileWithCounters", "SILVER"),
                ("Choser", "Player.Opponent"),
            ] {
                expect(&mut f, key, value)?;
            }
            Effect::OpponentDividesTopTwo
        }
        "ChangeZone" if f.get("ChangeType") == Some(&"Card.YouOwn+counters_GE1_SILVER") => {
            for (key, value) in [
                ("Origin", "Exile"),
                ("Destination", "Hand"),
                ("Hidden", "True"),
                ("ChangeType", "Card.YouOwn+counters_GE1_SILVER"),
                ("StackDescription", "SpellDescription"),
            ] {
                expect(&mut f, key, value)?;
            }
            Effect::ReturnSilverCard
        }
        "ChangeZone" if f.get("Origin") == Some(&"Sideboard,Exile") => {
            for (key, value) in [
                ("Origin", "Sideboard,Exile"),
                ("Destination", "Hand"),
                ("ChangeType", "Artifact.YouOwn"),
                ("ChangeNum", "1"),
                ("Hidden", "True"),
                ("Reveal", "True"),
                ("AILogic", "AnyMainPhase"),
            ] {
                expect(&mut f, key, value)?;
            }
            f.remove("ChangeTypeDesc");
            f.remove("StackDescription");
            Effect::RecoverOwnedArtifact
        }
        "ChangeZone"
            if f.get("ValidTgts") == Some(&"Permanent.nonLand")
                && f.get("Destination") == Some(&"Exile") =>
        {
            for (k, v) in [
                ("ValidTgts", "Permanent.nonLand"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
            ] {
                expect(&mut f, k, v)?;
            }
            Effect::ExileNonland
        }
        "ChangeZone" if f.get("ValidTgts") == Some(&"Permanent.nonLand") => {
            for (key, value) in [
                ("ValidTgts", "Permanent.nonLand"),
                ("Origin", "Battlefield"),
                ("Destination", "Library"),
                ("IsCurse", "True"),
            ] {
                expect(&mut f, key, value)?;
            }
            Effect::TuckNonland(
                take(&mut f, "LibraryPosition")?
                    .parse()
                    .map_err(|_| "invalid library position")?,
            )
        }
        "ChangeZone"
            if f.get("ValidTgts") == Some(&"Artifact,Creature,Enchantment")
                && f.get("TargetMin") == Some(&"0")
                && f.get("Destination") == Some(&"Hand") =>
        {
            let types = take(&mut f, "ValidTgts")?;
            for (key, value) in [
                ("Origin", "Battlefield"),
                ("Destination", "Hand"),
                ("TargetMin", "0"),
                ("TargetMax", "1"),
            ] {
                expect(&mut f, key, value)?;
            }
            let mut draw = sub(&mut f, "SubAbility", vars)?;
            expect(&mut draw, "DB", "Draw")?;
            let draw_count = draw
                .remove("NumCards")
                .unwrap_or("1")
                .parse()
                .map_err(|_| "invalid loyalty draw count")?;
            done(&draw)?;
            Effect::BounceThenDraw {
                types,
                draw: draw_count,
            }
        }
        "ChangeZoneAll" if cost == Cost::RemoveX => {
            for (key, value) in [
                ("UseAllOriginZones", "True"),
                ("ChangeType", "Permanent.nonColorless+cmcLEX"),
                ("Origin", "Battlefield"),
                ("Destination", "Exile"),
            ] {
                expect(&mut f, key, value)?;
            }
            Effect::ExileColoredUpToX
        }
        "Draw" => {
            let n = f
                .remove("NumCards")
                .unwrap_or("1")
                .parse()
                .map_err(|_| "invalid loyalty draw count")?;
            match (f.remove("Defined"), f.remove("ValidTgts")) {
                (None | Some("You"), None)
                    if f.get("SubAbility")
                        .and_then(|key| vars.get(key))
                        .is_some_and(|sub| crate::ability::field(sub, "DB") == Some("Discard")) =>
                {
                    let mut discard = sub(&mut f, "SubAbility", vars)?;
                    expect(&mut discard, "DB", "Discard")?;
                    expect(&mut discard, "Defined", "You")?;
                    expect(&mut discard, "Mode", "TgtChoose")?;
                    let discard_count = take(&mut discard, "NumCards")?
                        .parse()
                        .map_err(|_| "invalid loyalty discard amount")?;
                    done(&discard)?;
                    Effect::DrawThenDiscard {
                        draw: n,
                        discard: discard_count,
                    }
                }
                (None | Some("You"), None)
                    if f.get("SubAbility")
                        .and_then(|key| vars.get(key))
                        .is_some_and(|rule| {
                            crate::ability::field(rule, "DB") == Some("WinsGame")
                        }) =>
                {
                    let mut win = sub(&mut f, "SubAbility", vars)?;
                    expect(&mut win, "DB", "WinsGame")?;
                    expect(&mut win, "Defined", "You")?;
                    expect(&mut win, "ConditionSVarCompare", "EQ0")?;
                    if vars.get(take(&mut win, "ConditionCheckSVar")?)
                        != Some(&"Count$ValidLibrary Card.YouOwn")
                    {
                        return Err("unsupported loyalty win condition".into());
                    }
                    done(&win)?;
                    Effect::DrawThenWinIfLibraryEmpty(n)
                }
                (Some("You"), None) if f.contains_key("SubAbility") => {
                    let mut delayed = sub(&mut f, "SubAbility", vars)?;
                    for (key, value) in [
                        ("DB", "DelayedTrigger"),
                        ("Mode", "Phase"),
                        ("Phase", "End of Turn"),
                    ] {
                        expect(&mut delayed, key, value)?;
                    }
                    let mut untap = sub(&mut delayed, "Execute", vars)?;
                    for (key, value) in [
                        ("DB", "Untap"),
                        ("UntapUpTo", "True"),
                        ("UntapType", "Land"),
                        ("Defined", "You"),
                    ] {
                        expect(&mut untap, key, value)?;
                    }
                    let lands = take(&mut untap, "Amount")?
                        .parse()
                        .map_err(|_| "invalid untap count")?;
                    done(&delayed)?;
                    done(&untap)?;
                    Effect::DrawThenUntapAtEnd { draw: n, lands }
                }
                (Some("Player"), None) => Effect::EachDraws(n),
                (None | Some("You"), None) => Effect::Draw(n),
                (None, Some("Player")) => Effect::TargetDraws(n),
                _ => return Err("unsupported loyalty draw recipient".into()),
            }
        }
        "Mill" => {
            expect(&mut f, "ValidTgts", "Player")?;
            let mill = take(&mut f, "NumCards")?
                .parse()
                .map_err(|_| "invalid loyalty mill count")?;
            let draw = if f.contains_key("SubAbility") {
                let mut action = sub(&mut f, "SubAbility", vars)?;
                expect(&mut action, "DB", "Draw")?;
                if action.remove("Defined").is_some_and(|who| who != "You") {
                    return Err("unsupported draw after loyalty mill".into());
                }
                let draw = action
                    .remove("NumCards")
                    .unwrap_or("1")
                    .parse()
                    .map_err(|_| "invalid draw after loyalty mill")?;
                done(&action)?;
                draw
            } else {
                0
            };
            Effect::TargetMills { mill, draw }
        }
        "Token" => {
            let at_end = match f.remove("AtEOT") {
                None => false,
                Some("Exile") => true,
                _ => return Err("unsupported delayed token action".into()),
            };
            let token = token_effect(&mut f, vars)?;
            if at_end {
                Effect::TemporaryTokens(token)
            } else {
                Effect::Tokens(token)
            }
        }
        "Discard" if f.get("Defined") == Some(&"Player") => {
            expect(&mut f, "Defined", "Player")?;
            expect(&mut f, "Mode", "TgtChoose")?;
            expect(&mut f, "NumCards", "1")?;
            Effect::EachDiscardsOne
        }
        "Sacrifice"
            if f.get("ValidTgts") == Some(&"Player") && f.get("SacValid") == Some(&"Creature") =>
        {
            expect(&mut f, "ValidTgts", "Player")?;
            expect(&mut f, "SacValid", "Creature")?;
            Effect::TargetSacrificesCreature
        }
        "TwoPiles" => {
            for (key, value) in [
                ("ValidTgts", "Player"),
                ("Separator", "You"),
                ("ValidCards", "Permanent"),
                ("Zone", "Battlefield"),
                ("AILogic", "Worst"),
            ] {
                expect(&mut f, key, value)?;
            }
            let mut action = fields(
                vars.get(take(&mut f, "ChosenPile")?)
                    .ok_or("missing chosen pile effect")?,
            )?;
            expect(&mut action, "DB", "SacrificeAll")?;
            expect(&mut action, "ValidCards", "Permanent.IsRemembered")?;
            done(&action)?;
            f.remove("StackDescription");
            Effect::DividePermanentsForSacrifice
        }
        "Discard" => {
            let (effect, count) = match take(&mut f, "Mode")? {
                "Hand" => {
                    expect(&mut f, "Defined", "You")?;
                    (Effect::DiscardAndDraw, "Remembered$Amount/Plus.1")
                }
                "TgtChoose" => {
                    expect(&mut f, "Optional", "True")?;
                    let max = take(&mut f, "NumCards")?
                        .parse()
                        .map_err(|_| "invalid discard limit")?;
                    (Effect::DiscardUpToAndDraw(max), "Remembered$Amount")
                }
                _ => return Err("unsupported loyalty discard mode".into()),
            };
            expect(&mut f, "RememberDiscarded", "True")?;
            let sub = take(&mut f, "SubAbility")?;
            let mut draw = fields(vars.get(sub).ok_or("missing draw after discard")?)?;
            expect(&mut draw, "DB", "Draw")?;
            expect(&mut draw, "Defined", "You")?;
            let n = take(&mut draw, "NumCards")?;
            if vars.get(n) != Some(&count) {
                return Err("unsupported draw after discard count".into());
            }
            let cleanup = take(&mut draw, "SubAbility")?;
            let mut end = fields(vars.get(cleanup).ok_or("missing cleanup")?)?;
            expect(&mut end, "DB", "Cleanup")?;
            expect(&mut end, "ClearRemembered", "True")?;
            done(&end)?;
            done(&draw)?;
            effect
        }
        "Dig"
            if f.get("ChangeValid") == Some(&"Creature,Planeswalker")
                && f.contains_key("RememberChanged") =>
        {
            for (key, value) in [
                ("DigNum", "1"),
                ("Reveal", "True"),
                ("ChangeNum", "All"),
                ("ChangeValid", "Creature,Planeswalker"),
                ("DestinationZone", "Hand"),
                ("DestinationZone2", "Library"),
                ("LibraryPosition2", "0"),
                ("RememberChanged", "True"),
            ] {
                expect(&mut f, key, value)?;
            }
            let mut dig = sub(&mut f, "SubAbility", vars)?;
            for (key, value) in [
                ("DB", "Dig"),
                ("DigNum", "1"),
                ("DestinationZone", "Library"),
                ("Optional", "True"),
                ("LibraryPosition", "-1"),
                ("LibraryPosition2", "0"),
                ("ConditionDefined", "Remembered"),
                ("ConditionNotPresent", "Card"),
            ] {
                expect(&mut dig, key, value)?;
            }
            let mut clear = sub(&mut dig, "SubAbility", vars)?;
            expect(&mut clear, "DB", "Cleanup")?;
            expect(&mut clear, "ClearRemembered", "True")?;
            done(&clear)?;
            done(&dig)?;
            Effect::RevealCreatureOrWalker
        }
        "Dig" if f.get("Optional") == Some(&"True") && f.contains_key("ChangeValid") => {
            Effect::LookForCard {
                rule: super::optional_filtered_dig(&mut f)?,
            }
        }
        "PutCounter" if f.contains_key("DividedAsYouChoose") => {
            use crate::game::loyalty::CounterDistribution;
            expect(&mut f, "CounterType", "P1P1")?;
            let n = take(&mut f, "DividedAsYouChoose")?;
            expect(&mut f, "CounterNum", n)?;
            let total = n
                .parse::<u16>()
                .map_err(|_| "variable loyalty counter division")?;
            let minimum = take(&mut f, "TargetMin")?
                .parse::<usize>()
                .map_err(|_| "invalid minimum targets")?;
            let maximum = take(&mut f, "TargetMax")?
                .parse::<usize>()
                .map_err(|_| "invalid maximum targets")?;
            if maximum > 3 || maximum == 0 || minimum > maximum || maximum > usize::from(total) {
                return Err("unsupported counter allocation".into());
            }
            let controlled = match take(&mut f, "ValidTgts")? {
                "Creature" => false,
                "Creature.YouCtrl" => true,
                _ => return Err("unsupported counter targets".into()),
            };
            let vigilance = if f.contains_key("SubAbility") {
                let mut pump = sub(&mut f, "SubAbility", vars)?;
                expect(&mut pump, "DB", "Pump")?;
                expect(&mut pump, "KW", "Vigilance")?;
                expect(&mut pump, "Defined", "Targeted")?;
                done(&pump)?;
                true
            } else {
                false
            };
            Effect::DistributeCounters(CounterDistribution {
                total,
                minimum,
                maximum,
                controlled,
                vigilance,
            })
        }
        "GainLife" => {
            if f.contains_key("Defined") {
                expect(&mut f, "Defined", "You")?;
            }
            let life = take(&mut f, "LifeAmount")?
                .parse()
                .map_err(|_| "variable loyalty life gain")?;
            if f.contains_key("SubAbility") {
                let mut draw = sub(&mut f, "SubAbility", vars)?;
                expect(&mut draw, "DB", "Draw")?;
                let cards = take(&mut draw, "NumCards")?
                    .parse()
                    .map_err(|_| "invalid loyalty draw count")?;
                let mut deploy = sub(&mut draw, "SubAbility", vars)?;
                for (key, value) in [
                    ("DB", "ChangeZone"),
                    ("Origin", "Hand"),
                    ("Destination", "Battlefield"),
                    ("ChangeType", "Permanent"),
                ] {
                    expect(&mut deploy, key, value)?;
                }
                let maximum = take(&mut deploy, "ChangeNum")?
                    .parse()
                    .map_err(|_| "invalid permanent count")?;
                done(&draw)?;
                done(&deploy)?;
                Effect::GainDrawDeploy {
                    life,
                    cards,
                    maximum,
                }
            } else {
                Effect::GainLife(life)
            }
        }
        "PutCounter" if f.get("TargetMin") == Some(&"0") && f.get("TargetMax") == Some(&"1") => {
            expect(&mut f, "ValidTgts", "Creature")?;
            expect(&mut f, "CounterType", "P1P1")?;
            f.remove("TargetMin");
            f.remove("TargetMax");
            Effect::OptionalCreatureCounter(
                take(&mut f, "CounterNum")?
                    .parse()
                    .map_err(|_| "variable loyalty counters")?,
            )
        }
        "PutCounterAll" if f.contains_key("ValidCards2") => {
            for (key, value) in [
                ("ValidCards", "Creature.YouCtrl"),
                ("CounterType", "P1P1"),
                ("ValidCards2", "Planeswalker.YouCtrl+StrictlyOther"),
                ("CounterType2", "LOYALTY"),
            ] {
                expect(&mut f, key, value)?;
            }
            if f.contains_key("AILogic") {
                expect(&mut f, "AILogic", "OwnCreatsAndOtherPWs")?;
            }
            Effect::TeamCountersAndOtherWalkers(
                take(&mut f, "CounterNum")?
                    .parse()
                    .map_err(|_| "invalid team counter count")?,
            )
        }
        "PutCounterAll" => {
            expect(&mut f, "ValidCards", "Creature.YouCtrl")?;
            expect(&mut f, "CounterType", "P1P1")?;
            let n = take(&mut f, "CounterNum")?
                .parse()
                .map_err(|_| "variable loyalty counters")?;
            let mut pump = sub(&mut f, "SubAbility", vars)?;
            expect(&mut pump, "DB", "PumpAll")?;
            expect(&mut pump, "ValidCards", "Creature.YouCtrl")?;
            expect(&mut pump, "KW", "Vigilance")?;
            done(&pump)?;
            Effect::TeamCountersAndVigilance(n)
        }
        "DamageAll" if cost == Cost::RemoveX => {
            expect(&mut f, "ValidCards", "Creature")?;
            expect(&mut f, "NumDmg", "X")?;
            f.remove("ValidDescription");
            Effect::SweepX
        }
        "Pump" if f.get("KWChoice") == Some(&"Vigilance,Lifelink,Indestructible") => {
            for (k, v) in [
                ("KWChoice", "Vigilance,Lifelink,Indestructible"),
                ("TargetMin", "0"),
                ("TargetMax", "1"),
                ("ValidTgts", "Creature.YouCtrl+Other"),
                ("ConditionDefined", "Targeted"),
                ("ConditionPresent", "Card"),
                ("ConditionCompare", "GE1"),
                ("AILogic", "GideonBlackblade"),
                ("StackDescription", "SpellDescription"),
            ] {
                expect(&mut f, k, v)?;
            }
            Effect::ChooseCombatKeyword
        }
        "Pump" if f.get("KW") == Some(&"First Strike & Vigilance & Lifelink") => {
            expect(&mut f, "ValidTgts", "Creature")?;
            expect(&mut f, "TargetMin", "0")?;
            expect(&mut f, "TargetMax", "1")?;
            f.remove("KW");
            Effect::OptionalCombatPump {
                power: take(&mut f, "NumAtt")?
                    .parse()
                    .map_err(|_| "invalid combat pump power")?,
                toughness: take(&mut f, "NumDef")?
                    .parse()
                    .map_err(|_| "invalid combat pump toughness")?,
            }
        }
        "Pump" if f.get("ValidTgts") == Some(&"Creature") => {
            expect(&mut f, "ValidTgts", "Creature")?;
            let double_strike = match take(&mut f, "KW")? {
                "Flying" => false,
                "Flying & Double Strike" => true,
                _ => return Err("unsupported targeted loyalty keywords".into()),
            };
            Effect::FlyingPump {
                double_strike,
                power: f
                    .remove("NumAtt")
                    .unwrap_or("0")
                    .parse()
                    .map_err(|_| "invalid pump power")?,
                toughness: f
                    .remove("NumDef")
                    .unwrap_or("0")
                    .parse()
                    .map_err(|_| "invalid pump toughness")?,
            }
        }
        "Effect" if f.contains_key("StaticAbilities") && !f.contains_key("Duration") => {
            use crate::game::spell_cost::{Amount, Caster, Rule, Spells};
            let reduction = vars
                .get(take(&mut f, "StaticAbilities")?)
                .ok_or("missing loyalty cost reduction")?;
            let Rule {
                caster: Caster::Controller,
                spells: Spells::SharesTypes(types),
                increase: false,
                amount: Amount::Fixed(amount),
                controller_turn: false,
                minimum_class_level: 1,
            } = super::spell_cost_rule(reduction, vars)?
            else {
                return Err("unsupported temporary loyalty cost reduction".into());
            };
            let mut gain = sub(&mut f, "SubAbility", vars)?;
            expect(&mut gain, "DB", "GainLife")?;
            expect(&mut gain, "Defined", "You")?;
            let life = take(&mut gain, "LifeAmount")?
                .parse()
                .map_err(|_| "invalid loyalty life amount")?;
            done(&gain)?;
            Effect::DiscountSpellsAndGainLife {
                types,
                amount,
                life,
            }
        }
        "Effect" if f.get("Duration") == Some(&"UntilYourNextTurn") => {
            expect(&mut f, "Duration", "UntilYourNextTurn")?;
            if f.contains_key("AILogic") {
                expect(&mut f, "AILogic", "Main2")?;
            }
            let mut flash = sub(&mut f, "StaticAbilities", vars)?;
            for (key, value) in [
                ("Mode", "CastWithFlash"),
                ("ValidCard", "Sorcery"),
                ("ValidSA", "Spell"),
                ("Caster", "You"),
            ] {
                expect(&mut flash, key, value)?;
            }
            flash.remove("Description");
            done(&flash)?;
            Effect::SorceriesHaveFlash
        }
        "Effect" => {
            expect(&mut f, "Duration", "Permanent")?;
            let name = take(&mut f, "Name")?;
            if !name.starts_with("Emblem") {
                return Err("unsupported permanent command effect".into());
            }
            use crate::game::loyalty::EmblemAbility;
            let ability = if f.contains_key("ReplacementEffects") {
                let mut replacement = sub(&mut f, "ReplacementEffects", vars)?;
                for (key, value) in [
                    ("Event", "DamageDone"),
                    ("ValidTarget", "You,Planeswalker.YouCtrl"),
                    ("PreventionEffect", "True"),
                ] {
                    expect(&mut replacement, key, value)?;
                }
                replacement.remove("Description");
                let mut prevention = sub(&mut replacement, "ReplaceWith", vars)?;
                expect(&mut prevention, "DB", "ReplaceDamage")?;
                if vars.get(take(&mut prevention, "Amount")?)
                    != Some(&"ReplaceCount$DamageAmount/Minus.1")
                {
                    return Err("unsupported emblem damage limit".into());
                }
                done(&replacement)?;
                done(&prevention)?;
                EmblemAbility::PreventAllButOne
            } else if let Some(key) = f.remove("StaticAbilities") {
                let anthem =
                    super::anthem(vars.get(key).ok_or("missing emblem static ability")?, vars)
                        .ok_or("unsupported emblem static ability")?;
                if anthem.color == crate::game::anthem::AffectedColor::Chosen {
                    return Err("missing emblem color choice".into());
                }
                EmblemAbility::Continuous(anthem)
            } else if let Some((draw, discard)) =
                f.get("Triggers").and_then(|keys| keys.split_once(','))
            {
                f.remove("Triggers");
                let mut count = None;
                let mut discards_hand = false;
                for key in [draw, discard] {
                    let mut trigger = fields(vars.get(key).ok_or("missing emblem trigger")?)?;
                    expect(&mut trigger, "Mode", "Phase")?;
                    expect(&mut trigger, "ValidPlayer", "You")?;
                    expect(&mut trigger, "TriggerZones", "Command")?;
                    let mut effect = sub(&mut trigger, "Execute", vars)?;
                    match take(&mut trigger, "Phase")? {
                        "Draw" => {
                            expect(&mut effect, "DB", "Draw")?;
                            expect(&mut effect, "Defined", "You")?;
                            count = Some(
                                take(&mut effect, "NumCards")?
                                    .parse()
                                    .map_err(|_| "invalid emblem draw count")?,
                            );
                        }
                        "End of Turn" => {
                            expect(&mut effect, "DB", "Discard")?;
                            expect(&mut effect, "Mode", "Hand")?;
                            discards_hand = true;
                        }
                        _ => return Err("unsupported emblem trigger combination".into()),
                    }
                    done(&trigger)?;
                    done(&effect)?;
                }
                if !discards_hand {
                    return Err("missing emblem discard".into());
                }
                EmblemAbility::Triggered(
                    crate::game::player_effect::EmblemTrigger::DrawAndDiscardHand(
                        count.ok_or("missing emblem draw")?,
                    ),
                )
            } else {
                let mut trigger = sub(&mut f, "Triggers", vars)?;
                use crate::game::player_effect::EmblemTrigger;
                if !matches!(trigger.get("Mode"), Some(&"SpellCast" | &"Drawn"))
                    || trigger.contains_key("TriggerZones")
                {
                    expect(&mut trigger, "TriggerZones", "Command")?;
                }
                let event = match take(&mut trigger, "Mode")? {
                    "Drawn" => {
                        expect(&mut trigger, "ValidCard", "Card.YouCtrl")?;
                        let mut exile = sub(&mut trigger, "Execute", vars)?;
                        for (key, value) in [
                            ("DB", "ChangeZone"),
                            ("Origin", "Battlefield"),
                            ("Destination", "Exile"),
                            ("ValidTgts", "Permanent.OppCtrl"),
                        ] {
                            expect(&mut exile, key, value)?;
                        }
                        exile.remove("TgtPrompt");
                        done(&exile)?;
                        EmblemTrigger::ExileOnDraw
                    }
                    "Phase" => {
                        expect(&mut trigger, "Phase", "Upkeep")?;
                        expect(&mut trigger, "ValidPlayer", "Player.Opponent")?;
                        let mut sacrifice = sub(&mut trigger, "Execute", vars)?;
                        expect(&mut sacrifice, "DB", "Sacrifice")?;
                        expect(&mut sacrifice, "SacValid", "Creature")?;
                        expect(&mut sacrifice, "Defined", "TriggeredPlayer")?;
                        done(&sacrifice)?;
                        EmblemTrigger::OpponentUpkeepSacrifice
                    }
                    "SpellCast" if !trigger.contains_key("ValidCard") => {
                        expect(&mut trigger, "ValidActivatingPlayer", "You")?;
                        let mut burn = sub(&mut trigger, "Execute", vars)?;
                        expect(&mut burn, "DB", "DealDamage")?;
                        expect(&mut burn, "ValidTgts", "Any")?;
                        let amount = take(&mut burn, "NumDmg")?
                            .parse()
                            .map_err(|_| "invalid emblem damage")?;
                        done(&burn)?;
                        EmblemTrigger::DamageOnSpellCast(amount)
                    }
                    "SpellCast" => {
                        expect(&mut trigger, "ValidCard", "Creature,Planeswalker")?;
                        expect(&mut trigger, "ValidActivatingPlayer", "You")?;
                        let mut poison = sub(&mut trigger, "Execute", vars)?;
                        expect(&mut poison, "DB", "Poison")?;
                        expect(&mut poison, "ValidTgts", "Opponent")?;
                        let amount = take(&mut poison, "Num")?
                            .parse()
                            .map_err(|_| "invalid emblem poison amount")?;
                        done(&poison)?;
                        EmblemTrigger::PoisonOnCreatureOrWalkerCast(amount)
                    }
                    "ChangesZone" => {
                        let event = match take(&mut trigger, "ValidCard")? {
                            "Artifact.YouOwn" => EmblemTrigger::ArtifactToGraveyard,
                            "Creature" => EmblemTrigger::CreatureDies,
                            _ => return Err("unsupported emblem graveyard trigger subject".into()),
                        };
                        expect(&mut trigger, "Origin", "Battlefield")?;
                        expect(&mut trigger, "Destination", "Graveyard")?;
                        let mut delayed = sub(&mut trigger, "Execute", vars)?;
                        expect(&mut delayed, "DB", "DelayedTrigger")?;
                        expect(&mut delayed, "Mode", "Phase")?;
                        expect(&mut delayed, "Phase", "End Of Turn")?;
                        expect(&mut delayed, "RememberObjects", "TriggeredNewCardLKICopy")?;
                        let mut change = sub(&mut delayed, "Execute", vars)?;
                        expect(&mut change, "DB", "ChangeZone")?;
                        expect(&mut change, "Defined", "DelayTriggerRememberedLKI")?;
                        expect(&mut change, "Origin", "Graveyard")?;
                        expect(&mut change, "Destination", "Battlefield")?;
                        if event == EmblemTrigger::CreatureDies {
                            expect(&mut change, "GainControl", "True")?;
                        }
                        done(&delayed)?;
                        done(&change)?;
                        event
                    }
                    _ => return Err("unsupported emblem trigger".into()),
                };
                done(&trigger)?;
                EmblemAbility::Triggered(event)
            };
            let creatures = match f.remove("AILogic") {
                None | Some("Always") => 0,
                Some(logic) => logic
                    .strip_prefix("NeedCreatures:")
                    .ok_or("unsupported emblem AI")?
                    .parse()
                    .map_err(|_| "invalid emblem creature count")?,
            };
            let stackable = match f.remove("Stackable") {
                None | Some("True") => true,
                Some("False") => false,
                _ => return Err("invalid Stackable flag".into()),
            };
            f.remove("Image");
            Effect::Emblem {
                name,
                ability,
                creatures,
                stackable,
            }
        }
        "Animate" if f.get("ValidTgts") == Some(&"Artifact.nonCreature") => {
            for (key, value) in [
                ("ValidTgts", "Artifact.nonCreature"),
                ("TargetMin", "0"),
                ("TargetMax", "1"),
                ("Types", "Artifact,Creature"),
                ("Duration", "UntilYourNextTurn"),
                ("AILogic", "PTByCMC"),
            ] {
                expect(&mut f, key, value)?;
            }
            for stat in ["Power", "Toughness"] {
                if vars.get(take(&mut f, stat)?) != Some(&"Targeted$CardManaCost") {
                    return Err("expected animation stats equal to the target's mana value".into());
                }
            }
            Effect::AnimateArtifactByManaValue
        }
        "Animate" => {
            f.entry("Defined").or_insert("Self");
            let rule = super::animation::characteristics(&mut f)?;
            let prevent = if f.contains_key("SubAbility") {
                let mut effect = sub(&mut f, "SubAbility", vars)?;
                expect(&mut effect, "DB", "Effect")?;
                expect(&mut effect, "Duration", "UntilHostLeavesPlayOrEOT")?;
                let mut shield = sub(&mut effect, "ReplacementEffects", vars)?;
                expect(&mut shield, "Event", "DamageDone")?;
                expect(&mut shield, "Prevent", "True")?;
                expect(&mut shield, "ValidTarget", "Card.EffectSource")?;
                shield.remove("Description");
                done(&effect)?;
                done(&shield)?;
                true
            } else {
                false
            };
            Effect::Animate { rule, prevent }
        }
        "Pump" => pump(&mut f, vars)?,
        "Sacrifice" if f.get("SacValid") == Some(&"Artifact") => {
            expect(&mut f, "SacValid", "Artifact")?;
            expect(&mut f, "RememberSacrificed", "True")?;
            f.remove("StackDescription");
            let mut change = sub(&mut f, "SubAbility", vars)?;
            expect(&mut change, "DB", "ChangeZone")?;
            expect(&mut change, "ValidTgts", "Artifact.YouCtrl")?;
            expect(&mut change, "Origin", "Graveyard")?;
            expect(&mut change, "Destination", "Battlefield")?;
            if vars.get(take(&mut change, "ConditionCheckSVar")?) != Some(&"Remembered$Amount") {
                return Err("unsupported sacrifice condition".into());
            }
            change.remove("TgtPrompt");
            change.remove("StackDescription");
            let mut cleanup = sub(&mut change, "SubAbility", vars)?;
            expect(&mut cleanup, "DB", "Cleanup")?;
            expect(&mut cleanup, "ClearRemembered", "True")?;
            done(&cleanup)?;
            done(&change)?;
            Effect::SacrificeArtifactToReturn
        }
        "Sacrifice" => sacrifice(&mut f, vars)?,
        "ChangeZone" => {
            expect(&mut f, "Origin", "Hand")?;
            expect(&mut f, "Destination", "Battlefield")?;
            expect(&mut f, "ChangeNum", "1")?;
            let tribe = creature_type(
                take(&mut f, "ChangeType")?
                    .strip_prefix("Creature.")
                    .ok_or("unsupported deployment filter")?,
            )?;
            Effect::DeployCreature(tribe)
        }
        "Untap" => {
            expect(&mut f, "ValidTgts", "Land")?;
            expect(&mut f, "TargetMin", "2")?;
            expect(&mut f, "TargetMax", "2")?;
            Effect::UntapTwoLands
        }
        "PumpAll" if f.get("KW") == Some(&"Indestructible") => {
            expect(&mut f, "KW", "Indestructible")?;
            expect(
                &mut f,
                "ValidCards",
                "Artifact.YouCtrl,Planeswalker.YouCtrl",
            )?;
            let mut destroy = sub(&mut f, "SubAbility", vars)?;
            expect(&mut destroy, "DB", "DestroyAll")?;
            expect(&mut destroy, "ValidCards", "Permanent.nonLand")?;
            done(&destroy)?;
            Effect::ProtectArtifactsAndWalkersThenDestroyNonlands
        }
        "PumpAll" if f.get("Duration") == Some(&"UntilYourNextTurn") => {
            expect(&mut f, "ValidCards", "Creature.YouCtrl")?;
            expect(&mut f, "KW", "Lifelink")?;
            expect(&mut f, "Duration", "UntilYourNextTurn")?;
            Effect::LifelinkUntilNextTurn {
                power: take(&mut f, "NumAtt")?
                    .parse()
                    .map_err(|_| "invalid team power")?,
            }
        }
        "PumpAll" => {
            expect(&mut f, "ValidCards", "Creature.YouCtrl")?;
            expect(&mut f, "KW", "Trample")?;
            let power = take(&mut f, "NumAtt")?
                .parse()
                .map_err(|_| "unsupported team power")?;
            let toughness = take(&mut f, "NumDef")?
                .parse()
                .map_err(|_| "unsupported team toughness")?;
            Effect::Overrun { power, toughness }
        }
        "DealDamage" => {
            let target = match take(&mut f, "ValidTgts")? {
                "Any" => DamageTarget::Any,
                "Player,Planeswalker" => DamageTarget::PlayerOrWalker,
                "Creature" => DamageTarget::Creature,
                _ => return Err("unsupported loyalty damage target".into()),
            };
            let amount = match take(&mut f, "NumDmg")? {
                "X" if cost == Cost::RemoveX => Amount::PaidX,
                n => Amount::Fixed(n.parse().map_err(|_| "unsupported loyalty damage amount")?),
            };
            let splash = if let Some(sub) = f.remove("SubAbility") {
                expect(&mut f, "DamageMap", "True")?;
                let mut all = fields(vars.get(sub).ok_or("missing loyalty subability")?)?;
                expect(&mut all, "DB", "DamageAll")?;
                expect(
                    &mut all,
                    "ValidCards",
                    "Creature.ControlledBy TargetedOrController",
                )?;
                let n = take(&mut all, "NumDmg")?
                    .parse()
                    .map_err(|_| "unsupported loyalty sweep amount")?;
                let resolve = take(&mut all, "SubAbility")?;
                let mut end = fields(vars.get(resolve).ok_or("missing damage resolution")?)?;
                expect(&mut end, "DB", "DamageResolve")?;
                done(&end)?;
                done(&all)?;
                n
            } else {
                0
            };
            Effect::Damage {
                target,
                amount,
                splash,
            }
        }
        api => return Err(format!("unsupported loyalty ability {api}")),
    };
    done(&f)?;
    Ok(Ability {
        cost,
        effect,
        description: crate::ability::field(line, "SpellDescription").unwrap_or(""),
    })
}

pub(crate) fn twice(line: &str) -> Result<(), String> {
    let mut f = fields(line)?;
    expect(&mut f, "Mode", "NumLoyaltyAct")?;
    expect(&mut f, "ValidCard", "Card.Self")?;
    expect(&mut f, "Twice", "True")?;
    f.remove("Description");
    done(&f)
}

fn loyalty_roll<'a>(
    fields_of_roll: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<LoyaltyRoll<'a>, String> {
    let mut results = HashMap::new();
    for band in take(fields_of_roll, "ResultSubAbilities")?.split(',') {
        let (faces, name) = band.split_once(':').ok_or("invalid loyalty die range")?;
        if results.insert(faces.trim(), name.trim()).is_some() {
            return Err("duplicate loyalty die range".into());
        }
    }
    let mut branch = |faces| -> Result<_, String> {
        let name = results.remove(faces).ok_or("missing loyalty die result")?;
        let mut f = fields(vars.get(name).ok_or("missing loyalty die action")?)?;
        f.remove("SpellDescription");
        Ok(f)
    };
    let mut tokens = branch("1-2")?;
    let gain = roll_loyalty_counters(&mut tokens, "PutCounter")?;
    let mut make = sub(&mut tokens, "SubAbility", vars)?;
    expect(&mut make, "DB", "Token")?;
    expect(&mut make, "PumpKeywords", "Haste")?;
    expect(&mut make, "PumpDuration", "EOT")?;
    let token = token_effect(&mut make, vars)?;
    if token.opponent || !matches!(token.count, crate::game::TokenCount::Fixed(_)) {
        return Err("unsupported rolled token recipient or amount".into());
    }
    done(&make)?;
    done(&tokens)?;
    let mut recover = branch("3")?;
    let recover_loss = roll_loyalty_counters(&mut recover, "RemoveCounter")?;
    let mut move_card = sub(&mut recover, "SubAbility", vars)?;
    for (key, value) in [
        ("DB", "ChangeZone"),
        ("Origin", "Graveyard"),
        ("Destination", "Hand"),
        ("Mandatory", "True"),
        ("Hidden", "True"),
    ] {
        expect(&mut move_card, key, value)?;
    }
    move_card.remove("ChangeTypeDesc");
    let maximum = take(&mut move_card, "ChangeType")?
        .strip_prefix("Card.YouOwn+cmcLE")
        .and_then(|n| n.parse().ok())
        .ok_or("unsupported rolled graveyard choice")?;
    done(&move_card)?;
    done(&recover)?;
    let mut damage = branch("4-5")?;
    expect(&mut damage, "DB", "DealDamage")?;
    expect(&mut damage, "CardChoices", "Creature")?;
    expect(&mut damage, "PlayerChoices", "Player")?;
    let damage_var = take(&mut damage, "NumDmg")?;
    if vars.get(damage_var) != Some(&"Count$CardCounters.LOYALTY") {
        return Err("expected damage equal to loyalty".into());
    }
    let mut damage_counters = sub(&mut damage, "SubAbility", vars)?;
    let damage_loss = roll_loyalty_counters(&mut damage_counters, "RemoveCounter")?;
    let mut cleanup = sub(&mut damage_counters, "SubAbility", vars)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    done(&cleanup)?;
    done(&damage_counters)?;
    done(&damage)?;
    let mut extra = branch("6")?;
    let extra_gain = roll_loyalty_counters(&mut extra, "PutCounter")?;
    let mut effect = sub(&mut extra, "SubAbility", vars)?;
    for (key, value) in [
        ("DB", "Effect"),
        ("RememberObjects", "Self"),
        ("ExileOnMoved", "Battlefield"),
    ] {
        expect(&mut effect, key, value)?;
    }
    let mut limit = sub(&mut effect, "StaticAbilities", vars)?;
    for (key, value) in [
        ("Mode", "NumLoyaltyAct"),
        ("ValidCard", "Card.EffectSource"),
        ("OnlySourceAbs", "True"),
    ] {
        expect(&mut limit, key, value)?;
    }
    limit.remove("Description");
    let uses = take(&mut limit, "Additional")?
        .parse()
        .map_err(|_| "invalid additional loyalty activations")?;
    done(&limit)?;
    done(&effect)?;
    done(&extra)?;
    if !results.is_empty() {
        return Err("unsupported die face mapping".into());
    }
    Ok(LoyaltyRoll {
        tokens: (gain, token),
        recover: (recover_loss, maximum),
        damage_loss,
        extra: (extra_gain, uses),
    })
}

fn roll_loyalty_counters(f: &mut HashMap<&str, &str>, operation: &str) -> Result<u16, String> {
    expect(f, "DB", operation)?;
    expect(f, "CounterType", "LOYALTY")?;
    f.remove("CounterNum")
        .unwrap_or("1")
        .parse()
        .map_err(|_| "invalid rolled loyalty change".into())
}

pub(super) fn sub<'a>(
    f: &mut HashMap<&str, &'a str>,
    key: &str,
    vars: &HashMap<&str, &'a str>,
) -> Result<HashMap<&'a str, &'a str>, String> {
    fields(vars.get(take(f, key)?).ok_or("missing subability")?)
}
fn creature_type(s: &str) -> Result<&str, String> {
    if crate::game::animation::creature_type(s) {
        Ok(s)
    } else {
        Err("unsupported loyalty creature type".into())
    }
}

fn pump<'a>(
    f: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<Effect<'a>, String> {
    expect(f, "ValidTgts", "Creature.YouCtrl")?;
    expect(f, "KW", "Deathtouch & Lifelink")?;
    let mut counter = sub(f, "SubAbility", vars)?;
    expect(&mut counter, "DB", "PutCounter")?;
    expect(&mut counter, "Defined", "Targeted")?;
    expect(&mut counter, "CounterType", "P1P1")?;
    expect(&mut counter, "CounterNum", "1")?;
    expect(&mut counter, "ConditionDefined", "Targeted")?;
    expect(&mut counter, "ConditionCompare", "GE1")?;
    let tribe = creature_type(
        take(&mut counter, "ConditionPresent")?
            .strip_prefix("Card.")
            .ok_or("unsupported tribal counter")?,
    )?;
    done(&counter)?;
    Ok(Effect::TribalPump(tribe))
}

fn sacrifice<'a>(
    f: &mut HashMap<&str, &'a str>,
    vars: &HashMap<&str, &'a str>,
) -> Result<Effect<'a>, String> {
    expect(f, "Defined", "You")?;
    expect(f, "Optional", "True")?;
    expect(f, "RememberSacrificed", "True")?;
    let tribe = creature_type(take(f, "SacValid")?)?;
    let mut trigger = sub(f, "SubAbility", vars)?;
    expect(&mut trigger, "DB", "ImmediateTrigger")?;
    expect(&mut trigger, "ConditionDefined", "RememberedLKI")?;
    expect(&mut trigger, "ConditionPresent", "Creature")?;
    expect(&mut trigger, "ConditionCompare", "GE1")?;
    let mut burn = sub(&mut trigger, "Execute", vars)?;
    expect(&mut burn, "DB", "DealDamage")?;
    expect(&mut burn, "ValidTgts", "Any")?;
    let damage = take(&mut burn, "NumDmg")?
        .parse()
        .map_err(|_| "unsupported sacrifice damage")?;
    let mut gain = sub(&mut burn, "SubAbility", vars)?;
    expect(&mut gain, "DB", "GainLife")?;
    let life = take(&mut gain, "LifeAmount")?
        .parse()
        .map_err(|_| "unsupported sacrifice life")?;
    let mut cleanup = sub(&mut trigger, "SubAbility", vars)?;
    expect(&mut cleanup, "DB", "Cleanup")?;
    expect(&mut cleanup, "ClearRemembered", "True")?;
    for f in [&trigger, &burn, &gain, &cleanup] {
        done(f)?;
    }
    Ok(Effect::SacrificeForDrain {
        tribe,
        damage,
        life,
    })
}
