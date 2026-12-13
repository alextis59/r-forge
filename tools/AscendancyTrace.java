package forge.ai.simulation;

import forge.ai.FlatMonteCarloComboAssemblyTest;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.WrappedAbility;
import forge.game.zone.ZoneType;
import java.util.List;

public final class AscendancyTrace extends SimulationTest {
    private static final String ASCENDANCY = "Jeskai Ascendancy";
    private static final String HELIX = "Retraction Helix";
    private static final String RELIC = "Darksteel Relic";
    private static final String BEAR = "Grizzly Bears";

    private static final class ChoiceController extends PlayerControllerAi {
        boolean loot;

        ChoiceController(Game game, Player player) {
            super(game, player, player.getLobbyPlayer());
        }

        @Override
        public boolean confirmTrigger(WrappedAbility ability) {
            if (ability.getHostCard().getName().equals(ASCENDANCY)
                    && ability.getWrappedAbility().getApi() == ApiType.Discard) {
                return loot;
            }
            return super.confirmTrigger(ability);
        }
    }

    private record Board(Game game, Player actor, Player enemy, Card bear, Card giant,
            Card enemyBear, ChoiceController choices) {}

    private Board fixture() {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst();
        Player enemy = game.getPlayers().getLast();
        actor.setTeam(0);
        enemy.setTeam(1);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        ChoiceController choices = new ChoiceController(game, actor);
        actor.dangerouslySetController(choices);
        Card bear = addCard(BEAR, actor);
        bear.setSickness(false);
        Card giant = addCard("Hill Giant", actor);
        giant.setSickness(false);
        Card enemyBear = addCard(BEAR, enemy);
        addCards("Island", 2, actor);
        addCard("Island", enemy);
        addCard(ASCENDANCY, actor);
        addCardToZone(HELIX, actor, ZoneType.Hand);
        addCardToZone(RELIC, actor, ZoneType.Hand);
        for (int i = 0; i < 15; ++i) addCardToZone("Forest", actor, ZoneType.Library);
        finish(game);
        return new Board(game, actor, enemy, bear, giant, enemyBear, choices);
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Some triggers produce others as they are announced.
        }
    }

    private static void drain(Game game) {
        while (!game.getStack().isEmpty()) {
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private static Card find(Board board, ZoneType zone, String name) {
        return board.actor().getCardsIn(zone).stream().filter(c -> c.getName().equals(name))
                .findFirst().orElse(null);
    }

    private static void play(Board board, SpellAbility ability, Card target) {
        board.game().getPhaseHandler().setPriority(board.actor());
        ability.setActivatingPlayer(board.actor());
        if (!board.choices().playWithRollback(ability, sa -> {
            if (target != null) {
                sa.resetTargets();
                sa.getTargets().add(target);
            }
        })) throw new AssertionError("cannot play " + ability);
        finish(board.game());
    }

    private static void cast(Board board, String name, Card target) {
        Card inHand = find(board, ZoneType.Hand, name);
        if (inHand == null) throw new AssertionError("missing " + name);
        play(board, inHand.getFirstSpellAbility(), target);
    }

    private static SpellAbility grant(Board board) {
        return board.bear().getSpellAbilities().stream().filter(sa -> !sa.isSpell()
                && sa.getApi() == ApiType.ChangeZone).findFirst().orElse(null);
    }

    private static void bounce(Board board) {
        Card onBattlefield = find(board, ZoneType.Battlefield, RELIC);
        SpellAbility ability = grant(board);
        if (onBattlefield == null || ability == null) throw new AssertionError("missing bounce source or target");
        play(board, ability, onBattlefield);
        drain(board.game());
    }

    private static void trace(Board board, String label) {
        System.out.printf("TRACE ascendancy|%s|%d|%d|%d|%b|%d|%d|%b|%b|%d|%d|%d%n",
                label, board.bear().getNetPower(), board.bear().getNetToughness(), board.giant().getNetPower(),
                board.bear().isTapped(), grant(board) == null ? 0 : 1, board.game().getStack().size(),
                find(board, ZoneType.Hand, RELIC) != null, find(board, ZoneType.Battlefield, RELIC) != null,
                board.actor().getCardsIn(ZoneType.Library).size(), board.actor().getCardsIn(ZoneType.Graveyard).size(),
                board.enemyBear().getNetPower());
    }

    private void run() {
        Board board = fixture();
        trace(board, "initial");
        cast(board, HELIX, board.bear());
        trace(board, "triggers");
        drain(board.game());
        trace(board, "granted");
        cast(board, RELIC, null);
        drain(board.game());
        trace(board, "relic");
        bounce(board);
        trace(board, "returned");
        board.choices().loot = true;
        cast(board, RELIC, null);
        drain(board.game());
        trace(board, "replayed");
        board.game().getEndOfTurn().executeUntil();
        board.game().getCleanup().executeUntil();
        board.game().getPhaseHandler().devModeSet(PhaseType.UNTAP, board.enemy(), 2);
        finish(board.game());
        trace(board, "cleanup");
    }

    private void benchmark() {
        for (int batch = 0; batch < 9; ++batch) {
            Board board = fixture();
            cast(board, HELIX, board.bear());
            drain(board.game());
            cast(board, RELIC, null);
            drain(board.game());
            long start = System.nanoTime();
            for (int i = 0; i < 100; ++i) {
                bounce(board);
                cast(board, RELIC, null);
                drain(board.game());
            }
            long elapsed = System.nanoTime() - start;
            if (board.bear().getNetPower() != 104 || board.giant().getNetPower() != 105
                    || board.bear().isTapped() || find(board, ZoneType.Battlefield, RELIC) == null
                    || board.actor().getCardsIn(ZoneType.Library).size() != 15 || !board.game().getStack().isEmpty()) {
                throw new AssertionError("unexpected end state after 100 Ascendancy casts");
            }
            if (batch >= 2) System.out.println("BENCH " + elapsed);
        }
    }

    public static void main(String[] args) {
        try {
            var trace = new AscendancyTrace();
            trace.initializeModel();
            if (List.of(args).contains("--bench")) {
                trace.benchmark();
                return;
            }
            trace.run();
            new FlatMonteCarloComboAssemblyTest().theComboIsPutTogetherWhenAllItsCardsAreInHand(
                    ASCENDANCY + " + " + HELIX);
            System.out.println("Java passed the original Jeskai Ascendancy and Retraction Helix combo assembly scenario.");
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
