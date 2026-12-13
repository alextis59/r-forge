package forge.ai;

import forge.ai.simulation.GameStateEvaluator;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.zone.ZoneType;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;

final class RevealLandTrace {
    private static void towerScore(CastingTrace t) {
        for (String leader :
                List.of(
                        "none",
                        "Isamaru, Hound of Konda",
                        "Jasmine Boreal",
                        "Ulamog, the Ceaseless Hunger")) {
            Game game = t.initAndCreateGame();
            Player player = game.getPlayers().get(1);
            if (!leader.equals("none")) {
                player.addCommander(t.addCardToZone(leader, player, ZoneType.Command));
            }
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
            for (String basic : List.of("Plains", "Island", "Swamp", "Mountain", "Forest")) {
                t.addCard(basic, player);
                t.addCardToZone(basic, player, ZoneType.Library);
            }
            Card tower = t.addCardToZone("Command Tower", player, ZoneType.Hand);
            game.getAction().checkStateEffects(true);
            GameStateEvaluator eval = new GameStateEvaluator();
            int before = eval.getScoreForGameState(game, player).value;
            tower = player.playLand(tower, null);
            t.finishSpyAction(game);
            int after = eval.getScoreForGameState(game, player).value;
            System.out.printf("TRACE land-tower-%s|%d%n", leader, after - before);
        }
    }

