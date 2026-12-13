package forge.ai.simulation;

import forge.ai.AiCostDecision;
import forge.ai.FlatMonteCarloComboAssemblyTest;
import forge.ai.PlayerControllerAi;
import forge.card.MagicColor;
import forge.game.Game;
import forge.game.ability.ApiType;
import forge.game.card.Card;
import forge.game.card.CounterEnumType;
import forge.game.cost.CostPayment;
import forge.game.cost.CostTapType;
import forge.game.cost.PaymentDecision;
import forge.game.mana.Mana;
import forge.game.phase.PhaseType;
import forge.game.player.Player;
import forge.game.spellability.SpellAbility;
import forge.game.zone.ZoneType;
import java.util.List;

public final class ArchitectPiliTrace extends SimulationTest {
    private static final String ARCHITECT = "Grand Architect";
    private static final String PILI = "Pili-Pala";

    private record Board(Game game, Player actor, Player enemy, Card architect, Card pili) {}

    private static void finish(Game game) {
        game.getAction().checkStateEffects(true);
        while (game.getStack().addAllTriggeredAbilitiesToStack()) {
            // Announcement can add more triggered abilities.
        }
    }

    private Board fixture(int bolts) {
        Game game = initAndCreateGame();
        Player actor = game.getPlayers().getFirst();
        Player enemy = game.getPlayers().getLast();
        actor.setTeam(0);
        enemy.setTeam(1);
        game.getPhaseHandler().devModeSet(PhaseType.MAIN1, actor);
        Card arch = addCard(ARCHITECT, actor);
        arch.setSickness(false);
        Card pili = addCard(PILI, actor);
        pili.setSickness(false);
        addCard("Island", actor);
        for (int i = 0; i < bolts; ++i) addCardToZone("Lightning Bolt", actor, ZoneType.Hand);
        finish(game);
        return new Board(game, actor, enemy, arch, pili);
    }

    private static void play(Board board, SpellAbility ability, Card target) {
        board.game().getPhaseHandler().setPriority(board.actor());
        ability.setActivatingPlayer(board.actor());
        ability.resetTargets();
        if (!((PlayerControllerAi) board.actor().getController()).playWithRollback(ability, sa -> {
            if (target != null) sa.getTargets().add(target);
        })) throw new AssertionError("cannot play " + ability);
        finish(board.game());
        if (!ability.isManaAbility()) {
            board.game().getStack().resolveStack();
            finish(board.game());
        }
    }

    private static void paintPiliBlue(Board board) {
        SpellAbility ability = board.architect().getSpellAbilities().stream()
                .filter(sa -> sa.getApi() == ApiType.Animate).findFirst().orElseThrow();
        play(board, ability, board.pili());
    }

    private static void tapForArchitect(Board board, Card chosen) {
        Player actor = board.actor();
        Game game = board.game();
        game.getPhaseHandler().setPriority(actor);
        SpellAbility ability = board.architect().getManaAbilities().getFirst();
        ability.setActivatingPlayer(actor);
        if (!ability.canPlay() || !ability.checkRestrictions(actor)
                || chosen.isTapped() || !chosen.isCreature() || !chosen.getColor().hasBlue()) {
            throw new AssertionError("invalid Architect tap cost");
        }
        var decision = new AiCostDecision(actor, ability, false) {
            @Override
            public PaymentDecision visit(CostTapType cost) {
                return PaymentDecision.card(chosen);
            }
        };
        game.getStack().freezeStack(ability);
        if (!new CostPayment(ability.getPayCosts(), ability).payComputerCosts(decision)) {
            throw new AssertionError("cannot tap the chosen blue creature");
        }
        game.getStack().addAndUnfreeze(ability);
        finish(game);
    }

    private static void untapPili(Board board) {
        SpellAbility ability = board.pili().getManaAbilities().getFirst();
        ability.getManaPart().setExpressChoice("R");
        play(board, ability, null);
    }

