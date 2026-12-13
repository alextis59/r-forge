package forge.ai;

import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;

final class BeholdBlightTrace {
    private static String cards(Player player, ZoneType zone) {
        return String.join(",", player.getCardsIn(zone).stream().filter(c -> !c.isLand())
                .map(c -> c.getName() + (zone == ZoneType.Battlefield ? "(" + c.getCounters(CounterEnumType.M1M1) + ")" : ""))
                .sorted().toList());
    }

    private static void state(String mode, String step, Game game, Player caster, Player defender) {
        System.out.printf("TRACE behold-blight-%s-%s|%d|%d|%s|%s|%s|%s|%s|%s%n", mode, step,
                game.getStack().size(), caster.getLife(), cards(caster, ZoneType.Hand), cards(caster, ZoneType.Exile),
                cards(caster, ZoneType.Battlefield), cards(defender, ZoneType.Battlefield),
                cards(caster, ZoneType.Graveyard), cards(defender, ZoneType.Graveyard));
    }

    private static void counterTop(CastingTrace trace, String name, Game game, Player player) {
        var target = game.getStack().peekAbility();
        if (!trace.cast(trace.addCardToZone(name, player, ZoneType.Hand), player, a -> a.getTargets().add(target))) {
            throw new AssertionError(name);
        }
    }

    static void run(CastingTrace trace) {
        for (String mode : List.of("hand", "field", "counter", "stifle-leave", "missing", "stifle-blight", "respond", "three")) {
            Game game = trace.initAndCreateGame();
            Player caster = game.getPlayers().get(1), defender = game.getPlayers().get(0);
            caster.setTeam(1);
            defender.setTeam(0);
            caster.setLife(20, null);
            defender.setLife(20, null);
            trace.addCards("Swamp", 4, caster);
            trace.addCards("Island", 2, defender);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, caster);
            if (mode.equals("field")) {
                trace.addCard("Raging Goblin", caster);
            } else if (!mode.equals("missing")) {
                trace.addCardToZone("Raging Goblin", caster, ZoneType.Hand);
            }
            boolean blight = List.of("three", "respond", "stifle-blight").contains(mode);
            if (blight) trace.addCards("Blooming Stinger", 3, defender);
            boolean cast = trace.cast(trace.addCardToZone("Champion of the Weird", caster, ZoneType.Hand), caster, null);
            state(mode, "cast", game, caster, defender);
            if (cast == mode.equals("missing")) throw new AssertionError(mode);
            if (!cast) continue;

            if (mode.equals("counter")) counterTop(trace, "Counterspell", game, defender);
            trace.finishStack(game);
            state(mode, "resolved", game, caster, defender);
            if (mode.equals("counter")) continue;
            Card champion = caster.getCreaturesInPlay().stream()
                    .filter(c -> c.getName().equals("Champion of the Weird")).findFirst().orElseThrow();

            if (blight) {
                for (int i = 0; i < (mode.equals("three") ? 3 : 1); i++) {
                    var ability = champion.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.Blight)
                            .findFirst().orElseThrow();
                    ability.setActivatingPlayer(caster);
                    if (!((PlayerControllerAi) caster.getController()).playWithRollback(ability, a -> a.getTargets().add(defender))) {
                        throw new AssertionError(mode);
                    }
                    trace.finishSpyAction(game);
                    state(mode, "activated" + i, game, caster, defender);
                    if (mode.equals("respond")) game.getAction().moveToHand(defender.getCreaturesInPlay().getFirst(), null);
                    if (mode.equals("stifle-blight")) counterTop(trace, "Stifle", game, defender);
                    trace.finishStack(game);
                    state(mode, "blighted" + i, game, caster, defender);
                }
            } else {
                if (!trace.cast(trace.addCardToZone("Unsummon", defender, ZoneType.Hand), defender, a -> a.getTargets().add(champion))) {
                    throw new AssertionError(mode);
                }
                game.getStack().resolveStack();
                trace.finishSpyAction(game);
                state(mode, "left", game, caster, defender);
                if (mode.equals("stifle-leave")) counterTop(trace, "Stifle", game, defender);
                trace.finishStack(game);
                state(mode, "done", game, caster, defender);
            }
        }
    }
}
