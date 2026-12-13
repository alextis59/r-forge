package forge.ai;

import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.keyword.Keyword;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;

import java.util.List;

final class SparkDoubleTrace {
    private static void state(String mode, String step, Game game, Card initial) {
        Card c = game.findById(initial.getId());
        System.out.printf(
                "TRACE spark-double-%s-%s|%s|%s|%b|%b|%b|%d|%d|%b%n",
                mode,
                step,
                c.getName(),
                c.getZone().getZoneType(),
                c.getType().isLegendary(),
                c.isCreature(),
                c.isPlaneswalker(),
                c.getCounters(CounterEnumType.P1P1),
                c.getCounters(CounterEnumType.LOYALTY),
                c.hasKeyword(Keyword.INDESTRUCTIBLE));
    }

    private static void gideon(CastingTrace t) {
        for (String mode :
                List.of(
                        "own-bolt",
                        "enemy-bolt",
                        "unpreventable",
                        "grant",
                        "empty",
                        "exile",
                        "target-left")) {
            Game game = t.initAndCreateGame();
            Player p = game.getPlayers().get(1), other = game.getPlayers().get(0);
            p.setTeam(1);
            other.setTeam(0);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            t.addCards("Plains", 3, p);
            t.addCard("Mountain", other);
            Card helper = t.addCard("Runeclaw Bear", p), enemy = t.addCard("Hill Giant", other);
            if (mode.equals("unpreventable")) t.addCard("Leyline of Punishment", other);
            Card cast = t.addCardToZone("Gideon Blackblade", p, ZoneType.Hand);
            if (!t.cast(cast, p, null)) throw new AssertionError(mode);
            t.finishStack(game);
            Card walker = game.findById(cast.getId());
            if (mode.endsWith("bolt") || mode.equals("unpreventable")) {
                if (mode.equals("enemy-bolt")) {
                    game.getPhaseHandler().devModeSet(PhaseType.MAIN1, other);
                    t.finishSpyAction(game);
                }
                if (!t.cast(
                        t.addCardToZone("Lightning Bolt", other, ZoneType.Hand),
                        other,
                        a -> a.getTargets().add(walker))) throw new AssertionError(mode);
            } else {
                boolean exile = mode.equals("exile") || mode.equals("target-left");
                var sa =
                        walker.getSpellAbilities().stream()
                                .filter(
                                        a ->
                                                a.getApi()
                                                        == (exile
                                                                ? forge.game.ability.ApiType
                                                                        .ChangeZone
                                                                : forge.game.ability.ApiType.Pump))
                                .findFirst()
                                .orElseThrow();
                if (exile) walker.setCounters(CounterEnumType.LOYALTY, 7);
                sa.setActivatingPlayer(p);
                boolean ok =
                        ((PlayerControllerAi) p.getController())
                                .playWithRollback(
                                        sa,
                                        a -> {
                                            a.resetTargets();
                                            if (!mode.equals("empty"))
                                                a.getTargets().add(exile ? enemy : helper);
                                        });
                if (!ok) throw new AssertionError(mode);
                if (mode.equals("target-left"))
                    game.getAction().moveTo(ZoneType.Hand, enemy, null, null);
            }
            t.finishStack(game);
            System.out.printf(
                    "TRACE gideon-blackblade-%s|%b|%d|%d|%b|%s%n",
                    mode,
                    walker.isCreature(),
                    walker.getCurrentLoyalty(),
                    walker.getDamage(),
                    helper.hasKeyword(Keyword.INDESTRUCTIBLE),
                    game.findById(enemy.getId()).getZone().getZoneType());
        }
    }

    static void benchmark(CastingTrace t) {
        Game game = t.initAndCreateGame();
        Player p = game.getPlayers().get(0);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
        t.addCards("Plains", 7, p);
        t.addCards("Island", 7, p);
        Card gideon = t.addCardToZone("Gideon Blackblade", p, ZoneType.Hand);
        Card spark = t.addCardToZone("Spark Double", p, ZoneType.Hand);
        t.finishSpyAction(game);
        for (int round = -1; round < 7; round++) {
            long start = System.nanoTime();
            for (int i = 0; i < 100; i++) {
                var sim = new forge.ai.simulation.GameSimulator(game, p);
                sim.simulateSpellAbility(gideon.getFirstSpellAbility());
                sim.simulateSpellAbility(spark.getFirstSpellAbility());
                Card c = sim.getSimulatedGameState().findById(spark.getId());
                if (c == null
                        || !c.isInZone(ZoneType.Battlefield)
                        || c.getCounters(CounterEnumType.P1P1) != 1
                        || c.getCounters(CounterEnumType.LOYALTY) != 5)
                    throw new AssertionError("incorrect simulated Spark Double");
            }
            if (round >= 0) System.out.println("BENCH " + (System.nanoTime() - start));
        }
    }

    static void run(CastingTrace t) {
        gideon(t);
        for (String mode :
                List.of(
                        "bear",
                        "isamaru",
                        "opponent",
                        "walker",
                        "gideon",
                        "season",
                        "mentor",
                        "solemnity",
                        "season-bear",
                        "copy-again")) {
            Game game = t.initAndCreateGame();
            Player p = game.getPlayers().get(1), other = game.getPlayers().get(0);
            p.setTeam(1);
            other.setTeam(0);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
            t.addCards("Island", 12, p);
            t.addCards("Plains", 6, p);
            String name =
                    switch (mode) {
                        case "bear", "season-bear" -> "Runeclaw Bear";
                        case "isamaru", "opponent", "copy-again" -> "Isamaru, Hound of Konda";
                        case "walker" -> "Jace Beleren";
                        default -> "Gideon Blackblade";
                    };
            if (name.equals("Jace Beleren") || name.equals("Gideon Blackblade")) {
                if (!t.cast(t.addCardToZone(name, p, ZoneType.Hand), p, null))
                    throw new AssertionError(name);
                t.finishStack(game);
            } else t.addCard(name, mode.equals("opponent") ? other : p);
            if (mode.equals("season") || mode.equals("season-bear"))
                t.addCard("Doubling Season", p);
            if (mode.equals("mentor")) t.addCard("Conclave Mentor", p);
            if (mode.equals("solemnity")) t.addCard("Solemnity", p);
            t.finishSpyAction(game);
            Card spark = t.addCardToZone("Spark Double", p, ZoneType.Hand);
            if (!t.cast(spark, p, null)) throw new AssertionError(mode);
            t.finishStack(game);
            state(mode, "entry", game, spark);
            if (mode.equals("copy-again")) {
                Card chosen = game.findById(spark.getId());
                game.getAction()
                        .moveTo(
                                ZoneType.Hand,
                                p.getCreaturesInPlay().stream()
                                        .filter(c -> c.getId() != chosen.getId())
                                        .findFirst()
                                        .orElseThrow(),
                                null,
                                null);
                Card clone = t.addCardToZone("Clone", p, ZoneType.Hand);
                if (!t.cast(clone, p, null)) throw new AssertionError(mode);
                t.finishStack(game);
                state(mode, "clone", game, clone);
            } else if (mode.equals("gideon")) {
                game.getPhaseHandler().devModeSet(PhaseType.MAIN1, other);
                t.finishSpyAction(game);
                state(mode, "opponent-turn", game, spark);
            }
        }
    }
}
