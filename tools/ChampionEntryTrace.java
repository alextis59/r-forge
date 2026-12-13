package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;

final class ChampionEntryTrace {
    private static void state(String mode, String step, Game game, Player caster, Player defender) {
        var grave = defender.getCardsIn(ZoneType.Graveyard).stream().map(Card::getName).sorted().toList();
        var hand = caster.getCardsIn(ZoneType.Hand).stream().map(Card::getName).sorted().toList();
        System.out.printf("TRACE champion-entry-%s-%s|%d|%d|%d|%s|%s%n", mode, step, game.getStack().size(),
                defender.getLife(), caster.getCardsIn(ZoneType.Library).size(), String.join(",", hand), String.join(",", grave));
    }

    static void run(CastingTrace trace) {
        for (String mode : List.of("ordinary", "growth", "last-known", "stifle", "unrelated", "opponent",
                "perfect", "perfect-counter", "perfect-enemy")) {
            Game game = trace.initAndCreateGame();
            Player caster = game.getPlayers().get(1), defender = game.getPlayers().get(0);
            caster.setTeam(1); defender.setTeam(0);
            caster.setLife(20, null); defender.setLife(20, null);
            trace.addCards("Mountain", 4, caster); trace.addCards("Forest", 4, caster); trace.addCards("Island", 5, caster);
            trace.addCards("Island", 6, defender);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, caster);
            for (int i = 0; i < 6; i++) trace.addCardToZone("Plains", caster, ZoneType.Library);
            boolean perfect = mode.startsWith("perfect");
            String name = perfect ? "Champions of the Perfect" : "Champion of the Path";
            trace.addCardToZone(perfect ? "Llanowar Elves" : "Fire Elemental", caster, ZoneType.Hand);
            if (!trace.cast(trace.addCardToZone(name, caster, ZoneType.Hand), caster, null)) throw new AssertionError(mode);
            trace.finishStack(game);
            boolean enemy = mode.equals("opponent") || mode.equals("perfect-enemy");
            Player entrant = enemy ? defender : caster;
            if (enemy) game.getPhaseHandler().devModeSet(PhaseType.MAIN1, defender);
            if (!trace.cast(trace.addCardToZone(mode.equals("unrelated") ? "Grizzly Bears" : "Air Elemental", entrant, ZoneType.Hand), entrant, null)) {
                throw new AssertionError(mode);
            }
            trace.finishSpyAction(game);
            state(mode, "cast", game, caster, defender);
            if (mode.equals("perfect-counter")) {
                var target = java.util.stream.StreamSupport.stream(game.getStack().spliterator(), false)
                        .map(i -> i.getSpellAbility()).filter(a -> a.isSpell()).findFirst().orElseThrow();
                if (!trace.cast(trace.addCardToZone("Counterspell", defender, ZoneType.Hand), defender, a -> a.getTargets().add(target))) {
                    throw new AssertionError(mode);
                }
            }
            game.getStack().resolveStack(); trace.finishSpyAction(game);
            state(mode, "first", game, caster, defender);
            if (mode.equals("stifle")) {
                var trigger = game.getStack().peekAbility();
                if (!trace.cast(trace.addCardToZone("Stifle", defender, ZoneType.Hand), defender, a -> a.getTargets().add(trigger))) {
                    throw new AssertionError(mode);
                }
            } else if (mode.equals("growth") || mode.equals("last-known")) {
                Card body = entrant.getCreaturesInPlay().stream().filter(c -> c.getName().equals("Air Elemental")).findFirst().orElseThrow();
                if (!trace.cast(trace.addCardToZone("Giant Growth", caster, ZoneType.Hand), caster, a -> a.getTargets().add(body))) {
                    throw new AssertionError(mode);
                }
                game.getStack().resolveStack(); trace.finishSpyAction(game);
                if (mode.equals("last-known") &&
                    !trace.cast(trace.addCardToZone("Unsummon", defender, ZoneType.Hand), defender, a -> a.getTargets().add(body))) {
                    throw new AssertionError(mode);
                }
            }
            trace.finishStack(game);
            state(mode, "done", game, caster, defender);
        }
    }
}
