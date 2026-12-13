package forge.ai.simulation;

import forge.ai.ComputerUtil;
import forge.ai.FlatMonteCarloComboAssemblyTest;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.AbilitySub;
import forge.game.spellability.SpellAbility;
import forge.game.trigger.WrappedAbility;
import forge.game.zone.ZoneType;
import java.util.ArrayList;
import java.util.List;

public final class SplinterTwinTrace extends SimulationTest {
    private static final String TWIN = "Splinter Twin";
    private static final String EXARCH = "Deceiver Exarch";
    private static final String PESTERMITE = "Pestermite";

    private static final class ChoiceController extends PlayerControllerAi {
        Card target;
        boolean tap;

        ChoiceController(Game game, Player player) {
            super(game, player, player.getLobbyPlayer());
        }

        @Override
        public List<AbilitySub> chooseModeForAbility(SpellAbility sa, List<AbilitySub> possible,
                int minimum, int maximum, boolean repeat) {
            if (!sa.getHostCard().getName().equals(EXARCH) || target == null) {
                return super.chooseModeForAbility(sa, possible, minimum, maximum, repeat);
            }
            AbilitySub choice = possible.stream().filter(s -> s.getApi() == (tap ? ApiType.Tap : ApiType.Untap))
                    .findFirst().orElseThrow();
            choice.setActivatingPlayer(getPlayer());
            choice.resetTargets();
            if (!choice.canTarget(target)) throw new AssertionError("illegal mode target " + target);
            choice.getTargets().add(target);
            return new ArrayList<>(List.of(choice));
        }

        @Override
        public void orderAndPlaySimultaneousSa(List<SpellAbility> abilities) {
            for (SpellAbility ability : abilities) {
                if (target != null && ability.getHostCard().getName().equals(PESTERMITE)
                        && ability.getApi() == ApiType.TapOrUntap) {
                    ability.resetTargets();
                    if (!ability.canTarget(target)) throw new AssertionError("illegal Pestermite target");
                    ability.getTargets().add(target);
                    if (!ComputerUtil.playStack(ability, getPlayer(), getGame())) {
                        throw new AssertionError("cannot announce Pestermite trigger");
                    }
                } else {
                    super.orderAndPlaySimultaneousSa(new ArrayList<>(List.of(ability)));
                }
            }
        }

        @Override
        public boolean confirmTrigger(WrappedAbility ability) {
            return ability.getHostCard().getName().equals(PESTERMITE) || super.confirmTrigger(ability);
        }

        @Override
        public boolean chooseBinary(SpellAbility sa, String message, BinaryChoiceType kind, Boolean choice) {
            if (kind == BinaryChoiceType.TapOrUntap && sa.getHostCard().getName().equals(PESTERMITE)) return tap;
            return super.chooseBinary(sa, message, kind, choice);
        }
    }

    private record Board(Game game, Player actor, Card host, Card bear, Card aura, ChoiceController choices) {}

    private Board fixture(String name) {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst();
        Player enemy = game.getPlayers().getLast();
        actor.setTeam(0);
        enemy.setTeam(1);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        ChoiceController choices = new ChoiceController(game, actor);
        actor.dangerouslySetController(choices);
        Card host = addCard(name, actor);
        host.setSickness(false);
        addCards("Mountain", 4, actor);
        Card bear = addCard("Grizzly Bears", enemy);
        Card aura = addCardToZone(TWIN, actor, ZoneType.Hand);
        finish(game);
        return new Board(game, actor, host, bear, aura, choices);
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Some triggers produce others as they are announced.
        }
    }

    private static void resolve(Game game) {
        if (game.getStack().isEmpty()) throw new AssertionError("empty stack");
        game.getStack().resolveStack();
        finish(game);
    }

    private static void drain(Game game) {
        while (!game.getStack().isEmpty()) resolve(game);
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

    private static List<SpellAbility> copyAbilities(Card card) {
        return card.getSpellAbilities().stream().filter(sa -> !sa.isSpell() && sa.getApi() == ApiType.CopyPermanent).toList();
    }

    private static void copy(Board board) {
        play(board, copyAbilities(board.host()).getFirst(), null);
    }

    private static List<Card> copies(Board board) {
        return board.actor().getCardsIn(ZoneType.Battlefield).stream()
                .filter(c -> c.isToken() && c.getName().equals(board.host().getName())).toList();
    }

    private static void trace(Board board, String label) {
        List<Card> copies = copies(board);
        long haste = copies.stream().filter(c -> c.hasKeyword(forge.game.keyword.Keyword.HASTE)).count();
        long grants = copies.stream().filter(c -> !copyAbilities(c).isEmpty()).count();
        System.out.printf("TRACE splinter-twin|%s|%s|%b|%d|%b|%d|%d|%d|%d%n",
                board.host().getName(), label, board.host().isTapped(), copyAbilities(board.host()).size(),
                board.bear().isTapped(), board.game().getStack().size(), copies.size(), haste, grants);
    }

    private static void enchant(Board board) {
        play(board, board.aura().getFirstSpellAbility(), board.host());
        drain(board.game());
    }

    private void run() {
        for (String name : List.of(EXARCH, PESTERMITE)) {
            Board board = fixture(name);
            enchant(board);
            trace(board, "enchanted");
            board.choices().target = board.host();
            copy(board);
            trace(board, "cost-paid");
            resolve(board.game());
            trace(board, "entry-trigger");
            resolve(board.game());
            trace(board, "own-untap");
            if (board.host().isTapped()) throw new AssertionError("copy did not untap the original");
            board.choices().target = board.bear();
            board.choices().tap = true;
            copy(board);
            drain(board.game());
            trace(board, "enemy-tap");
            board.game().getPhaseHandler().devModeSet(PhaseType.MAIN2, board.actor());
            if (!board.game().getPhaseHandler().devAdvanceToPhase(PhaseType.END_OF_TURN, () -> drain(board.game()))) {
                throw new AssertionError("cannot advance to the beginning of the end step");
            }
            finish(board.game());
            drain(board.game());
            trace(board, "exiled");
        }
    }

    private void benchmark() {
        for (int batch = 0; batch < 9; ++batch) {
            Board board = fixture(EXARCH);
            enchant(board);
            board.choices().target = board.host();
            long start = System.nanoTime();
            for (int i = 0; i < 100; ++i) {
                copy(board);
                resolve(board.game());
                resolve(board.game());
            }
            long elapsed = System.nanoTime() - start;
            List<Card> copies = copies(board);
            if (copies.size() != 100 || board.host().isTapped() || !board.game().getStack().isEmpty()
                    || copies.stream().anyMatch(c -> !c.hasKeyword(forge.game.keyword.Keyword.HASTE) || !copyAbilities(c).isEmpty())) {
                throw new AssertionError("unexpected end state after copying Exarch 100 times");
            }
            if (batch >= 2) System.out.println("BENCH " + elapsed);
        }
    }

    public static void main(String[] args) {
        try {
            var trace = new SplinterTwinTrace();
            trace.initializeModel();
            if (List.of(args).contains("--bench")) {
                trace.benchmark();
                return;
            }
            trace.run();
            new FlatMonteCarloComboAssemblyTest().theComboIsPutTogetherWhenAllItsCardsAreInHand(
                    TWIN + " + " + EXARCH + " / " + PESTERMITE);
            System.out.println("Java passed the original Splinter Twin combo assembly scenario.");
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
