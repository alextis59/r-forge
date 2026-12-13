use super::{done, expect, fields};
use crate::game::player_ability::{Ability, Effect};
use std::collections::HashMap;

pub(crate) fn compile(raw: &str, vars: &HashMap<&str, &str>) -> Result<Ability, String> {
    let mut root = fields(raw)?;
    for (field, value) in [
        ("AB", "Repeat"),
        ("Cost", "XMin1 X T"),
        ("ValidTgts", "Opponent"),
        ("MaxRepeat", "MaxRepeats"),
        ("RepeatSubAbility", "DBCleanBeforeRepeat"),
        ("RepeatCheckSVar", "AccumulatedMilled"),
        ("RepeatSVarCompare", "LTX"),
        ("AILogic", "MaxXAtOppEOT"),
        ("SubAbility", "DBSacHelm"),
    ] {
        expect(&mut root, field, value)?;
    }
    root.remove("SpellDescription");
    root.remove("StackDescription");
    done(&root)?;

    // Validate the action chain so changes to the loop or its stopping conditions are reported.
    for (name, script) in [
        (
            "DBCleanBeforeRepeat",
            "DB$ Cleanup | ClearRemembered$ True | SubAbility$ DBMill",
        ),
        (
            "DBMill",
            "DB$ Mill | NumCards$ 1 | RememberMilled$ True | Defined$ Targeted | SubAbility$ DBAccumulateX",
        ),
        (
            "DBAccumulateX",
            "DB$ StoreSVar | SVar$ AccumulatedMilled | Type$ CountSVar | Expression$ AccumulatedMilled/Plus.1 | ConditionCheckSVar$ MilledCard | ConditionSVarCompare$ EQ1 | SubAbility$ DBMilledCreature",
        ),
        (
            "DBMilledCreature",
            "DB$ StoreSVar | SVar$ AccumulatedMilled | Type$ Calculate | Expression$ X | ConditionCheckSVar$ MilledCreature | ConditionSVarCompare$ EQ1 | SubAbility$ DBEmptyLibrary",
        ),
        (
            "DBEmptyLibrary",
            "DB$ StoreSVar | SVar$ AccumulatedMilled | Type$ Calculate | Expression$ X | ConditionCheckSVar$ TargetedLibrary | ConditionSVarCompare$ EQ0",
        ),
        (
            "DBSacHelm",
            "DB$ Sacrifice | ConditionCheckSVar$ MilledCreature | ConditionSVarCompare$ EQ1 | SubAbility$ DBStealCreature",
        ),
        (
            "DBStealCreature",
            "DB$ ChangeZone | Defined$ Remembered | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | SubAbility$ DBResetCounter | ConditionCheckSVar$ MilledCreature | ConditionSVarCompare$ EQ1",
        ),
        (
            "DBResetCounter",
            "DB$ StoreSVar | SVar$ AccumulatedMilled | Type$ Number | Expression$ 0 | SubAbility$ DBCleanup",
        ),
        ("DBCleanup", "DB$ Cleanup | ClearRemembered$ True"),
    ] {
        let actual = vars
            .get(name)
            .ok_or_else(|| format!("missing repeat step {name}"))?;
        if fields(actual)? != fields(script)? {
            return Err(format!("unsupported repeat step {name}"));
        }
    }
    for (name, count) in [
        ("TargetedLibrary", "TargetedPlayer$CardsInLibrary"),
        ("MaxRepeats", "TargetedPlayer$CardsInLibrary/Plus.2"),
        (
            "MilledCreature",
            "Count$ValidGraveyard Creature.IsRemembered",
        ),
        ("MilledCard", "Count$ValidGraveyard Card.IsRemembered"),
        ("AccumulatedMilled", "Number$0"),
        ("X", "Count$xPaid"),
    ] {
        if vars.get(name) != Some(&count) {
            return Err(format!("unsupported repeat count {name}"));
        }
    }
    Ok(Ability {
        mana: "X".parse()?,
        effect: Effect::MillUntilCreature,
        own_turn: false,
        opponent_only: true,
        blight_cost: None,
    })
}