    private static void trace(Board board, String label) {
        int ordinary = 0, red = 0, restricted = 0;
        for (Mana mana : board.actor().getManaPool()) {
            if (mana.isRestricted()) restricted++;
            else {
                ordinary++;
                if (mana.getColor() == MagicColor.RED) red++;
            }
        }
        Card pili = board.pili();
        System.out.printf("TRACE architect-pili|%s|%b|%b|%b|%d|%d|%d|%d|%d|%d%n",
                label, board.architect().isTapped(), pili.isTapped(), pili.getColor().hasBlue(),
                board.game().getStack().size(), pili.getNetPower(), pili.getNetToughness(),
                ordinary, red, restricted);
    }

    private void run() {
        Board board = fixture(0);
        trace(board, "colorless");
        paintPiliBlue(board);
        trace(board, "blue");
        tapForArchitect(board, board.pili());
        trace(board, "tap");
        untapPili(board);
        trace(board, "untap");
        tapForArchitect(board, board.architect());
        trace(board, "self");

        board.actor().getManaPool().clearPool(false);
        board.game().getEndOfTurn().executeUntil();
        board.game().getCleanup().executeUntil();
        board.game().getPhaseHandler().devModeSet(PhaseType.UNTAP, board.enemy(), 2);
        finish(board.game());
        trace(board, "next-turn");

        Board sick = fixture(0);
        sick.architect().setSickness(true);
        sick.pili().setSickness(true);
        sick.pili().setTapped(true);
        tapForArchitect(sick, sick.architect());
        SpellAbility ability = sick.pili().getManaAbilities().getFirst();
        ability.setActivatingPlayer(sick.actor());
        if (ability.canPlay() && ability.checkRestrictions(sick.actor())) {
            throw new AssertionError("cannot pay the untap symbol while summoning sick");
        }
        trace(sick, "summoning-sick");

        Board stunned = fixture(0);
        stunned.pili().setTapped(true);
        stunned.pili().setCounters(CounterEnumType.STUN, 1);
        tapForArchitect(stunned, stunned.architect());
        untapPili(stunned);
        if (stunned.pili().getCounters(CounterEnumType.STUN) != 0) {
            throw new AssertionError("expected the untap to remove a stun counter");
        }
        trace(stunned, "stun");
    }

    private void benchmark() {
        for (int batch = 0; batch < 9; ++batch) {
            Board board = fixture(100);
            board.enemy().setLife(1000, null);
            paintPiliBlue(board);
            long start = System.nanoTime();
            for (int i = 0; i < 100; ++i) {
                tapForArchitect(board, board.pili());
                untapPili(board);
                Card bolt = board.actor().getCardsIn(ZoneType.Hand).getFirst();
                SpellAbility sa = bolt.getFirstSpellAbility();
                board.game().getPhaseHandler().setPriority(board.actor());
                sa.setActivatingPlayer(board.actor());
                if (!((PlayerControllerAi) board.actor().getController()).playWithRollback(
                        sa, action -> action.getTargets().add(board.enemy()))) {
                    throw new AssertionError("cannot play Lightning Bolt");
                }
                finish(board.game());
                board.game().getStack().resolveStack();
                finish(board.game());
            }
            long elapsed = System.nanoTime() - start;
            if (board.enemy().getLife() != 700 || board.actor().getManaPool().totalMana() != 0
                    || !board.actor().getCardsIn(ZoneType.Hand).isEmpty()
                    || board.actor().getCardsIn(ZoneType.Graveyard).size() != 100
                    || !board.game().getStack().isEmpty()
                    || board.pili().isTapped() || board.architect().isTapped()) {
                throw new AssertionError("unexpected state after 100 mana cycles and Bolts");
            }
            if (batch >= 2) System.out.println("BENCH " + elapsed);
        }
    }

    public static void main(String[] args) {
        try {
            var trace = new ArchitectPiliTrace();
            trace.initializeModel();
            if (List.of(args).contains("--bench")) {
                trace.benchmark();
                return;
            }
            trace.run();
            new FlatMonteCarloComboAssemblyTest().theComboIsPutTogetherWhenAllItsCardsAreInHand(
                    PILI + " + " + ARCHITECT);
            System.out.println("Java passed the original Pili-Pala and Grand Architect combo assembly scenario.");
        } catch (Throwable problem) {
            problem.printStackTrace();
            System.exit(1);
        }
    }
}
