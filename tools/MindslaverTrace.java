package forge.ai.simulation;

import forge.ai.FlatMonteCarloComboAssemblyTest;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;

public final class MindslaverTrace extends SimulationTest {
    private record Board(Game game, Player actor, Player target, Card artifact) {}

    private static void trace(String step, boolean value) {
        System.out.printf("TRACE mindslaver|%s|%b%n", step, value);
    }

    private static void resolve(Game game) {
        while (!game.getStack().isEmpty()) game.getStack().resolveStack();
        game.getAction().checkStateEffects(true);
    }

    private static void nextTurn(Game game, Player expected) {
        var phases = game.getPhaseHandler();
        if (!phases.devAdvanceThroughTurnEnd(PhaseType.UPKEEP, () -> resolve(game))
                || phases.getPlayerTurn() != expected) {
            throw new AssertionError("did not advance to the next player's upkeep");
        }
    }

    private Board fixture() {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst();
        Player target = game.getPlayers().getLast();
        actor.setTeam(0);
        target.setTeam(1);
        var phases = game.getPhaseHandler();
        phases.devModeSet(PhaseType.MAIN1, actor);
        Card artifact = addCard("Mindslaver", actor);
        for (int i = 0; i < 4; i++) addCard("Island", actor);
        return new Board(game, actor, target, artifact);
    }

    private static void activate(Board board) {
        SpellAbility ability = board.artifact().getSpellAbilities().stream()
                .filter(sa -> sa.getApi() == ApiType.ControlPlayer).findFirst().orElseThrow();
        ability.setActivatingPlayer(board.actor());
        board.game().getPhaseHandler().setPriority(board.actor());
        if (!((PlayerControllerAi) board.actor().getController()).playWithRollback(ability,
                sa -> sa.getTargets().add(board.target()))) {
            throw new AssertionError("Mindslaver activation failed");
        }
    }

    private void run() {
        Board board = fixture();
        Game game = board.game();
        Player actor = board.actor();
        Player target = board.target();
        var phases = game.getPhaseHandler();
        activate(board);
        trace("sacrificed", actor.getCardsIn(ZoneType.Graveyard).stream().anyMatch(c -> c.getName().equals("Mindslaver")));
        resolve(game);
        trace("resolved-before-turn", target.getView().getMindSlaveMaster() == actor.getView());

        phases.devModeSet(PhaseType.END_OF_TURN, actor);
        nextTurn(game, target);
        trace("incoming-turn", target.getView().getMindSlaveMaster() == actor.getView());
        phases.devModeSet(PhaseType.END_OF_TURN, target);
        trace("end-step", target.getView().getMindSlaveMaster() == actor.getView());
        nextTurn(game, actor);
        trace("following-turn", target.getView().getMindSlaveMaster() == actor.getView());
    }

    private void benchmark() {
        for (int batch = 0; batch < 9; batch++) {
            Board[] boards = new Board[100];
            for (int i = 0; i < boards.length; i++) boards[i] = fixture();
            long start = System.nanoTime();
            for (Board board : boards) {
                activate(board);
                Game game = board.game();
                resolve(game);
                var phases = game.getPhaseHandler();
                phases.devModeSet(PhaseType.END_OF_TURN, board.actor());
                nextTurn(game, board.target());
                if (board.target().getView().getMindSlaveMaster() != board.actor().getView()) {
                    throw new AssertionError("the target's turn was not controlled");
                }
                phases.devModeSet(PhaseType.END_OF_TURN, board.target());
                nextTurn(game, board.actor());
                if (board.target().getView().getMindSlaveMaster() == board.actor().getView()) {
                    throw new AssertionError("control did not expire");
                }
            }
            long elapsed = System.nanoTime() - start;
            if (batch >= 2) System.out.println("BENCH " + elapsed);
        }
    }

    public static void main(String[] args) {
        try {
            var trace = new MindslaverTrace();
            trace.initializeModel();
            if (args.length == 1 && args[0].equals("--bench")) {
                trace.benchmark();
                return;
            }
            trace.run();
            new FlatMonteCarloComboAssemblyTest().theComboIsPutTogetherWhenAllItsCardsAreInHand(
                    "Mindslaver + Academy Ruins");
            System.out.println("Java passed the original Mindslaver and Academy Ruins assembly scenario.");
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
