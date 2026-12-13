package forge.ai.simulation;

import forge.ai.FlatMonteCarloComboAssemblyTest;
import forge.ai.PlayerControllerAi;
import forge.game.Game;
import forge.game.GameEntity;
import forge.game.card.Card;
import forge.game.phase.PhaseType;
import forge.game.player.DelayedReveal;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import forge.util.collect.FCollectionView;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;

public final class WorldgorgerTrace extends SimulationTest {
    private static final String DRAGON = "Worldgorger Dragon";
    private static final String AURA = "Animate Dead";

    private static final class ChoiceController extends PlayerControllerAi {
        String graveyardChoice = DRAGON;

        ChoiceController(Game game, Player player) {
            super(game, player, player.getLobbyPlayer());
        }

        @Override
        public <T extends GameEntity> T chooseSingleEntityForEffect(FCollectionView<T> options,
                DelayedReveal reveal, SpellAbility ability, String title, boolean optional,
                Player relatedPlayer, Map<String, Object> params) {
            for (T option : options) {
                if (option instanceof Card card && card.getName().equals(graveyardChoice)
                        && card.isInZone(ZoneType.Graveyard)) return option;
            }
            return super.chooseSingleEntityForEffect(options, reveal, ability, title, optional, relatedPlayer, params);
        }
    }

    private record Board(Game game, Player actor, Player enemy, ChoiceController choices) {}

    private Board fixture() {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst();
        Player enemy = game.getPlayers().getLast();
        actor.setTeam(0);
        enemy.setTeam(1);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        ChoiceController controller = new ChoiceController(game, actor);
        actor.dangerouslySetController(controller);
        addCards("Swamp", 2, actor);
        addCards("Island", 2, actor);
        addCard("Forest", enemy);
        addCard("Grizzly Bears", enemy);
        addCardToZone(DRAGON, enemy, ZoneType.Graveyard);
        addCardToZone(AURA, actor, ZoneType.Hand);
        for (int i = 0; i < 6; i++) addCardToZone("Forest", enemy, ZoneType.Library);
        finish(game);
        return new Board(game, actor, enemy, controller);
    }

    private static Card find(Player seat, ZoneType zone, String name) {
        return seat.getCardsIn(zone).stream().filter(card -> card.getName().equals(name)).findFirst().orElse(null);
    }

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (!game.isGameOver() && game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Finish collecting entries before passing priority.
        }
    }

    private static void resolve(Game game) {
        if (game.getStack().isEmpty()) throw new AssertionError("empty stack");
        game.getStack().resolveStack();
        finish(game);
    }

    private static void play(Board board, SpellAbility ability, Card target) {
        board.game().getPhaseHandler().setPriority(board.actor());
        ability.setActivatingPlayer(board.actor());
        if (!board.choices().playWithRollback(ability, chosen -> {
            if (target != null) {
                chosen.resetTargets();
                chosen.getTargets().add(target);
            }
        })) throw new AssertionError("cannot play " + ability);
        finish(board.game());
    }

    private static void castAura(Board board) {
        Card aura = find(board.actor(), ZoneType.Hand, AURA);
        play(board, aura.getFirstSpellAbility(), find(board.enemy(), ZoneType.Graveyard, DRAGON));
    }

    private static void floatLands(Board board) {
        List<Card> lands = new ArrayList<>();
        for (Card card : board.actor().getCardsIn(ZoneType.Battlefield)) {
            if (card.isLand() && !card.isTapped()) lands.add(card);
        }
        for (Card land : lands) play(board, land.getManaAbilities().getFirst(), null);
    }

    private static void trace(Board board, String label) {
        Player p = board.actor();
        Player q = board.enemy();
        Card dragon = find(p, ZoneType.Battlefield, DRAGON);
        Card aura = find(p, ZoneType.Battlefield, AURA);
        String attached = "-";
        if (aura != null && aura.getEntityAttachedTo() instanceof Card host && host.isInZone(ZoneType.Battlefield)) {
            attached = host.getName();
        }
        System.out.printf("TRACE worldgorger|%s|%d|%d|%d|%b|%b|%b|%d|%d|%s|%d%n",
                label, p.getCardsIn(ZoneType.Battlefield).stream().filter(c -> c.isLand() && !c.isTapped()).count(),
                q.getCardsIn(ZoneType.Battlefield).size(), p.getCardsIn(ZoneType.Exile).size(),
                find(q, ZoneType.Graveyard, DRAGON) != null, dragon != null, aura != null,
                p.getManaPool().totalMana(), board.game().getStack().size(), attached,
                dragon == null ? 0 : dragon.getNetPower());
    }

    private void run() {
        Board board = fixture();
        Game game = board.game();
        trace(board, "initial");
        castAura(board);
        resolve(game);
        trace(board, "aura-entered");
        resolve(game);
        trace(board, "dragon-entered");
        floatLands(board);
        resolve(game);
        trace(board, "exiled");
        resolve(game);
        trace(board, "sacrificed");
        resolve(game);
        trace(board, "returned");
        resolve(game);
        trace(board, "reanimated");
        floatLands(board);
        resolve(game);
        resolve(game);
        addCardToZone("Runeclaw Bear", board.actor(), ZoneType.Graveyard);
        board.choices().graveyardChoice = "Runeclaw Bear";
        for (int i = 0; i < 2; ++i) resolve(game);
        trace(board, "escaped");

        Board forced = fixture();
        castAura(forced);
        for (int i = 0; i < 210 && !forced.game().isGameOver() && !forced.game().getStack().isEmpty(); ++i) {
            resolve(forced.game());
        }
        if (forced.game().isGameOver() || forced.game().getStack().isEmpty()) {
            throw new AssertionError("expected Java 2.0.16 to keep the unbroken loop on its stack");
        }
        System.out.println("DIVERGENCE worldgorger|forced-loop|continues");
    }

    private void benchmark() {
        for (int batch = 0; batch < 9; ++batch) {
            Board board = fixture();
            castAura(board);
            resolve(board.game());
            resolve(board.game());
            long start = System.nanoTime();
            for (int cycle = 0; cycle < 25; ++cycle) {
                floatLands(board);
                for (int i = 0; i < 4; ++i) resolve(board.game());
            }
            long elapsed = System.nanoTime() - start;
            if (board.actor().getManaPool().totalMana() != 98 || board.game().getStack().size() != 1
                    || find(board.actor(), ZoneType.Battlefield, DRAGON) == null
                    || !board.actor().getCardsIn(ZoneType.Exile).isEmpty()) {
                throw new AssertionError("unexpected Worldgorger end state");
            }
            if (batch >= 2) System.out.println("BENCH " + elapsed);
        }
    }

    public static void main(String[] args) {
        try {
            var trace = new WorldgorgerTrace();
            trace.initializeModel();
            if (List.of(args).contains("--bench")) {
                trace.benchmark();
                return;
            }
            trace.run();
            new FlatMonteCarloComboAssemblyTest().theComboIsPutTogetherWhenAllItsCardsAreInHand(DRAGON + " + " + AURA);
            System.out.println("Java passed the original Worldgorger Dragon and Animate Dead combo assembly scenario.");
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
