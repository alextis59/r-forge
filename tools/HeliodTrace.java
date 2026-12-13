package forge.ai;

import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.List;

final class HeliodTrace {
    private static void trace(String mode, String step, Game g, Player p, Player q) {
        String god = "absent", ballista = "absent";
        for (Card c : p.getCardsIn(ZoneType.Battlefield)) {
            if (c.getName().equals("Heliod, Sun-Crowned")) {
                god = c.isCreature() + "/" + c.getType().hasCreatureType("God") + "/" + c.getCounters(CounterEnumType.P1P1);
            } else if (c.getName().equals("Walking Ballista")) {
                ballista = c.getCounters(CounterEnumType.P1P1) + "/" + c.hasKeyword("Lifelink");
            }
        }
        long tapped = p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.isLand() && c.isTapped()).count();
        System.out.printf("TRACE heliod-%s-%s|%d|%d|%d|%s|%s|%d%n",
                mode, step, g.getStack().size(), p.getLife(), q.getLife(), god, ballista, tapped);
    }

    private static void activate(Player player, Card source, ApiType api, forge.game.GameEntity target) {
        var ability = source.getSpellAbilities().stream().filter(sa -> sa.getApi() == api).findFirst().orElseThrow();
        ability.setActivatingPlayer(player);
        if (!((PlayerControllerAi)player.getController()).playWithRollback(ability, sa -> {
            sa.resetTargets(); sa.getTargets().add(target);
        })) throw new AssertionError(api);
    }

    static long benchmark(CastingTrace t) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setTeam(1); q.setTeam(0); p.setLife(20, null); q.setLife(20, null);
        Card heliod = t.addCard("Heliod, Sun-Crowned", p);
        t.addCards("Plains", 2, p);
        Card ballista = t.addCard("Walking Ballista", p);
        ballista.addCounterInternal(CounterEnumType.P1P1, 2, p, false, null, null);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
        t.finishSpyAction(g);
        long start = System.nanoTime();
        activate(p, heliod, ApiType.Pump, ballista);
        t.finishStack(g);
        activate(p, ballista, ApiType.DealDamage, q);
        t.finishStack(g);
        long elapsed = System.nanoTime() - start;
        if (p.getLife() != 21 || q.getLife() != 19 || ballista.getCounters(CounterEnumType.P1P1) != 2
                || !ballista.hasKeyword("Lifelink") || !g.getStack().isEmpty()) throw new AssertionError("incomplete Heliod sequence");
        return elapsed;
    }

    static void run(CastingTrace t) {
        for (int devotion : List.of(3,4,5)) {
            Game g=t.initAndCreateGame();
            Player p=g.getPlayers().get(1), q=g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0); p.setLife(20,null); q.setLife(20,null);
            t.addCards("Savannah Lions",devotion,p); t.addCards("Plains",3,p);
            t.addCard("Grumgully, the Generous",p);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1,p); t.finishSpyAction(g);
            if (!t.cast(t.addCardToZone("Heliod, Sun-Crowned",p,ZoneType.Hand),p,null)) throw new AssertionError("Heliod cast");
            trace("entry-"+devotion,"paid",g,p,q);
            t.finishStack(g); trace("entry-"+devotion,"entered",g,p,q);
        }
        for (String mode : List.of("devotion", "only-enchantment", "loop", "counter-trigger",
                "remove-source", "remove-target", "life-locked", "stronger-creature")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            p.setLife(20, null); q.setLife(20, null);
            Card heliod = t.addCard("Heliod, Sun-Crowned", p);
            t.addCards("Plains", 2, p);
            t.addCard("Island", q);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            if (mode.equals("devotion")) {
                t.addCard("Serra Angel", p);
                t.addCard("Savannah Lions", p);
                t.addCard("Serra Angel", q);
                t.finishSpyAction(g); trace(mode, "four", g, p, q);
                Card extra = t.addCard("Savannah Lions", p);
                t.finishSpyAction(g); trace(mode, "five", g, p, q);
                g.getAction().moveToHand(extra, null);
                t.finishSpyAction(g); trace(mode, "four-again", g, p, q);
                continue;
            }
            if (mode.equals("only-enchantment")) {
                t.finishSpyAction(g);
                p.gainLife(3, null, null);
                t.finishSpyAction(g); trace(mode, "gained", g, p, q);
                t.finishStack(g); trace(mode, "done", g, p, q);
                continue;
            }
            if (mode.equals("life-locked")) t.addCard("Platinum Emperion", p);
            Card angel = mode.equals("stronger-creature") ? t.addCard("Serra Angel",p) : null;
            Card ballista = t.addCard("Walking Ballista", p);
            ballista.addCounterInternal(CounterEnumType.P1P1, 2, p, false, null, null);
            t.finishSpyAction(g);
            activate(p, heliod, ApiType.Pump, ballista);
            t.finishSpyAction(g); trace(mode, "paid", g, p, q);
            t.finishStack(g); trace(mode, "linked", g, p, q);
            activate(p, ballista, ApiType.DealDamage, q);
            t.finishSpyAction(g); trace(mode, "shot", g, p, q);
            g.getStack().resolveStack(); t.finishSpyAction(g); trace(mode, "damage", g, p, q);
            if (mode.equals("counter-trigger")) {
                var trigger = g.getStack().peekAbility();
                if (!t.cast(t.addCardToZone("Stifle", q, ZoneType.Hand), q, sa -> sa.getTargets().add(trigger))) {
                    throw new AssertionError(mode);
                }
            } else if (mode.equals("remove-source") || mode.equals("remove-target")) {
                g.getAction().moveToHand(mode.equals("remove-source") ? heliod : ballista, null);
            }
            t.finishStack(g); trace(mode, "done", g, p, q);
            if (angel != null) System.out.println("TRACE heliod-competing-counter|" + angel.getCounters(CounterEnumType.P1P1));
        }
    }
}
