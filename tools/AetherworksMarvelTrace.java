package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.FlatMonteCarloComboAssemblyTest;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterType;
import forge.game.phase.PhaseType;
import forge.game.player.DelayedReveal;
import forge.game.player.Player;
import forge.game.player.PlayerActionConfirmMode;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import forge.util.collect.FCollectionView;
import java.util.List;
import java.util.Map;
import java.util.stream.StreamSupport;

public final class AetherworksMarvelTrace extends SimulationTest {
    private static final String MARVEL = "Aetherworks Marvel";
    private static final String PUZZLE = "Woodweaver's Puzzleknot";
    private static final String DRAGON = "Shivan Dragon";
    private static final CounterType ENERGY = CounterType.getType("ENERGY");

    private static final class ChoiceController extends PlayerControllerAi {
        boolean decline;

        ChoiceController(Game game, Player player) {
            super(game, player, player.getLobbyPlayer());
        }

        @Override
        public boolean confirmAction(SpellAbility sa, PlayerActionConfirmMode mode, String message,
                List<String> options, Card shown, Map<String, Object> params) {
            if (sa.getApi() == ApiType.Play) return !decline;
            return super.confirmAction(sa, mode, message, options, shown, params);
        }

        @Override
        public <T extends GameEntity> T chooseSingleEntityForEffect(FCollectionView<T> options,
                DelayedReveal reveal, SpellAbility ability, String title, boolean optional,
                Player target, Map<String, Object> params) {
            if (ability.getApi() == ApiType.Play) {
                if (decline) return null;
                for (T option : options) {
                    if (option.getName().equals(DRAGON)) return option;
                }
                throw new AssertionError("missing Dragon in the looked-at cards");
            }
            return super.chooseSingleEntityForEffect(options, reveal, ability, title, optional, target, params);
        }

        @Override
        public boolean playSaFromPlayEffect(SpellAbility ability) {
            ability.setActivatingPlayer(getPlayer());
            return ability.canPlay() && ComputerUtil.playStack(ability, getPlayer(), getGame());
        }
    }

    private record Board(Game game, Player actor, ChoiceController choice) {}

    private Board fixture(boolean bench) {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst();
        actor.setTeam(0);
        game.getPlayers().getLast().setTeam(1);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        ChoiceController choice = new ChoiceController(game, actor);
        actor.dangerouslySetController(choice);
        if (bench) {
            addCard(MARVEL, actor);
            actor.setCounters(ENERGY, 600, actor, false);
        } else {
            addCards("Forest", 9, actor);
            addCardToZone(MARVEL, actor, ZoneType.Hand);
            addCardToZone(PUZZLE, actor, ZoneType.Hand);
        }
        for (String name : List.of("Plains", "Hill Giant", "Grizzly Bears", DRAGON, "Island", "Forest")) {
            addCardToZone(name, actor, ZoneType.Library);
        }
        if (!bench) {
            addCardToZone("Swamp", actor, ZoneType.Library);
            addCardToZone("Mountain", actor, ZoneType.Library);
        }
        finish(game);
        return new Board(game, actor, choice);
    }

