package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;

final class CacheGrabTrace {
    private static String names(Player p, ZoneType z) {
        return String.join(",", p.getCardsIn(z).stream().map(Card::getName).sorted().toList());
    }

    private static void trace(String mode, String step, Game g, Player p) {
        long food = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.isToken() && c.getType().hasSubtype("Food")).count();
        System.out.printf("TRACE cache-grab-%s-%s|%d|%d|%d|%d|%s|%s|%s%n", mode, step,
            g.getStack().size(), p.getLife(), food, p.getCardsIn(ZoneType.Library).size(),
            names(p, ZoneType.Hand), names(p, ZoneType.Graveyard), names(p, ZoneType.Exile));
    }

    static void run(CastingTrace t) {
        for (String mode : List.of("creature", "controlled", "returned", "exiled", "empty", "no-hit", "counter",
                                  "speaker-paid", "speaker-declined", "speaker-empty-hand", "speaker-no-creature", "speaker-stifled")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            t.addCards("Forest", 4, p);
            t.addCards("Island", 2, q);
            boolean speaker = mode.startsWith("speaker-");
            if (speaker) {
                int hand = mode.equals("speaker-empty-hand") ? 0 : mode.equals("speaker-declined") ? 1 : 8;
                for (int i = 0; i < hand; i++) t.addCardToZone("Plains", p, ZoneType.Hand);
                t.addCardToZone("Island", p, ZoneType.Library);
                if (!mode.equals("speaker-no-creature")) t.addCardToZone("Grizzly Bears", p, ZoneType.Library);
            } else {
                if (mode.equals("controlled")) t.addCard("Universal Automaton", p);
                if (mode.equals("exiled")) t.addCard("Leyline of the Void", q);
                if (!mode.equals("empty")) {
                    for (int i = 0; i < 3; i++) t.addCardToZone("Lightning Bolt", p, ZoneType.Library);
                    String hit = switch (mode) {
                        case "returned", "exiled" -> "Universal Automaton";
                        case "no-hit" -> "Lightning Bolt";
                        default -> "Grizzly Bears";
                    };
                    t.addCardToZone(hit, p, ZoneType.Library);
                    t.addCardToZone("Forest", p, ZoneType.Library);
                }
                t.addCardToZone("Llanowar Elves", p, ZoneType.Graveyard);
            }
            t.finishSpyAction(g);
            Card card = t.addCardToZone(speaker ? "Formidable Speaker" : "Cache Grab", p, ZoneType.Hand);
            if (!t.cast(card, p, sa -> {})) throw new AssertionError(mode);
            trace(mode, "cast", g, p);
            if (speaker) {
                g.getStack().resolveStack();
                t.finishSpyAction(g);
                trace(mode, "trigger", g, p);
            }
            if (mode.equals("counter") || mode.equals("speaker-stifled")) {
                var target = g.getStack().peekAbility();
                Card counter = t.addCardToZone(speaker ? "Stifle" : "Counterspell", q, ZoneType.Hand);
                if (!t.cast(counter, q, sa -> sa.getTargets().add(target))) throw new AssertionError(mode);
            }
            t.finishStack(g);
            trace(mode, "done", g, p);
            if (mode.equals("returned")) {
                Card food = p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isToken).findFirst().orElseThrow();
                var sa = food.getSpellAbilities().stream().filter(a -> a.isActivatedAbility()).findFirst().orElseThrow();
                sa.setActivatingPlayer(p);
                if (!((PlayerControllerAi)p.getController()).playWithRollback(sa, null)) throw new AssertionError(mode);
                trace(mode, "sacrificed", g, p);
                t.finishStack(g);
                trace(mode, "life", g, p);
            }
        }
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
        t.addCard("Forest", p);
        Card host = t.addCard("Formidable Speaker", p), target = t.addCard("Island", q);
        target.setTapped(true);
        host.setSickness(true);
        var sa = host.getSpellAbilities().stream().filter(a -> a.isActivatedAbility()).findFirst().orElseThrow();
        sa.setActivatingPlayer(p);
        boolean sick = sa.canPlay();
        host.setSickness(false);
        System.out.printf("TRACE cache-grab-untap-legal|%b|%b|%b%n", sick, sa.canTarget(host), sa.canTarget(target));
        if (!((PlayerControllerAi)p.getController()).playWithRollback(sa, a -> { a.resetTargets(); a.getTargets().add(target); }))
            throw new AssertionError("untap another permanent");
        System.out.printf("TRACE cache-grab-untap-cost|%b|%b%n", host.isTapped(), target.isTapped());
        t.finishStack(g);
        System.out.printf("TRACE cache-grab-untap-result|%b|%b%n", host.isTapped(), target.isTapped());
    }
}
