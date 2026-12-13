package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.FlatMonteCarloComboAssemblyTest;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.combat.Combat;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.replacement.ReplacementEffect;
import forge.game.zone.ZoneType;
import java.util.List;

public final class BloodletterTrace extends SimulationTest {
    private static final String BLOODLETTER = "Bloodletter of Aclazotz";
    private static final String SLASHER = "Unstoppable Slasher";

    private record Board(Game game, Player actor, Player defender) {}

    private Board fixture(boolean actorFirst) {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().get(actorFirst ? 0 : 1);
        Player defender = game.getPlayers().get(actorFirst ? 1 : 0);
        actor.setTeam(0);
        defender.setTeam(1);
        actor.setLife(20, null);
        defender.setLife(20, null);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        return new Board(game, actor, defender);
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add more triggered abilities.
        }
    }

    private void runCombat() {
        for (boolean stays : List.of(true, false)) {
            Board board = fixture(true);
            Game game = board.game();
            Card slasher = addCard(SLASHER, board.actor());
            slasher.setSickness(false);
            Card bloodletter = addCard(BLOODLETTER, board.actor());
            finish(game);
            board.actor().runWithController(() -> {
                if (!game.getPhaseHandler().devAdvanceToPhase(PhaseType.COMBAT_DECLARE_ATTACKERS, () -> finish(game))) {
                    throw new AssertionError("Could not reach declare attackers");
                }
            }, new PlayerControllerAi(game, board.actor(), board.actor().getLobbyPlayer()) {
                @Override
                public void declareAttackers(Player who, Combat combat) {
                    combat.addAttacker(slasher, board.defender());
                }
            });
            if (!game.getPhaseHandler().devAdvanceToPhase(PhaseType.COMBAT_DAMAGE, () -> finish(game))) {
                throw new AssertionError("Could not reach combat damage");
            }
            finish(game);
            if (stays) {
                System.out.printf("TRACE bloodletter|combat-damage|%d|%d%n", board.defender().getLife(), game.getStack().size());
            } else {
                game.getAction().moveToGraveyard(bloodletter, null);
                finish(game);
            }
            game.getStack().resolveStack();
            finish(game);
            System.out.printf("TRACE bloodletter|combat-trigger-%b|%d|%b%n", stays,
                    board.defender().getLife(), board.defender().hasLost());
        }
    }

    private void runReplacementAndReturn() {
        for (boolean ownTurn : List.of(true, false)) {
            Board board = fixture(true);
            addCards(BLOODLETTER, 2, board.actor());
            board.game().getPhaseHandler().devModeSet(PhaseType.MAIN1, ownTurn ? board.actor() : board.defender());
            finish(board.game());
            int loss = board.defender().loseLife(3, false, false, null);
            System.out.printf("TRACE bloodletter|life-%b|%d|%d%n", ownTurn, loss, board.defender().getLife());
        }
        for (int counters : List.of(0, 1)) {
            Board board = fixture(true);
            Game game = board.game();
            Card slasher = addCard(SLASHER, board.actor());
            if (counters > 0) slasher.setCounters(CounterEnumType.P1P1, counters);
            addCards("Swamp", 3, board.actor());
            Card removal = addCardToZone("Murder", board.actor(), ZoneType.Hand);
            finish(game);
            var spell = removal.getFirstSpellAbility();
            spell.setActivatingPlayer(board.actor());
            spell.getTargets().add(slasher);
            if (!ComputerUtil.playStack(spell, board.actor(), game)) throw new AssertionError("Expected Murder");
            game.getStack().resolveStack();
            finish(game);
            int triggers = game.getStack().size();
            if (!game.getStack().isEmpty()) game.getStack().resolveStack();
            finish(game);
            long returned = board.actor().getCardsIn(ZoneType.Battlefield).stream()
                    .filter(c -> c.getName().equals(SLASHER) && c.isTapped() && c.getCounters(CounterEnumType.STUN) == 2)
                    .count();
            System.out.printf("TRACE bloodletter|slasher-%d|%d|%d%n", counters, triggers, returned);
        }
    }

    private void runWorship() {
        for (String label : List.of("attacker-first", "defender-first", "worship-first", "bloodletter-first")) {
            Board board = fixture(label.equals("attacker-first") || label.equals("worship-first"));
            board.defender().setLife(5, null);
            addCard(BLOODLETTER, board.actor());
            addCard("Worship", board.defender());
            addCard("Grizzly Bears", board.defender());
            finish(board.game());
            if (label.equals("worship-first") || label.equals("bloodletter-first")) {
                String preferred = label.equals("worship-first") ? "Worship" : BLOODLETTER;
                board.defender().runWithController(() -> board.defender().loseLife(6, true, false, null),
                        new PlayerControllerAi(board.game(), board.defender(), board.defender().getLobbyPlayer()) {
                            @Override
                            public ReplacementEffect chooseSingleReplacementEffect(List<ReplacementEffect> choices) {
                                return choices.stream().filter(choice -> choice.getHostCard().getName().equals(preferred))
                                        .findFirst().orElseGet(() -> super.chooseSingleReplacementEffect(choices));
                            }
                        });
            } else {
                board.defender().loseLife(6, true, false, null);
            }
            System.out.printf("TRACE bloodletter|worship-%s|%d|%d%n", label,
                    5 - board.defender().getLife(), board.defender().getLife());
        }
    }

    private void runBenchmark() {
        for (int batch = 0; batch < 9; batch++) {
            Board board = fixture(true);
            board.defender().setLife(1000, null);
            addCards(BLOODLETTER, 2, board.actor());
            finish(board.game());
            long start = System.nanoTime();
            for (int i = 0; i < 100; i++) {
                board.defender().loseLife(1, false, false, null);
                board.game().getAction().checkStateEffects(true);
            }
            long elapsed = System.nanoTime() - start;
            if (board.defender().getLife() != 600 || !board.game().getStack().isEmpty()) {
                throw new AssertionError("Unexpected life-loss benchmark result");
            }
            if (batch >= 2) System.out.printf("BENCH %d%n", elapsed);
        }
    }

    public static void main(String[] args) {
        try {
            BloodletterTrace trace = new BloodletterTrace();
            trace.initializeModel();
            if (args.length == 1 && args[0].equals("--bench")) {
                trace.runBenchmark();
                return;
            }
            trace.runReplacementAndReturn();
            trace.runCombat();
            trace.runWorship();
            new FlatMonteCarloComboAssemblyTest().theComboIsPutTogetherWhenAllItsCardsAreInHand(BLOODLETTER + " + " + SLASHER);
            System.out.println("Java passed the original Bloodletter of Aclazotz + Unstoppable Slasher combo assembly scenario.");
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
