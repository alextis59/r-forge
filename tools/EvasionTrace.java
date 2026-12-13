package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.combat.Combat;
import forge.game.combat.CombatUtil;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;

import java.nio.file.Files;
import java.nio.file.Path;

final class EvasionTrace {
    private static void furorState(String step, Player p) {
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
        System.out.printf("TRACE furor-%s|%s%n", step, String.join(",", stats));
    }

    private static void furor(CastingTrace t) {
        Game g = t.initAndCreateGame();
        Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
        p.setTeam(1);
        q.setTeam(0);
        g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
        t.addCard("Mountain", p);
        Card ape = t.addCard("Kird Ape", p);
        ape.setSickness(false);
        t.addCard("Wild Nacatl", p);
        t.finishSpyAction(g);
        furorState("mountain", p);
        t.addCard("Savannah", p);
        t.finishSpyAction(g);
        furorState("forest-plains", p);
        Card moon = t.addCard("Blood Moon", q);
        t.finishSpyAction(g);
        furorState("blood-moon", p);
        g.getAction().moveToHand(moon, null);
        t.finishSpyAction(g);
        furorState("restored", p);
        Card aura = t.addCardToZone("Furor of the Bitten", p, ZoneType.Hand);
        if (!t.cast(aura, p, sa -> sa.getTargets().add(ape))) throw new AssertionError("aura cast");
        t.finishStack(g);
        furorState("enchanted", p);
        g.getPhaseHandler().devModeSet(PhaseType.COMBAT_DECLARE_ATTACKERS, p);
        Combat combat = new Combat(p);
        g.getPhaseHandler().setCombat(combat);
        boolean empty = CombatUtil.validateAttackers(combat);
        combat.addAttacker(ape, q);
        System.out.printf(
                "TRACE furor-declare|%b|%b%n", empty, CombatUtil.validateAttackers(combat));
        Card attached =
                p.getCardsIn(ZoneType.Battlefield).stream()
                        .filter(c -> c.getName().equals("Furor of the Bitten"))
                        .findFirst()
                        .orElseThrow();
        g.getAction().moveToHand(attached, null);
        t.finishSpyAction(g);
        furorState("detached", p);
    }

    static void run(CastingTrace t, Path fixtures) throws Exception {
        furor(t);
        for (String line : Files.readAllLines(fixtures)) {
            if (line.startsWith("#")) continue;
            String[] sides = line.split("\t");
            for (String blocker : sides[1].split("\\|")) {
                Game g = t.initAndCreateGame();
                Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
                p.setTeam(1); q.setTeam(0);
                Card a = t.addCard(sides[0], p), b = t.addCard(blocker, q);
                a.setSickness(false); b.setSickness(false);
                System.out.printf(
                        "TRACE evasion-%s-%s|%b|%d|%d%n",
                        sides[0],
                        blocker,
                        CombatUtil.canBlock(a, b),
                        ComputerUtilCard.evaluateCreature(a),
                        ComputerUtilCard.evaluateCreature(b));
            }
        }
        for (String mode : new String[] {"untaxed", "tax", "affordable", "walker", "sick"}) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            t.addCard("Trove of Temptation", q);
            if (!mode.equals("untaxed")) t.addCard("Propaganda", q);
            if (mode.equals("walker") || mode.equals("sick"))
                t.addCard("Jace Beleren", q).setCounters(CounterEnumType.LOYALTY, 3);
            if (mode.equals("affordable")) {
                t.addCard("Island", p); t.addCard("Island", p);
            }
            Card bears = t.addCard("Grizzly Bears", p);
            bears.setSickness(mode.equals("sick"));
            t.finishSpyAction(g);
            Combat combat = new Combat(p);
            g.getPhaseHandler().setCombat(combat);
            System.out.printf("TRACE trove-%s|%b%n", mode, CombatUtil.validateAttackers(combat));
        }
        for (boolean ownersTurn : new boolean[] {false, true}) {
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1); q.setTeam(0);
            g.getPhaseHandler().devModeSet(PhaseType.MAIN2, ownersTurn ? p : q);
            t.addCard("Trove of Temptation", p);
            t.finishSpyAction(g);
            if (!g.getPhaseHandler().devAdvanceToPhase(PhaseType.END_OF_TURN, () -> t.finishStack(g)))
                throw new AssertionError("end step");
            t.finishSpyAction(g);
            int triggers = g.getStack().size();
            t.finishStack(g);
            long treasures = p.getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.isToken() && c.getType().hasSubtype("Treasure")).count();
            System.out.printf("TRACE trove-end-%b|%d|%d%n", ownersTurn, triggers, treasures);
        }
    }
}