    private static void stageCopies(CastingTrace t) {
        Game game = t.initAndCreateGame();
        Player p = game.getPlayers().get(1);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, p);
        Card plains = t.addCard("Plains", p);
        t.addCards("Plains", 6, p);
        Card first = null;
        for (String step : List.of("self", "copy", "basic")) {
            Card source = t.addCard("Thespian's Stage", p);
            Card target = step.equals("self") ? source : step.equals("copy") ? first : plains;
            if (first == null) first = source;
            var ability =
                    source.getSpellAbilities().stream()
                            .filter(sa -> sa.getApi() == forge.game.ability.ApiType.Clone)
                            .findFirst()
                            .orElseThrow();
            ability.setActivatingPlayer(p);
            if (!((PlayerControllerAi) p.getController())
                    .playWithRollback(ability, a -> a.getTargets().add(target)))
                throw new AssertionError(step);
            t.finishSpyAction(game);
            t.finishStack(game);
            System.out.printf(
                    "TRACE land-stage-%s|%s|%d%n",
                    step, source.getName(), GameStateEvaluator.evaluateLand(source));
        }
    }

    private static void primal(CastingTrace t) {
        for (String mode :
                List.of(
                        "spell",
                        "wrong-spell",
                        "changeling",
                        "ability",
                        "wrong-ability",
                        "cycling")) {
            Game game = t.initAndCreateGame();
            Player player = game.getPlayers().get(1);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
            Card beyond = t.addCard("Primal Beyond", player);
            boolean onBoard = mode.endsWith("ability");
            Card target =
                    t.addCardToZone(
                            switch (mode) {
                                case "spell", "ability" -> "Flamekin Brawler";
                                case "wrong-spell" -> "Raging Goblin";
                                case "wrong-ability" -> "Pygmy Pyrosaur";
                                case "changeling" -> "Universal Automaton";
                                default -> "Lava Serpent";
                            },
                            player,
                            onBoard ? ZoneType.Battlefield : ZoneType.Hand);
            if (mode.equals("cycling")) t.addCard("Forest", player);
            game.getAction().checkStateEffects(true);
            var paid =
                    target.getSpellAbilities().stream()
                            .filter(
                                    sa ->
                                            mode.equals("cycling")
                                                    ? sa.isCycling()
                                                    : onBoard
                                                            ? sa.isActivatedAbility()
                                                                    && !sa.isManaAbility()
                                                            : sa.isSpell())
                            .findFirst()
                            .orElseThrow();
            paid.setActivatingPlayer(player);
            var producer =
                    beyond.getManaAbilities().stream()
                            .filter(sa -> !sa.getManaPart().getManaRestrictions().isEmpty())
                            .findFirst()
                            .orElseThrow();
            producer.setActivatingPlayer(player);
            producer.getManaPart().setExpressChoice("R");
            if (!ComputerUtil.playNoStack(player, producer, game, false))
                throw new AssertionError("Primal Beyond");
            boolean eligible = producer.getManaPart().meetsManaRestrictions(paid);
            if (eligible) {
                boolean success =
                        paid.isSpell()
                                ? t.cast(target, player, null)
                                : ((PlayerControllerAi) player.getController())
                                        .playWithRollback(paid, sa -> {});
                if (!success) throw new AssertionError(mode);
                t.finishSpyAction(game);
            }
            System.out.printf(
                    "TRACE primal-%s|%b|%d|%d%n",
                    mode,
                    eligible,
                    game.getStack().size(),
                    player.getManaPool().getAmountOfColor(forge.card.MagicColor.RED));
        }
    }

    private static void village(CastingTrace t) {
        Game game = t.initAndCreateGame();
        Player player = game.getPlayers().get(1);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
        t.addCard("Mountain", player);
        Card village = t.addCard("Flamekin Village", player),
                bear = t.addCard("Grizzly Bears", player);
        bear.setSickness(true);
        var grant =
                village.getNonManaAbilities().stream()
                        .filter(sa -> sa.isActivatedAbility())
                        .findFirst()
                        .orElseThrow();
        grant.setActivatingPlayer(player);
        if (!((PlayerControllerAi) player.getController())
                .playWithRollback(grant, sa -> sa.getTargets().add(bear)))
            throw new AssertionError("haste");
        t.finishSpyAction(game);
        for (String step : List.of("announced", "resolved", "cleanup")) {
            if (step.equals("resolved")) t.finishStack(game);
            if (step.equals("cleanup")) {
                game.getEndOfTurn().executeUntil();
                game.getCleanup().executeUntil();
                t.finishSpyAction(game);
            }
            System.out.printf(
                    "TRACE flamekin-village-%s|%d|%b|%b%n",
                    step,
                    game.getStack().size(),
                    village.isTapped(),
                    bear.hasKeyword(forge.game.keyword.Keyword.HASTE));
        }
    }

    static void run(CastingTrace t, Path cases) throws Exception {
        towerScore(t);
        stageCopies(t);
        primal(t);
        village(t);
        for (String line : Files.readAllLines(cases)) {
            if (line.isBlank() || line.startsWith("#")) continue;
            String[] fields = line.split("\t");
            Game game = t.initAndCreateGame();
            Player player = game.getPlayers().get(1), other = game.getPlayers().get(0);
            player.setTeam(1);
            other.setTeam(0);
            game.getPhaseHandler().devModeSet(PhaseType.MAIN1, player);
            if (!fields[3].equals("-")) t.addCard(fields[3], other);
            t.addCardToZone("Island", other, ZoneType.Hand);
            t.addCardToZone("Swamp", player, ZoneType.Library);
            List<Card> hand = new ArrayList<>();
            if (!fields[2].equals("-")) {
                for (String name : fields[2].split(";")) {
                    hand.add(t.addCardToZone(name, player, ZoneType.Hand));
                }
            }
            Card land = t.addCardToZone(fields[1], player, ZoneType.Hand);
            game.getAction().checkStateEffects(true);
            land = player.playLand(land, null);
            t.finishSpyAction(game);
            List<String> revealed = new ArrayList<>();
            for (Card card : hand) {
                if (AiCardMemory.isRememberedCard(
                        other, card, AiCardMemory.MemorySet.REVEALED_CARDS)) {
                    revealed.add(card.getName());
                }
            }
            System.out.printf(
                    "TRACE reveal-land-%s|%b|%s|%d|%d%n",
                    fields[0],
                    land.isTapped(),
                    String.join(";", revealed),
                    player.getCardsIn(ZoneType.Hand).size(),
                    game.getStack().size());
        }
    }
}