    private static Card find(Board board, ZoneType zone, String name) {
        return board.actor().getCardsIn(zone).stream()
                .filter(card -> card.getName().equals(name)).findFirst().orElse(null);
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add further triggers.
        }
    }

    private static void resolve(Game game) {
        if (game.getStack().isEmpty()) throw new AssertionError("empty stack");
        game.getStack().resolveStack();
        finish(game);
    }

    private static void play(Board board, SpellAbility ability) {
        board.game().getPhaseHandler().setPriority(board.actor());
        ability.setActivatingPlayer(board.actor());
        if (!board.choice().playWithRollback(ability, ignored -> {})) {
            throw new AssertionError("cannot play " + ability);
        }
        finish(board.game());
    }

    private static void cast(Board board, String name) {
        play(board, find(board, ZoneType.Hand, name).getFirstSpellAbility());
        while (!board.game().getStack().isEmpty()) resolve(board.game());
    }

    private static SpellAbility activated(Board board, String name) {
        return find(board, ZoneType.Battlefield, name).getSpellAbilities().stream()
                .filter(SpellAbility::isActivatedAbility).findFirst().orElseThrow();
    }

    private static void trace(Board board, String label) {
        var library = board.actor().getCardsIn(ZoneType.Library);
        boolean dragonStacked = StreamSupport.stream(board.game().getStack().spliterator(), false)
                .map(stack -> stack.getSpellAbility())
                .anyMatch(sa -> sa.isSpell() && sa.getHostCard().getName().equals(DRAGON));
        System.out.printf("TRACE marvel|%s|%d|%d|%b|%b|%d|%b|%b|%d|%s%n",
                label, board.actor().getLife(), board.actor().getCounters(ENERGY),
                find(board, ZoneType.Battlefield, MARVEL).isTapped(),
                find(board, ZoneType.Graveyard, PUZZLE) != null, board.game().getStack().size(),
                dragonStacked, find(board, ZoneType.Battlefield, DRAGON) != null, library.size(),
                library.isEmpty() ? "-" : library.getFirst().getName());
    }

    private void run() {
        Board board = fixture(false);
        Game game = board.game();
        cast(board, MARVEL);
        cast(board, PUZZLE);
        trace(board, "entry");
        play(board, activated(board, PUZZLE));
        trace(board, "paid");
        resolve(game);
        trace(board, "marvel-trigger");
        resolve(game);
        trace(board, "puzzle-resolved");
        play(board, activated(board, MARVEL));
        trace(board, "spin-activated");
        resolve(game);
        trace(board, "dragon-cast");
        List<String> remainder = board.actor().getCardsIn(ZoneType.Library).stream().map(Card::getName).toList();
        if (!remainder.subList(0, 2).equals(List.of("Swamp", "Mountain"))
                || !remainder.subList(2, 7).stream().sorted().toList()
                        .equals(List.of("Forest", "Grizzly Bears", "Hill Giant", "Island", "Plains"))) {
            throw new AssertionError("unexpected library after a Marvel cast " + remainder);
        }
        resolve(game);
        trace(board, "dragon-resolved");

        Board decline = fixture(false);
        decline.choice().decline = true;
        cast(decline, MARVEL);
        cast(decline, PUZZLE);
        play(decline, activated(decline, PUZZLE));
        resolve(decline.game());
        resolve(decline.game());
        play(decline, activated(decline, MARVEL));
        resolve(decline.game());
        trace(decline, "declined");
    }

    private void benchmark() {
        for (int batch = 0; batch < 9; ++batch) {
            Board board = fixture(true);
            Game game = board.game();
            long elapsed = 0;
            for (int i = 0; i < 100; ++i) {
                SpellAbility activation = activated(board, MARVEL);
                long start = System.nanoTime();
                play(board, activation);
                resolve(game);
                resolve(game);
                elapsed += System.nanoTime() - start;
                Card dragon = find(board, ZoneType.Battlefield, DRAGON);
                if (dragon == null) throw new AssertionError("Marvel failed to cast the Dragon");
                game.getAction().moveToLibrary(dragon, 0, null);
                Card marvel = game.getAction().moveToHand(find(board, ZoneType.Battlefield, MARVEL), null);
                game.getAction().moveToPlay(marvel, board.actor(), null, Map.of());
                finish(game);
            }
            if (board.actor().getCounters(ENERGY) != 0 || !game.getStack().isEmpty()
                    || board.actor().getCardsIn(ZoneType.Library).size() != 6) {
                throw new AssertionError("unexpected end state after 100 Marvel activations");
            }
            if (batch >= 2) System.out.println("BENCH " + elapsed);
        }
    }

    public static void main(String[] args) {
        try {
            var trace = new AetherworksMarvelTrace();
            trace.initializeModel();
            if (List.of(args).contains("--bench")) {
                trace.benchmark();
                return;
            }
            trace.run();
            new FlatMonteCarloComboAssemblyTest().theComboIsPutTogetherWhenAllItsCardsAreInHand(MARVEL + " + " + PUZZLE);
            System.out.println("Java passed the original Aetherworks Marvel and Woodweaver's Puzzleknot combo assembly scenario.");
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
