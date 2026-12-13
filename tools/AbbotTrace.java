package forge.ai;

import forge.ai.simulation.GameCopier;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;

import java.util.List;

final class AbbotTrace {
    private static void trace(String mode, String step, Game g, Player p, Player q) {
        var exile = p.getCardsIn(ZoneType.Exile).stream().map(Card::getName).sorted().toList();
        var stats =
                p.getCreaturesInPlay().stream()
                        .map(
                                c ->
                                        c.getName()
                                                + "="
                                                + c.getNetPower()
                                                + "/"
                                                + c.getNetToughness()
                                                + "/"
                                                + ComputerUtilCard.evaluateCreature(c))
                        .sorted()
                        .toList();
        long playable =
                p.getCardsIn(ZoneType.Exile).stream().filter(c -> !c.mayPlay(p).isEmpty()).count();
        long effects =
                p.getCardsIn(ZoneType.Command).stream()
                        .filter(c -> c.getName().contains("Abbot of Keral Keep"))
                        .count();
        System.out.printf(
                "TRACE abbot-%s-%s|%d|%d|%s|%d|%d|%d|%s|%d%n",
                mode,
                step,
                g.getStack().size(),
                p.getCardsIn(ZoneType.Library).size(),
                String.join(",", exile),
                playable,
                effects,
                p.getLandsPlayedThisTurn(),
                String.join(",", stats),
                q.getLife());
    }

    private static void confluence(CastingTrace t) {
        for (String mode : List.of("regular", "one-life", "frozen")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(mode.equals("one-life") ? 1 : 20, null);
            q.setLife(20, null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            Card land = t.addCard("Mana Confluence", p);
            if (mode.equals("one-life")) t.addCard("Platinum Angel", p);
            if (mode.equals("frozen")) t.addCard("Platinum Emperion", p);
            t.finishSpyAction(g);
            var mana = land.getManaAbilities().get(0);
            mana.setActivatingPlayer(p);
            boolean usable = mana.canPlay() && mana.getPayCosts().canPay(mana, p, false);
            if (usable) {
                if (!((PlayerControllerAi) p.getController()).playWithRollback(mana, null))
                    throw new AssertionError(mode);
                t.finishSpyAction(g);
            }
            System.out.printf(
                    "TRACE confluence-%s|%b|%d|%b|%d%n",
                    mode, usable, p.getLife(), land.isTapped(), p.getManaPool().totalMana());
        }
    }

    static void run(CastingTrace t) {
        confluence(t);
        for (String mode :
                List.of(
                        "land", "spent", "spell", "bounce", "stifle", "empty", "double",
                        "expire")) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(20, null);
            q.setLife(20, null);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2, p);
            t.addCards("Mountain", 3, p);
            t.addCard("Island", q);
            if (mode.equals("double")) t.addCard("Panharmonicon", p);
            if (!mode.equals("empty")) {
                t.addCardToZone(
                        mode.equals("land") || mode.equals("spent") ? "Mountain" : "Lightning Bolt",
                        p,
                        ZoneType.Library);
                if (mode.equals("double")) t.addCardToZone("Mountain", p, ZoneType.Library);
            }
            if (mode.equals("spent"))
                p.playLand(t.addCardToZone("Mountain", p, ZoneType.Hand), null);
            t.finishSpyAction(g);
            if (!t.cast(t.addCardToZone("Abbot of Keral Keep", p, ZoneType.Hand), p, null))
                throw new AssertionError(mode);
            g.getStack().resolveStack();
            t.finishSpyAction(g);
            trace(mode, "entry", g, p, q);
            if (mode.equals("bounce"))
                g.getAction().moveToHand(p.getCreaturesInPlay().get(0), null);
            if (mode.equals("stifle")) {
                var target = g.getStack().peekAbility();
                if (!t.cast(
                        t.addCardToZone("Stifle", q, ZoneType.Hand),
                        q,
                        sa -> sa.getTargets().add(target))) throw new AssertionError(mode);
            }
            t.finishStack(g);
            trace(mode, "resolved", g, p, q);
            if (mode.equals("empty") || mode.equals("stifle")) continue;
            if (mode.equals("double") || mode.equals("bounce")) {
                Game copy = new GameCopier(g).makeCopy();
                trace(mode, "copy", copy, copy.getPlayers().get(1), copy.getPlayers().get(0));
            }
            if (mode.equals("expire")) {
                g.getEndOfTurn().executeUntil();
                g.getCleanup().executeUntil();
                t.finishSpyAction(g);
                trace(mode, "expired", g, p, q);
                continue;
            }
            Card prize = p.getCardsIn(ZoneType.Exile).get(0);
            if (prize.isLand()) {
                if (p.canPlayLand(prize, false, null)) p.playLand(prize, null);
                t.finishSpyAction(g);
                trace(mode, "land", g, p, q);
            } else {
                var play =
                        prize.getAllPossibleAbilities(p, false).stream()
                                .filter(a -> a.isSpell() && a.getMayPlay() != null)
                                .findFirst()
                                .orElseThrow();
                play.setActivatingPlayer(p);
                if (!((PlayerControllerAi) p.getController())
                        .playWithRollback(play, sa -> sa.getTargets().add(q)))
                    throw new AssertionError(mode);
                t.finishSpyAction(g);
                trace(mode, "cast", g, p, q);
                g.getStack().resolveStack();
                t.finishSpyAction(g);
                trace(mode, "top", g, p, q);
                t.finishStack(g);
                trace(mode, "done", g, p, q);
            }
        }
    }
}
