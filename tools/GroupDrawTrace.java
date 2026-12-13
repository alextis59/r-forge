package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;

final class GroupDrawTrace {
    private static void trace(String step, Player p, Player q) {
        System.out.printf("TRACE group-draw-%s|%d/%d/%d|%d/%d/%d%n", step,
            p.getCardsIn(ZoneType.Hand).size(), p.getCardsIn(ZoneType.Library).size(), p.getCardsIn(ZoneType.Graveyard).size(),
            q.getCardsIn(ZoneType.Hand).size(), q.getCardsIn(ZoneType.Library).size(), q.getCardsIn(ZoneType.Graveyard).size());
    }

    static void run(CastingTrace t) {
        String[] cases = {"zero","one","two","three","separate","separate-one","full-hand","two-sphinxes","opponent",
            "collector-one","collector-many","opposing-effects","reverse-seats","both-sides","two-collectors",
            "draw-limit","limit-split","dredge","warp","outcome"};
        for (String mode : cases) {
            Game g = t.initAndCreateGame();
            int first = mode.equals("reverse-seats") ? 1 : 0;
            Player p = g.getPlayers().get(first), q = g.getPlayers().get(1-first);
            p.setTeam(0); q.setTeam(1);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p);
            for (int i=0; i<20; i++) {
                t.addCardToZone("Forest",p,ZoneType.Library);
                t.addCardToZone("Island",q,ZoneType.Library);
            }
            boolean onlyCollector = mode.startsWith("collector-") || mode.equals("two-collectors") || mode.equals("limit-split") || mode.equals("outcome");
            if (!onlyCollector && !mode.equals("warp")) t.addCard("Quantum Riddler",mode.equals("opponent") ? q : p);
            if (mode.equals("two-sphinxes")) t.addCard("Quantum Riddler",p);
            if (onlyCollector || mode.equals("opposing-effects") || mode.equals("reverse-seats") || mode.equals("both-sides")) t.addCard("Alms Collector",q);
            if (mode.equals("both-sides")) t.addCard("Quantum Riddler",q);
            if (mode.equals("two-collectors")) t.addCard("Alms Collector",q);
            if (mode.equals("draw-limit") || mode.equals("limit-split")) {
                t.addCard("Narset, Parter of Veils",q).addCounterInternal(CounterEnumType.LOYALTY,5,q,false,null,null);
            }
            if (mode.equals("dredge")) t.addCardToZone("Greater Mossdog",p,ZoneType.Graveyard);
            if (mode.equals("full-hand")) t.addCardToZone("Forest",p,ZoneType.Hand);
            if (mode.equals("full-hand") || mode.equals("separate-one")) t.addCardToZone("Forest",p,ZoneType.Hand);
            g.getAction().checkStateEffects(true);
            if (mode.equals("warp")) {
                t.addCards("Island",2,p);
                Card c = t.addCardToZone("Quantum Riddler",p,ZoneType.Hand);
                var sa = c.getSpellAbilities().stream().filter(a -> a.isWarp()).findFirst().orElseThrow();
                sa.setActivatingPlayer(p);
                if (!((PlayerControllerAi)p.getController()).playWithRollback(sa,null)) throw new AssertionError(mode);
                t.finishStack(g);
            } else if (mode.equals("outcome")) {
                t.addCards("Island",4,p);
                var bears = t.addCards("Grizzly Bears",2,p);
                Card spell = t.addCardToZone("Paradoxical Outcome",p,ZoneType.Hand);
                if (!t.cast(spell,p,sa -> bears.forEach(c -> sa.getTargets().add(c)))) throw new AssertionError(mode);
                t.finishStack(g);
            } else if (mode.startsWith("separate")) {
                p.drawCards(1);
                trace(mode + "-first",p,q);
                p.drawCards(1);
            } else {
                int count = switch (mode) {
                    case "zero" -> 0;
                    case "one","collector-one","dredge" -> 1;
                    case "three","collector-many","draw-limit","limit-split" -> 3;
                    default -> 2;
                };
                if (mode.equals("limit-split")) p.drawCards(1);
                p.drawCards(count);
            }
            trace(mode,p,q);
        }
        for (boolean hasHit : new boolean[]{true,false}) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1);
            Card narset = t.addCard("Narset, Parter of Veils",p);
            narset.setCounters(CounterEnumType.LOYALTY,5);
            for (String name : new String[]{hasHit ? "Ponder" : "Island", "Forest", "Grizzly Bears", "Island", "Lightning Bolt"}) {
                t.addCardToZone(name,p,ZoneType.Library);
            }
            t.finishSpyAction(g);
            var ability = narset.getSpellAbilities().stream().filter(a -> a.isPwAbility()).findFirst().orElseThrow();
            ability.setActivatingPlayer(p);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(ability,null)) throw new AssertionError("Narset");
            t.finishStack(g);
            var library = p.getCardsIn(ZoneType.Library);
            System.out.printf("TRACE group-narset-%s|%d|%s|%s|%s%n", hasHit,
                narset.getCounters(CounterEnumType.LOYALTY),
                String.join(",",p.getCardsIn(ZoneType.Hand).stream().map(Card::getName).toList()),
                library.getFirst().getName(),String.join(",",library.stream().skip(1).map(Card::getName).sorted().toList()));
        }
    }
}
