package forge.ai;

import forge.game.Game;
import forge.ai.SpecialCardAi.UginTheSpiritDragon;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;
import java.util.ArrayList;
import java.util.List;

final class WalkerChoiceTrace {
    private static void state(String mode, String step, Game g, Player p, Player q) {
        var sides = new ArrayList<String>();
        for (Player side : List.of(p, q)) {
            var board = side.getCardsIn(ZoneType.Battlefield).stream().map(c -> c.getName()
                    + (c.isPlaneswalker() ? "=" + c.getCounters(CounterEnumType.LOYALTY) : c.isTapped() ? "*" : "")).sorted().toList();
            var library = side.getCardsIn(ZoneType.Library).stream().map(Card::getName).toList();
            var exile = side.getCardsIn(ZoneType.Exile).stream().map(Card::getName).sorted().toList();
            sides.add(String.format("%d/%d/%s/%s/%s", side.getLife(), side.getCardsIn(ZoneType.Hand).size(),
                    String.join(",", board), String.join(",", library), String.join(",", exile)));
        }
        System.out.printf("TRACE walker-%s-%s|%d|%s%n", mode, step, g.getStack().size(), String.join("|", sides));
    }

    static void run(CastingTrace t) {
        sweepPlan(t);
        for (String mode : List.of("untap", "counter-untap", "tuck", "short-tuck", "fizzle-tuck",
                "draw-emblem", "no-target", "bolt", "sweep", "zero", "deploy")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            p.setLife(20, null); q.setLife(20, null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
            boolean ugin = List.of("bolt", "sweep", "zero", "deploy").contains(mode);
            boolean emblem = mode.equals("draw-emblem") || mode.equals("no-target");
            Card host = t.addCard(ugin ? "Ugin, the Spirit Dragon" : "Teferi, Hero of Dominaria", p);
            host.setCounters(CounterEnumType.LOYALTY, ugin ? 10 : 8);
            int cards = mode.equals("deploy") ? 7 : 3;
            for (int i = 0; i < cards; ++i)
                t.addCardToZone(mode.equals("deploy") && i == 6 ? "Grizzly Bears" : "Forest", p, ZoneType.Library);
            for (int i = 0; i < (mode.equals("short-tuck") ? 1 : 4); ++i) t.addCardToZone("Island", q, ZoneType.Library);
            Card giant = null;
            if (!mode.equals("no-target")) giant = t.addCard("Hill Giant", q);
            if (mode.equals("sweep") || mode.equals("zero")) {
                t.addCard("Dryad Arbor", q); t.addCard("Memnite", q); t.addCard("Grizzly Bears", p);
            }
            if (mode.contains("untap")) {
                for (String land : List.of("Island", "Plains")) t.addCard(land, p).setTapped(true);
            }
            t.finishSpyAction(g);
            int ability = mode.contains("tuck") || mode.equals("sweep") || mode.equals("zero") ? 1
                    : emblem || mode.equals("deploy") ? 2 : 0;
            var sa = host.getSpellAbilities().stream().filter(a -> a.isPwAbility()).toList().get(ability);
            final Card target = giant;
            int x = mode.equals("sweep") ? 4 : 0;
            sa.setActivatingPlayer(p);
            sa.setXManaCostPaid(x);
            if (!((PlayerControllerAi)p.getController()).playWithRollback(sa, action -> {
                action.setXManaCostPaid(x);
                if (mode.contains("tuck")) action.getTargets().add(target);
                if (mode.equals("bolt")) action.getTargets().add(q);
            })) throw new AssertionError(mode);
            t.finishSpyAction(g);
            state(mode, "paid", g, p, q);
            if (mode.equals("fizzle-tuck")) g.getAction().moveToHand(giant, null);
            t.finishStack(g);
            state(mode, "resolved", g, p, q);
            if (mode.contains("untap")) {
                g.getAction().moveToHand(host, null);
                if (!g.getPhaseHandler().devAdvanceToPhase(PhaseType.END_OF_TURN, () -> t.finishStack(g))) throw new AssertionError(mode);
                t.finishSpyAction(g);
                state(mode, "end", g, p, q);
                if (mode.equals("counter-untap")) {
                    var top = g.getStack().peekAbility();
                    t.addCard("Island", q);
                    if (!t.cast(t.addCardToZone("Stifle", q, ZoneType.Hand), q, action -> action.getTargets().add(top)))
                        throw new AssertionError(mode);
                }
                t.finishStack(g);
                state(mode, "finished", g, p, q);
            } else if (emblem) {
                p.drawCards(2);
                t.finishSpyAction(g);
                state(mode, "draw", g, p, q);
                t.finishStack(g);
                state(mode, "finished", g, p, q);
            }
        }
    }

    private static void sweepPlan(CastingTrace t) {
        for (String mode : List.of("empty", "burn", "pair", "friendly", "reserve", "colorless")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
            Card host = t.addCard("Ugin, the Spirit Dragon",p);
            host.setCounters(CounterEnumType.LOYALTY,mode.equals("reserve") ? 2 : 7);
            if (mode.equals("colorless")) t.addCard("Myr Enforcer",q);
            else if (!mode.equals("empty")) {
                t.addCard("Grizzly Bears",q);
                if (!mode.equals("burn")) t.addCard("Grizzly Bears",q);
                if (mode.equals("friendly")) { t.addCard("Grizzly Bears",p); t.addCard("Grizzly Bears",p); }
            }
            t.finishSpyAction(g);
            var sa=host.getSpellAbilities().stream().filter(a -> a.getApi()==forge.game.ability.ApiType.ChangeZoneAll).findFirst().orElseThrow();
            sa.setActivatingPlayer(p);
            boolean sweep=UginTheSpiritDragon.considerPWAbilityPriority(p,sa,ZoneType.Battlefield,
                    q.getCardsIn(ZoneType.Battlefield),p.getCardsIn(ZoneType.Battlefield));
            System.out.printf("TRACE walker-sweep-plan-%s|%d%n",mode,sweep ? sa.getXManaCostPaid() : -1);
        }
    }
}
