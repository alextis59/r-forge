package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.combat.Combat;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

import java.util.List;
import java.util.stream.Collectors;

final class PilfererTrace {
    private static void trace(String mode, String step, Game game, Player p, Player q) {
        String exile =
                q.getCardsIn(ZoneType.Exile).stream()
                        .map(Card::getName)
                        .sorted()
                        .collect(Collectors.joining(","));
        long legal =
                q.getCardsIn(ZoneType.Exile).stream()
                        .filter(
                                c ->
                                        c.getAllPossibleAbilities(p, false).stream()
                                                .anyMatch(
                                                        a -> a.isSpell() && a.getMayPlay() != null))
                        .count();
        long effects =
                p.getCardsIn(ZoneType.Command).stream()
                        .filter(c -> c.getName().contains("Ragavan"))
                        .count();
        long treasure =
                p.getCardsIn(ZoneType.Battlefield).stream()
                        .filter(c -> c.getType().hasSubtype("Treasure"))
                        .count();
        System.out.println(
                "TRACE pilferer-"
                        + mode
                        + "-"
                        + step
                        + "|"
                        + q.getLife()
                        + "|"
                        + treasure
                        + "|"
                        + exile
                        + "|"
                        + legal
                        + "|"
                        + effects
                        + "|"
                        + game.getStack().size());
    }

    private static void advance(CastingTrace t, Game g, PhaseType where) {
        if (!g.getPhaseHandler().devAdvanceToPhase(where, () -> t.finishStack(g)))
            throw new AssertionError(where);
        t.finishSpyAction(g);
    }

    static void run(CastingTrace t) {
        for (String mode :
                List.of(
                        "hit",
                        "land",
                        "expire",
                        "empty",
                        "blocked",
                        "stifle",
                        "bounce-source",
                        "treasure",
                        "wrong-color",
                        "doubled")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(20, null);
            q.setLife(20, null);
            t.fillLibrary(p, 6);
            if (!mode.equals("empty")) {
                t.addCardToZone(
                        mode.equals("land") ? "Island" : "Merfolk of the Pearl Trident",
                        q,
                        ZoneType.Library);
                t.fillLibrary(q, 5);
            }
            if (mode.equals("doubled")) t.addCard("Doubling Season", p);
            Card blocker = mode.equals("blocked") ? t.addCard("Hill Giant", q) : null;
            t.addCards("Mountain", 2, p);
            t.addCard("Island", q);
            Card card = t.addCardToZone("Ragavan, Nimble Pilferer", p, ZoneType.Hand);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            SpellAbility dash =
                    card.getSpellAbilities().stream()
                            .filter(SpellAbility::isDash)
                            .findFirst()
                            .orElseThrow()
                            .copy();
            dash.setActivatingPlayer(p);
            if (!((PlayerControllerAi) p.getController()).playWithRollback(dash, null))
                throw new AssertionError(mode);
            t.finishStack(g);
            Card ragavan = p.getCreaturesInPlay().getFirst();
            p.runWithController(
                    () -> advance(t, g, PhaseType.COMBAT_DECLARE_ATTACKERS),
                    new PlayerControllerAi(g, p, p.getLobbyPlayer()) {
                        @Override
                        public void declareAttackers(Player who, Combat combat) {
                            combat.addAttacker(ragavan, q);
                        }
                    });
            q.runWithController(
                    () -> advance(t, g, PhaseType.COMBAT_DAMAGE),
                    new PlayerControllerAi(g, q, q.getLobbyPlayer()) {
                        @Override
                        public void declareBlockers(Player who, Combat combat) {
                            if (blocker != null) combat.addBlocker(ragavan, blocker);
                        }
                    });
            trace(mode, "hit", g, p, q);
            if (mode.equals("bounce-source")
                    && !t.cast(
                            t.addCardToZone("Unsummon", q, ZoneType.Hand),
                            q,
                            sa -> sa.getTargets().add(ragavan))) throw new AssertionError(mode);
            if (mode.equals("stifle")) {
                SpellAbility target = g.getStack().peekAbility();
                if (!t.cast(
                        t.addCardToZone("Stifle", q, ZoneType.Hand),
                        q,
                        sa -> sa.getTargets().add(target))) throw new AssertionError(mode);
            }
            t.finishStack(g);
            advance(t, g, PhaseType.MAIN2);
            trace(mode, "main2", g, p, q);
            if (mode.equals("treasure") || mode.equals("wrong-color")) {
                if (mode.equals("wrong-color")) {
                    Card token =
                            p.getCardsIn(ZoneType.Battlefield).stream()
                                    .filter(c -> c.getType().hasSubtype("Treasure"))
                                    .findFirst()
                                    .orElseThrow();
                    g.getAction().moveToGraveyard(token, null);
                    t.addCard("Mountain", p);
                    t.finishSpyAction(g);
                }
                Card top = q.getCardsIn(ZoneType.Exile).getFirst();
                SpellAbility play =
                        top.getAllPossibleAbilities(p, false).stream()
                                .filter(a -> a.getMayPlay() != null && a.isSpell())
                                .findFirst()
                                .orElseThrow();
                play.setActivatingPlayer(p);
                boolean paid =
                        ((PlayerControllerAi) p.getController()).playWithRollback(play, null);
                System.out.println("TRACE pilferer-" + mode + "-paid|" + paid);
                t.finishStack(g);
                if (paid) {
                    Card fish =
                            p.getCreaturesInPlay().stream()
                                    .filter(c -> c.getName().equals("Merfolk of the Pearl Trident"))
                                    .findFirst()
                                    .orElseThrow();
                    g.getAction().moveToHand(fish, null);
                    t.finishSpyAction(g);
                    System.out.println(
                            "TRACE pilferer-"
                                    + mode
                                    + "-owner-hand|"
                                    + q.getCardsIn(ZoneType.Hand).stream()
                                            .anyMatch(c -> c.getName().equals(fish.getName())));
                }
            }
            if (!g.getPhaseHandler()
                    .devAdvanceThroughTurnEnd(PhaseType.UPKEEP, () -> t.finishStack(g)))
                throw new AssertionError(mode);
            t.finishSpyAction(g);
            trace(mode, "next", g, p, q);
        }
    }
}
