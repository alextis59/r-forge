package forge.ai;

import forge.ai.simulation.ComboPlan;
import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.cost.CostExile;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;

final class AtogTrace {
    private static void trace(String mode, String step, Game g, Player p, ComboPlan plan) {
        Card atog = p.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.getName().equals("Psychatog")).findFirst().orElse(null);
        String stats = atog == null ? "gone" : atog.getNetPower() + "/" + atog.getNetToughness();
        System.out.printf("TRACE atog-%s-%s|%d|%s|%d|%d|%d|%d%n", mode, step, g.getStack().size(),
                stats, p.getCardsIn(ZoneType.Hand).size(), p.getCardsIn(ZoneType.Graveyard).size(),
                p.getCardsIn(ZoneType.Exile).size(), plan.term(p));
    }

    private static void activate(CastingTrace t, Game g, Player p, Card body, boolean graveyard) {
        var ability = body.getSpellAbilities().stream().filter(a -> a.isActivatedAbility()
                && a.getApi() == ApiType.Pump && a.getPayCosts().hasSpecificCostType(CostExile.class) == graveyard)
                .findFirst().orElseThrow();
        ability.setActivatingPlayer(p);
        if (!((PlayerControllerAi)p.getController()).playWithRollback(ability, null)) {
            throw new AssertionError("Psychatog payment");
        }
        t.finishSpyAction(g);
    }

    static void run(CastingTrace t) {
        for (boolean madness : List.of(false, true)) choices(t, madness);
        necratog(t);
        for (String mode : List.of("resolve", "counter", "bounce")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), foe = g.getPlayers().get(0);
            p.setTeam(1); foe.setTeam(0); p.setLife(20, null); foe.setLife(20, null);
            for (int i = 0; i < 10; i++) t.addCardToZone("Giant Growth", p, ZoneType.Library);
            t.addCardToZone("Wild Mongrel", p, ZoneType.Library);
            t.addCardToZone("Psychatog", p, ZoneType.Library);
            t.addCardToZone("Psychatog", p, ZoneType.Library);
            t.fillLibrary(foe, 4);
            t.addCard("Island", foe);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            ComboPlan plan = ComboPlan.scan(p);
            if (!plan.has(ComboPlan.Kind.ATOG)) throw new AssertionError("missing Atog plan");
            for (int i = 0; i < 3; i++) t.addCardToZone("Island", p, ZoneType.Graveyard);
            trace(mode, "before", g, p, plan);
            Card body = t.addCard("Psychatog", p);
            t.addCardToZone("Island", p, ZoneType.Hand);
            t.finishSpyAction(g);
            trace(mode, "ready", g, p, plan);
            activate(t, g, p, body, false);
            trace(mode, "discarded", g, p, plan);
            activate(t, g, p, body, true);
            trace(mode, "exiled", g, p, plan);
            if (!mode.equals("resolve")) {
                var top = g.getStack().peekAbility();
                boolean counter = mode.equals("counter");
                Card response = t.addCardToZone(counter ? "Stifle" : "Unsummon", foe, ZoneType.Hand);
                if (!t.cast(response, foe, a -> {
                    if (counter) a.getTargets().add(top); else a.getTargets().add(body);
                })) throw new AssertionError(mode);
                g.getStack().resolveStack(); t.finishSpyAction(g);
                trace(mode, "response", g, p, plan);
            }
            int i = 0;
            while (!g.getStack().isEmpty()) {
                g.getStack().resolveStack(); t.finishSpyAction(g);
                trace(mode, "resolved" + i++, g, p, plan);
            }
        }
    }

    private static void necratog(CastingTrace t) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), foe = g.getPlayers().get(0);
        p.setTeam(1); foe.setTeam(0); p.setLife(20, null); foe.setLife(20, null);
        t.fillLibrary(p, 4); t.fillLibrary(foe, 4);
        Card body = t.addCard("Necratog", p);
        for (String name : List.of("Grizzly Bears","Hill Giant","Forest")) t.addCardToZone(name, p, ZoneType.Graveyard);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
        t.finishSpyAction(g);
        for (int step = 0; step < 5; step++) {
            if (step == 1 || step == 2) activate(t, g, p, body, true);
            if (step >= 3) { g.getStack().resolveStack(); t.finishSpyAction(g); }
            String exiled = p.getCardsIn(ZoneType.Exile).stream().map(Card::getName).sorted()
                    .collect(java.util.stream.Collectors.joining(","));
            System.out.printf("TRACE necratog-%d|%d|%d/%d|%d|%s%n", step, g.getStack().size(),
                    body.getNetPower(), body.getNetToughness(), p.getCardsIn(ZoneType.Graveyard).size(), exiled);
        }
    }

    private static void choices(CastingTrace t, boolean madness) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), foe = g.getPlayers().get(0);
        p.setTeam(1); foe.setTeam(0); p.setLife(20, null); foe.setLife(20, null);
        for (int i = 0; i < 10; i++) t.addCardToZone("Giant Growth", p, ZoneType.Library);
        for (int i = 0; i < 3; i++) t.addCardToZone("Psychatog", p, ZoneType.Library);
        if (madness) for (int i = 0; i < 4; i++) t.addCardToZone("Basking Rootwalla", p, ZoneType.Library);
        var pool = new java.util.ArrayList<Card>();
        for (String name : List.of("Grizzly Bears","Island","Basking Rootwalla","Psychatog","Giant Growth","Giant Growth","Forest")) {
            pool.add(t.addCardToZone(name, foe, ZoneType.Library));
        }
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
        ComboPlan plan = ComboPlan.scan(p);
        if (plan.has(ComboPlan.Kind.MADNESS) != madness || !plan.has(ComboPlan.Kind.ATOG)) throw new AssertionError("deck scan");
        for (int step = 0; step < 7; step++) {
            if (step == 1) t.addCardToZone("Basking Rootwalla", p, ZoneType.Hand);
            if (step == 2) t.addCardToZone("Psychatog", p, ZoneType.Hand);
            if (step == 3 || step == 4) t.addCardToZone("Island", p, ZoneType.Hand);
            if (step == 5) t.addCardToZone("Swamp", p, ZoneType.Hand);
            if (step == 6) t.addCard("Forest", p);
            t.finishSpyAction(g);
            var picks = plan.tutorPicks(p, pool, 3);
            String names = picks.stream().map(Card::getName).collect(java.util.stream.Collectors.joining(","));
            System.out.printf("TRACE atog-choices-%s-%d|%d|%d|%s%n", madness, step, plan.term(p),
                    plan.handBonus(p.getCardsIn(ZoneType.Hand)), names);
        }
    }

    static long benchmark(CastingTrace t) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), foe = g.getPlayers().get(0);
        p.setTeam(1); foe.setTeam(0); p.setLife(20, null); foe.setLife(20, null);
        t.fillLibrary(p, 4); t.fillLibrary(foe, 4);
        Card body = t.addCard("Psychatog", p);
        for (int i = 0; i < 2; i++) {
            t.addCardToZone("Island", p, ZoneType.Hand);
            t.addCardToZone("Island", p, ZoneType.Graveyard);
        }
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
        t.finishSpyAction(g);
        long start = System.nanoTime();
        for (int i = 0; i < 4; i++) {
            activate(t, g, p, body, i >= 2);
            t.finishStack(g);
        }
        long elapsed = System.nanoTime() - start;
        if (body.getNetPower() != 5 || body.getNetToughness() != 6 || !g.getStack().isEmpty()
                || !p.getCardsIn(ZoneType.Hand).isEmpty() || !p.getCardsIn(ZoneType.Graveyard).isEmpty()
                || p.getCardsIn(ZoneType.Exile).size() != 4) throw new AssertionError("Atog benchmark result");
        return elapsed;
    }
}
