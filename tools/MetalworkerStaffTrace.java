package forge.ai.simulation;

import forge.ai.FlatMonteCarloComboAssemblyTest;
import forge.ai.PlayerControllerAi;
import forge.card.mana.ManaAtom;
import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CardCollection;
import forge.game.card.CardCollectionView;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;

public final class MetalworkerStaffTrace extends SimulationTest {
    private static final String WORKER = "Metalworker";
    private static final String STAFF = "Staff of Domination";

    private record Board(Game game, Player actor, Card worker, Card staff, Card bear) {}

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add more triggered abilities.
        }
    }

    private Board fixture(boolean withStaff, List<String> hand) {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst();
        Player enemy = game.getPlayers().getLast();
        actor.setTeam(0);
        enemy.setTeam(1);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        Card worker = addCard(WORKER, actor);
        worker.setSickness(false);
        Card staff = withStaff ? addCard(STAFF, actor) : null;
        Card bear = addCard("Grizzly Bears", enemy);
        for (String name : hand) addCardToZone(name, actor, ZoneType.Hand);
        addCardToZone("Forest", actor, ZoneType.Library);
        finish(game);
        return new Board(game, actor, worker, staff, bear);
    }

    private static SpellAbility ability(Card host, ApiType api, boolean targeted) {
        return host.getSpellAbilities().stream().filter(sa -> sa.getApi() == api
                && sa.usesTargeting() == targeted).findFirst().orElseThrow();
    }

    private static void play(Board board, SpellAbility ability, Card target) {
        Player actor = board.actor();
        Game game = board.game();
        game.getPhaseHandler().setPriority(actor);
        ability.setActivatingPlayer(actor);
        ability.resetTargets();
        if (!((PlayerControllerAi) actor.getController()).playWithRollback(ability, sa -> {
            if (target != null) sa.getTargets().add(target);
        })) throw new AssertionError("could not activate " + ability);
        finish(game);
        if (!ability.isManaAbility()) {
            game.getStack().resolveStack();
            finish(game);
        }
    }

    private static void tapWorker(Board board) {
        SpellAbility ability = ability(board.worker(), ApiType.Reveal, false);
        if (!ability.isManaAbility()) throw new AssertionError("Metalworker uses a mana ability");
        play(board, ability, null);
    }

    private static void cycle(Board board) {
        tapWorker(board);
        play(board, ability(board.staff(), ApiType.Untap, true), board.worker());
        play(board, ability(board.staff(), ApiType.Untap, false), null);
    }

    private static void trace(Board board, String mode, String step) {
        Player p = board.actor();
        System.out.printf("TRACE metalworker-staff|%s|%s|%d|%b|%b|%d|%d|%b|%d%n",
                mode, step, p.getManaPool().totalMana(), board.worker().isTapped(),
                board.staff() != null && board.staff().isTapped(), p.getCardsIn(ZoneType.Hand).size(),
                p.getLife(), board.bear().isTapped(), board.game().getStack().size());
    }

    private void reveal(String label) {
        Board board = fixture(false, List.of("Memnite", "Sol Ring", "Forest", "Ornithopter"));
        Player actor = board.actor();
        actor.dangerouslySetController(new PlayerControllerAi(board.game(), actor, actor.getLobbyPlayer()) {
            @Override
            public CardCollectionView chooseCardsToRevealFromHand(int min, int max,
                    CardCollectionView valid) {
                if (min != 0 || max != 3 || valid.stream().anyMatch(c -> !c.isArtifact())) {
                    throw new AssertionError("wrong Metalworker reveal options");
                }
                return switch (label) {
                    case "empty" -> CardCollection.EMPTY;
                    case "subset" -> new CardCollection(valid.stream()
                            .filter(c -> c.getName().equals("Sol Ring")).toList());
                    default -> valid;
                };
            }
        });
        tapWorker(board);
        if (actor.getManaPool().getAmountOfColor((byte) ManaAtom.COLORLESS) != actor.getManaPool().totalMana()) {
            throw new AssertionError("Metalworker only adds colorless mana");
        }
        trace(board, "reveal", label);
    }

    private void loop() {
        Board board = fixture(true, List.of("Memnite", "Sol Ring", "Ornithopter"));
        for (int i = 0; i < 5; ++i) cycle(board);
        trace(board, "loop", "five-cycles");
        play(board, ability(board.staff(), ApiType.GainLife, false), null);
        trace(board, "loop", "life");
        play(board, ability(board.staff(), ApiType.Untap, false), null);
        play(board, ability(board.staff(), ApiType.Tap, true), board.bear());
        trace(board, "loop", "tap");
        play(board, ability(board.staff(), ApiType.Untap, false), null);
        tapWorker(board);
        play(board, ability(board.staff(), ApiType.Draw, false), null);
        trace(board, "loop", "draw");
    }

    private void benchmark() {
        for (int batch = 0; batch < 9; ++batch) {
            Board board = fixture(true, List.of("Memnite", "Sol Ring", "Ornithopter"));
            long start = System.nanoTime();
            for (int i = 0; i < 100; ++i) cycle(board);
            long elapsed = System.nanoTime() - start;
            if (board.actor().getManaPool().getAmountOfColor((byte) ManaAtom.COLORLESS) != 200
                    || board.actor().getCardsIn(ZoneType.Hand).size() != 3
                    || board.worker().isTapped() || board.staff().isTapped()
                    || !board.game().getStack().isEmpty()) {
                throw new AssertionError("unexpected state after 100 Metalworker and Staff cycles");
            }
            if (batch >= 2) System.out.println("BENCH " + elapsed);
        }
    }

    public static void main(String[] args) {
        try {
            var trace = new MetalworkerStaffTrace();
            trace.initializeModel();
            if (List.of(args).contains("--bench")) {
                trace.benchmark();
                return;
            }
            for (String label : List.of("empty", "subset", "all")) trace.reveal(label);
            trace.loop();
            new FlatMonteCarloComboAssemblyTest().theComboIsPutTogetherWhenAllItsCardsAreInHand(
                    WORKER + " + " + STAFF);
            System.out.println("Java passed the original Metalworker and Staff of Domination combo assembly scenario.");
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
