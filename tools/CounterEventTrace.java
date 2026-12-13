package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.combat.Combat;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

final class CounterEventTrace {
    private static String board(Player p) {
        List<String> creatures = new ArrayList<>();
        for (Card c : p.getCreaturesInPlay())
            creatures.add(
                    c.getName()
                            + "/"
                            + c.getCounters(CounterEnumType.P1P1)
                            + "/"
                            + c.getCounters(CounterEnumType.M1M1));
        Collections.sort(creatures);
        return p.getPoisonCounters()
                + ":"
                + p.getCardsIn(ZoneType.Hand).stream()
                        .filter(c -> c.getName().equals("Plains"))
                        .count()
                + ":"
                + String.join(",", creatures);
    }

    private static Card find(Player p, String name, ZoneType z) {
        return p.getCardsIn(z).stream()
                .filter(c -> c.getName().equals(name))
                .findFirst()
                .orElse(null);
    }

    private static Card spell(CastingTrace t, Player p, String name) {
        Card c = find(p, name, ZoneType.Hand);
        return c == null ? t.addCardToZone(name, p, ZoneType.Hand) : c;
    }

    static void run(CastingTrace t, Path fixtures) throws Exception {
        for (String line : Files.readAllLines(fixtures)) {
            if (line.startsWith("#")) continue;
            String[] row = line.split("\\t");
            Game g = t.initAndCreateGame();
            Player p = g.getPlayers().get(1), q = g.getPlayers().get(0);
            p.setTeam(1);
            q.setTeam(0);
            p.setLife(20, null);
            q.setLife(20, null);
            for (Player seat : List.of(p, q)) {
                String names = seat == p ? row[1] : row[2];
                if (!names.equals("-"))
                    for (String name : names.split(";")) t.addCard(name, seat).setSickness(false);
                t.addCards("Bayou", 7, seat);
                t.addCards("Volcanic Island", 4, seat);
                t.addCards("Plains", 3, seat);
                for (int i = 0; i < 12; i++) t.addCardToZone("Plains", seat, ZoneType.Library);
            }
            g.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            t.finishSpyAction(g);
            int step = 0;
            for (String action : row[3].split("\\|")) {
                switch (action) {
                    case "next-turn" -> {
                        g.getPhaseHandler().devModeSet(PhaseType.END_OF_TURN, p);
                        if (!g.getPhaseHandler()
                                .devAdvanceThroughTurnEnd(PhaseType.MAIN1, () -> t.finishStack(g)))
                            throw new AssertionError(action);
                        t.finishSpyAction(g);
                    }
                    case "resolve" -> {
                        if (g.getStack().isEmpty())
                            throw new AssertionError(row[0] + "/" + step + " empty stack");
                        g.getStack().resolveStack();
                        t.finishSpyAction(g);
                    }
                    case "all" -> t.finishStack(g);
                    case "stifle" -> {
                        var top = g.getStack().peekAbility();
                        if (!t.cast(spell(t, q, "Stifle"), q, sa -> sa.getTargets().add(top)))
                            throw new AssertionError(action);
                    }
                    default -> {
                        if (action.startsWith("attack ")) {
                            String[] names = action.substring(7).split("\\+");
                            p.runWithController(
                                    () -> {
                                        if (!g.getPhaseHandler()
                                                .devAdvanceToPhase(
                                                        PhaseType.COMBAT_DECLARE_ATTACKERS,
                                                        () -> t.finishStack(g)))
                                            throw new AssertionError(action);
                                        t.finishSpyAction(g);
                                    },
                                    new PlayerControllerAi(g, p, p.getLobbyPlayer()) {
                                        @Override
                                        public void declareAttackers(Player who, Combat combat) {
                                            for (String name : names)
                                                combat.addAttacker(
                                                        find(p, name, ZoneType.Battlefield), q);
                                        }
                                    });
                        } else {
                            String[] parts = action.substring(5).split(" > ");
                            Card target;
                            if (parts.length == 2) {
                                String[] location = parts[1].split("/");
                                target =
                                        find(
                                                location[0].equals("own") ? p : q,
                                                location[1],
                                                ZoneType.Battlefield);
                                if (target == null) throw new AssertionError(action);
                            } else target = null;
                            if (!t.cast(
                                    spell(t, p, parts[0]),
                                    p,
                                    sa -> {
                                        if (target != null) sa.getTargets().add(target);
                                    }))
                                throw new AssertionError(row[0] + "/" + step + " " + action);
                        }
                    }
                }
                System.out.println(
                        "TRACE counter-event-"
                                + row[0]
                                + "-"
                                + step++
                                + "|"
                                + g.getStack().size()
                                + "|"
                                + board(p)
                                + "|"
                                + board(q));
            }
        }
    }
}
