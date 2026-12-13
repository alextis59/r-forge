package forge.ai;

import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.stream.Collectors;

final class RecoveryTrace {
    private static String names(Player p, ZoneType z) {
        var stream = p.getCardsIn(z).stream().map(Card::getName);
        if (z != ZoneType.Library) stream = stream.sorted();
        return stream.collect(Collectors.joining(","));
    }

    private static void trace(String label, String step, Game g, Player p, Player q, Card host) {
        String status = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getId() == host.getId())
                .map(c -> c.isTapped() ? "tapped" : "ready").findFirst().orElse("gone");
        long tapped = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.getType().isBasicLand() && c.isTapped()).count();
        System.out.printf("TRACE recovery-%s-%s|%d|%d|%s|%d|%s|%s|%s|%s|%s|%s|%s%n", label, step,
                g.getStack().size(), p.getLife(), status, tapped, names(p, ZoneType.Hand), names(p, ZoneType.Graveyard),
                names(p, ZoneType.Exile), names(p, ZoneType.Library), names(q, ZoneType.Graveyard), names(q, ZoneType.Exile), names(q, ZoneType.Library));
    }

    private static boolean activate(Player player, Card host, Card target) {
        for (SpellAbility base : host.getSpellAbilities()) {
            if (base.getApi() != ApiType.ChangeZone || !base.isActivatedAbility()) continue;
            base.setActivatingPlayer(player);
            for (SpellAbility a : forge.game.GameActionUtil.getAdditionalCostSpell(base)) {
                if (target != null && !a.canTarget(target)) continue;
                if (((PlayerControllerAi) player.getController()).playWithRollback(a, sa -> {
                    sa.resetTargets();
                    if (target != null) sa.getTargets().add(target);
                })) return true;
            }
        }
        return false;
    }

    private static void sunriseState(String spell, boolean counter, String step, Game g, Player p, Player q) {
        System.out.printf("TRACE sunrise-%s-%b-%s|%d|%s|%s|%s|%s|%s|%s%n", spell, counter, step,
                g.getStack().size(), names(p, ZoneType.Battlefield), names(p, ZoneType.Graveyard), names(p, ZoneType.Hand),
                names(q, ZoneType.Battlefield), names(q, ZoneType.Graveyard), names(p, ZoneType.Library));
    }

    private static void sunrise(CastingTrace t, String spell, boolean counter) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0);
        p.setLife(20, null); q.setLife(20, null);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
        t.addCards("Plains", 4, p);
        t.addCard("Island", q);
        t.addCardToZone("Mountain", p, ZoneType.Library);
        g.getAction().moveToGraveyard(t.addCard("Wastes", p), null);
        p.getZone(ZoneType.Graveyard).resetCardsAddedThisTurn();
        t.addCardToZone("Sol Ring", p, ZoneType.Graveyard);
        g.getAction().moveToGraveyard(t.addCard("Jace Beleren", p), null);
        g.getAction().moveToGraveyard(t.addCard("Grizzly Bears", q), null);
        Card host = t.addCard("Conjurer's Bauble", p);
        if (!t.cast(t.addCardToZone(spell, p, ZoneType.Hand), p, null) || !activate(p, host, null))
            throw new AssertionError("Sunrise and Bauble");
        sunriseState(spell, counter, "paid", g, p, q);
        if (counter) {
            var top = g.getStack().peekAbility();
            if (!t.cast(t.addCardToZone("Stifle", q, ZoneType.Hand), q, a -> a.getTargets().add(top)))
                throw new AssertionError("Stifle");
        }
        g.getStack().resolveStack(); t.finishSpyAction(g);
        sunriseState(spell, counter, "response", g, p, q);
        t.finishStack(g);
        sunriseState(spell, counter, "done", g, p, q);
    }

    private static void restInPeaceState(String response, String step, Game g, Player p, Player q) {
        System.out.printf("TRACE rest-in-peace-%s-%s|%d|%s|%s|%s|%s|%s|%s%n", response, step,
                g.getStack().size(), names(p, ZoneType.Battlefield), names(q, ZoneType.Battlefield),
                names(p, ZoneType.Graveyard), names(q, ZoneType.Graveyard), names(p, ZoneType.Exile), names(q, ZoneType.Exile));
    }

    private static void restInPeace(CastingTrace t, String response) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
        t.addCards("Plains", 2, p);
        t.addCard("Plains", q); t.addCard("Island", q);
        Card creature = t.addCard("Ornithopter", q);
        t.addCardToZone("Grizzly Bears", p, ZoneType.Graveyard);
        t.addCardToZone("Mountain", q, ZoneType.Graveyard);
        Card spell = t.addCardToZone("Rest in Peace", p, ZoneType.Hand);
        if (!t.cast(spell, p, null)) throw new AssertionError("Rest in Peace");
        g.getStack().resolveStack(); t.finishSpyAction(g);
        g.getAction().moveToGraveyard(creature, null);
        restInPeaceState(response, "entered", g, p, q);
        if (!response.equals("pass")) {
            var top = g.getStack().peekAbility();
            var enchantment = g.getCardState(spell);
            if (!t.cast(t.addCardToZone(response, q, ZoneType.Hand), q, a -> {
                a.resetTargets();
                if (response.equals("Stifle")) a.getTargets().add(top);
                else a.getTargets().add(enchantment);
            })) throw new AssertionError(response);
            g.getStack().resolveStack(); t.finishSpyAction(g);
            restInPeaceState(response, "answered", g, p, q);
        }
        t.finishStack(g);
        restInPeaceState(response, "done", g, p, q);
    }

    private static void wakeState(String scenario, String step, int x, String targets, Game g, Player p, Player q) {
        long tapped = p.getCardsIn(ZoneType.Battlefield).stream().filter(Card::isTapped).count();
        System.out.printf("TRACE wake-%s-%s|%d|%s|%d|%d|%s|%s|%s|%s|%s%n", scenario, step, x, targets,
                g.getStack().size(), tapped, names(p, ZoneType.Battlefield), names(q, ZoneType.Battlefield),
                names(p, ZoneType.Hand), names(q, ZoneType.Hand), names(p, ZoneType.Graveyard));
    }

    private static void distortingWake(CastingTrace t, String scenario) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
        t.addCards("Island", 6, p);
        Card thopter = t.addCard("Ornithopter", p);
        Card bear = t.addCard("Runeclaw Bear", q);
        t.addCard("Colossal Dreadmaw", q);
        Card wake = t.addCardToZone("Distorting Wake", p, ZoneType.Hand);
        SpellAbility sa = wake.getFirstSpellAbility();
        sa.setActivatingPlayer(p);
        if (scenario.equals("ai")) {
            if (!SpellApiToAi.Converter.get(sa).canPlayWithSubs(p, sa).willingToPlay())
                throw new AssertionError("AI declined Distorting Wake");
        } else {
            sa.setXManaCostPaid(scenario.equals("zero") ? 0 : 2);
            if (!scenario.equals("zero")) {
                sa.getTargets().add(thopter);
                sa.getTargets().add(bear);
            }
        }
        int x = sa.getXManaCostPaid();
        var targets = new java.util.ArrayList<>(sa.getTargets().getTargetCards());
        String names = targets.stream().map(Card::getName).sorted().collect(Collectors.joining(","));
        if (!((PlayerControllerAi) p.getController()).playWithRollback(sa, chosen -> {
            chosen.resetTargets();
            chosen.setXManaCostPaid(x);
            targets.forEach(c -> chosen.getTargets().add(c));
        })) throw new AssertionError("Distorting Wake " + scenario);
        wakeState(scenario, "paid", x, names, g, p, q);
        if (scenario.equals("one-left") || scenario.equals("none-left")) {
            g.getAction().moveToGraveyard(thopter, null);
            if (scenario.equals("none-left")) g.getAction().moveToGraveyard(bear, null);
        }
        t.finishStack(g);
        wakeState(scenario, "done", x, names, g, p, q);
    }

    static void run(CastingTrace t, Path fixtures) throws Exception {
        deathRecovery(t);
        typedFetch(t);
        for (String line : Files.readAllLines(fixtures)) {
            if (line.startsWith("#")) continue;
            String[] f = line.split("\t");
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            p.setLife(20, null); q.setLife(20, null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            Card host = t.addCard(f[1], p);
            host.setSickness(false);
            if (!f[5].equals("-")) for (String n : f[5].split("\\|")) t.addCard(n, p);
            t.addCard("Island", q); t.addCards("Swamp", 3, q);
            t.addCardToZone("Mountain", p, ZoneType.Library);
            Card target = f[2].equals("-") ? null : t.addCardToZone(f[2], f[3].equals("self") ? p : q, ZoneType.Graveyard);
            t.finishSpyAction(g);
            if (!activate(p, host, target)) throw new AssertionError("unpaid recovery " + f[0]);
            trace(f[0], "paid", g, p, q, host);
            if (!f[4].equals("-")) {
                var top = g.getStack().peekAbility();
                if (!t.cast(t.addCardToZone(f[4], q, ZoneType.Hand), q, a -> {
                    a.resetTargets();
                    switch (f[4]) {
                        case "Stifle" -> a.getTargets().add(top);
                        case "Coffin Purge" -> a.getTargets().add(target);
                        case "Murder" -> a.getTargets().add(host);
                        default -> throw new IllegalArgumentException(f[4]);
                    }
                })) throw new AssertionError("unpaid recovery response " + f[0]);
                g.getStack().resolveStack(); t.finishSpyAction(g);
                trace(f[0], "answered", g, p, q, host);
            }
            t.finishStack(g);
            trace(f[0], "done", g, p, q, host);
        }
        for (String spell : java.util.List.of("Second Sunrise", "Faith's Reward")) {
            for (boolean counter : new boolean[]{false, true}) sunrise(t, spell, counter);
        }
        for (String response : java.util.List.of("pass", "Stifle", "Disenchant")) restInPeace(t, response);
        for (String scenario : java.util.List.of("all-legal", "one-left", "none-left", "zero", "ai")) distortingWake(t, scenario);
    }

    private static void deathRecovery(CastingTrace t) {
        for (String[] row : new String[][] {
                {"self", "Golgari Thug", ""}, {"other", "Myr Retriever", "Memnite"},
                {"spell", "Living Lightning", "Shock"}, {"battlefield", "Driver of the Dead", "Grizzly Bears"},
                {"vanished", "Living Lightning", "Shock"}, {"no-other", "Myr Retriever", ""}}) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
            Card host = t.addCard(row[1], p);
            Card target = row[2].isEmpty() ? null : t.addCardToZone(row[2], p, ZoneType.Graveyard);
            t.addCards("Swamp", 3, q);
            t.finishSpyAction(g);
            if (!t.cast(t.addCardToZone("Murder", q, ZoneType.Hand), q, sa -> sa.getTargets().add(host)))
                throw new AssertionError("Murder " + row[1]);
            g.getStack().resolveStack();
            t.finishSpyAction(g);
            deathState(row[0], "died", g, p);
            if (row[0].equals("vanished")) g.getAction().moveToHand(target, null);
            t.finishStack(g);
            deathState(row[0], "finished", g, p);
        }
    }

    private static void deathState(String label, String step, Game g, Player p) {
        System.out.printf("TRACE death-recovery-%s-%s|%d|%s|%s|%s|%s%n", label, step, g.getStack().size(),
                names(p, ZoneType.Graveyard), names(p, ZoneType.Library), names(p, ZoneType.Hand), names(p, ZoneType.Battlefield));
    }

    private static void typedFetch(CastingTrace t) {
        for (String mode : new String[] {"dual","tapped","stifle","no-match","mirage"}) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20, null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
            Card host = t.addCard(mode.equals("mirage") ? "Flood Plain" : "Flooded Strand", p);
            host.setTapped(false);
            String land = switch(mode) {case "tapped" -> "Glacial Floodplain"; case "no-match" -> "Wastes"; default -> "Tundra";};
            t.addCardToZone(land, p, ZoneType.Library);
            t.finishSpyAction(g);
            var search = host.getSpellAbilities().stream().filter(a -> a.getApi()==ApiType.ChangeZone).findFirst().orElseThrow();
            search.setActivatingPlayer(p);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(search, null)) throw new AssertionError(mode);
            t.finishSpyAction(g);
            typedFetchState(mode, "paid", g, p);
            if (mode.equals("stifle")) {
                var top=g.getStack().peekAbility();
                t.addCard("Island", q);
                if (!t.cast(t.addCardToZone("Stifle",q,ZoneType.Hand),q,sa -> sa.getTargets().add(top))) throw new AssertionError(mode);
            }
            t.finishStack(g);
            typedFetchState(mode, "resolved", g, p);
        }
    }

    private static void typedFetchState(String mode,String step, Game g, Player p) {
        var board=p.getCardsIn(ZoneType.Battlefield);
        System.out.printf("TRACE typed-fetch-%s-%s|%d|%d|%s|%s|%b|%s%n", mode,step,g.getStack().size(),p.getLife(),
                names(p, ZoneType.Library), names(p,ZoneType.Battlefield),board.stream().anyMatch(Card::isTapped),names(p,ZoneType.Graveyard));
    }
}
