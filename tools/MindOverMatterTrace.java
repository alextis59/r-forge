package forge.ai;

import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;

final class MindOverMatterTrace {
    private static void trace(String mode, String step, Game g, Player p, Card target) {
        Card live = g.getCardState(target, null);
        String state = live != null && live.isInPlay() && target.equalsWithGameTimestamp(live)
                ? Boolean.toString(live.isTapped()) : "gone";
        System.out.printf("TRACE mind-%s-%s|%d|%d|%d|%s%n", mode, step, g.getStack().size(),
                p.getCardsIn(ZoneType.Hand).size(), p.getCardsIn(ZoneType.Graveyard).size(), state);
    }

    static void run(CastingTrace t) {
        for (String mode : List.of("enemy", "own", "untap", "leave-tapped", "untap-in-response", "fizzle", "source-gone", "counter")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20, null); q.setLife(20, null);
            Card host = t.addCard("Mind Over Matter", p);
            t.addCardToZone("Plains", p, ZoneType.Hand);
            t.addCard("Island", q);
            boolean own = List.of("own", "untap", "untap-in-response").contains(mode);
            Card target = t.addCard(own ? "Tolarian Academy" : "Memnite", own ? p : q);
            if (mode.equals("untap") || mode.equals("leave-tapped")) target.setTapped(true);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
            t.finishSpyAction(g); trace(mode, "ready", g, p, target);
            SpellAbility sa = host.getSpellAbilities().stream().filter(a -> a.getApi() == ApiType.TapOrUntap).findFirst().orElseThrow();
            sa.setActivatingPlayer(p);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(sa, a -> a.getTargets().add(target))) throw new AssertionError(mode);
            t.finishSpyAction(g); trace(mode, "paid", g, p, target);
            if (mode.equals("untap") || mode.equals("untap-in-response")) {
                if (mode.equals("untap-in-response")) {
                    var mana = target.getManaAbilities().get(0);
                    mana.setActivatingPlayer(p);
                    if (!((PlayerControllerAi)p.getController()).playWithRollback(mana, a -> {})) throw new AssertionError(mode);
                }
                // A player can choose Untap at resolution. All other prompts use Forge's stock AI.
                p.dangerouslySetController(new PlayerControllerAi(g, p, p.getLobbyPlayer()) {
                    @Override public boolean chooseBinary(SpellAbility a, String message, BinaryChoiceType kind, Boolean def) {
                        return kind == BinaryChoiceType.TapOrUntap ? false : super.chooseBinary(a, message, kind, def);
                    }
                });
            } else if (mode.equals("fizzle")) g.getAction().moveToHand(target, null);
            else if (mode.equals("source-gone")) g.getAction().moveToHand(host, null);
            else if (mode.equals("counter")) {
                var onStack = g.getStack().peekAbility();
                if (!t.cast(t.addCardToZone("Stifle", q, ZoneType.Hand), q, a -> a.getTargets().add(onStack))) throw new AssertionError(mode);
            }
            t.finishSpyAction(g); trace(mode, "response", g, p, target);
            t.finishStack(g); trace(mode, "resolved", g, p, target);
        }
    }
}
